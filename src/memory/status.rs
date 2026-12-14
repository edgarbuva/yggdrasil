//! Session diagnostics. Events are reduced before delivery to optional observers,
//! so a window opened immediately after Job::wait sees the completed operation.
use super::*;
use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operation {
    Refresh,
    Rebuild,
    Write(Uuid),
    Cleanup,
    Transition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Running,
    Finished,
    Failed,
}

#[derive(Debug, Clone)]
pub enum Progress {
    Started(Target, Operation),
    Indexed(Target, Uuid, usize, bool),
    Finished(Target, Operation),
    Failed(Target, Operation, String),
    Rejected(Option<Uuid>, Operation, String),
}

#[derive(Clone, Debug)]
pub struct Report {
    pub operation: Operation,
    pub phase: Phase,
    pub counts: HashMap<Uuid, (usize, bool)>,
}

#[derive(Clone, Default, Debug)]
pub struct Status {
    pub scan: Option<Report>,
    pub writes: HashMap<Uuid, Phase>,
    pub cleanup: Option<Phase>,
    pub failures: HashMap<Operation, String>,
}

#[derive(Default)]
struct History {
    identities: HashMap<Target, [u8; 16]>,
    replacements: HashMap<Uuid, u64>,
    targets: HashMap<Target, Status>,
    rejected: HashMap<Option<Uuid>, (Operation, String)>,
}

#[derive(Clone, Default)]
pub(super) struct Events {
    pub(super) requests: Arc<maintenance::Requests>,
    history: Arc<Mutex<History>>,
    observer: Option<mpsc::Sender<Progress>>,
}

impl Events {
    pub(super) fn replaced(&self, t: Target, all: &[Vault], identity: [u8; 16]) {
        self.lock().identities.insert(t, identity);
        let mut h = self.lock();
        for v in all.iter().filter(|v| target(all, v.id).ok() == Some(t)) {
            *h.replacements.entry(v.id).or_default() += 1;
        }
    }
    pub(super) fn generation(&self, id: Uuid) -> u64 {
        self.lock()
            .replacements
            .get(&id)
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn observed(tx: mpsc::Sender<Progress>) -> Self {
        Self {
            observer: Some(tx),
            ..Default::default()
        }
    }
    fn lock(&self) -> MutexGuard<'_, History> {
        self.history.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(super) fn send(&self, event: Progress) {
        self.lock().apply(&event);
        if let Some(observer) = &self.observer {
            let _ = observer.send(event);
        }
    }
    pub(super) fn clear_error(&self, id: Option<Uuid>) {
        self.lock().rejected.remove(&id);
    }
}

impl History {
    fn apply(&mut self, event: &Progress) {
        let (target, operation, phase) = match *event {
            Progress::Started(t, op) => (t, op, Phase::Running),
            Progress::Finished(t, op) => (t, op, Phase::Finished),
            Progress::Failed(t, op, _) => (t, op, Phase::Failed),
            Progress::Indexed(t, id, count, complete) => {
                if let Some(scan) = self.targets.get_mut(&t).and_then(|s| s.scan.as_mut())
                    && scan.phase == Phase::Running
                {
                    scan.counts.insert(id, (count, complete));
                }
                return;
            }
            Progress::Rejected(id, op, ref error) => {
                self.rejected.insert(id, (op, error.clone()));
                return;
            }
        };
        let status = self.targets.entry(target).or_default();
        match event {
            Progress::Failed(_, _, message) => {
                status.failures.insert(operation, message.clone());
            }
            Progress::Finished(..) => {
                status.failures.remove(&operation);
            }
            _ => (),
        }
        match operation {
            Operation::Write(id) => {
                status.writes.insert(id, phase);
            }
            Operation::Cleanup => status.cleanup = Some(phase),
            Operation::Transition => (),
            Operation::Refresh | Operation::Rebuild => {
                if phase == Phase::Running {
                    status.scan = Some(Report {
                        operation,
                        phase,
                        counts: HashMap::new(),
                    });
                } else if let Some(scan) = &mut status.scan
                    && scan.operation == operation
                {
                    scan.phase = phase;
                    if phase == Phase::Finished {
                        status.writes.clear();
                        status
                            .failures
                            .retain(|op, _| matches!(op, Operation::Cleanup));
                    }
                }
            }
        }
    }
}

impl Engine {
    pub fn superseded(&self, t: Target, r: &Reference) -> bool {
        self.events
            .lock()
            .identities
            .get(&t)
            .is_some_and(|token| *token != r.identity)
    }
    pub fn status(&self, target: Target) -> Status {
        self.events
            .lock()
            .targets
            .get(&target)
            .cloned()
            .unwrap_or_default()
    }
    pub fn rejected(&self, id: Option<Uuid>) -> Option<(Operation, String)> {
        self.events.lock().rejected.get(&id).cloned()
    }
}

static START_ERROR: Mutex<Option<io::ErrorKind>> = Mutex::new(None);
pub fn startup_error() -> Option<io::ErrorKind> {
    *START_ERROR.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn start_local() {
    let mut failure = START_ERROR.lock().unwrap_or_else(|e| e.into_inner());
    if LOCAL.get().is_some() {
        return;
    }
    match storage::registry().and_then(|file| Engine::launch(file, Events::default())) {
        Ok(engine) => {
            let _ = LOCAL.set(engine);
            *failure = None;
        }
        Err(e) => *failure = Some(e.kind()),
    }
}

/// Only names authorized for the selected index leave the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexScope {
    pub owner: Uuid,
    pub target: Target,
    pub sources: Vec<(Uuid, String)>,
    version: u64,
    root: PathBuf,
}

impl IndexScope {
    pub(super) fn resolve(all: &[Vault], id: Uuid) -> Result<Self> {
        let v = all.iter().find(|v| v.id == id).ok_or(Error::Denied)?;
        if v.destination.is_some() {
            return Err(Error::Suspended);
        }
        let t = target(all, id)?;
        let mut sources = all
            .iter()
            .filter(|s| target(all, s.id).ok() == Some(t))
            .map(|s| {
                let name = s
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                (s.id, name)
            })
            .collect::<Vec<_>>();
        sources.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        for group in sources.chunk_by_mut(|a, b| a.1 == b.1) {
            if group.len() > 1 {
                for (id, name) in group {
                    *name = format!("{name} · {id}");
                }
            }
        }
        Ok(Self {
            owner: id,
            target: t,
            sources,
            version: v.scope_version,
            root: v.path.clone(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Ready,
    Missing,
    Unavailable,
}

impl Engine {
    /// Registry and read-only SQLite probe. Run outside the UI and the index queue.
    pub fn inspect(&self, owner: &Vault) -> Result<(IndexScope, Health)> {
        let all = storage::load(&self.file)?;
        let scope = IndexScope::resolve(&all, owner.id)?;
        if owner.path != scope.root {
            return Err(Error::Denied);
        }
        let path = index::database_path(
            &self.file.parent().ok_or(Error::Denied)?.join("memory"),
            scope.target,
        );
        let health = match path.try_exists() {
            Ok(false) => Health::Missing,
            Ok(true) if probe(&path).is_ok() => Health::Ready,
            _ => Health::Unavailable,
        };
        if storage::load(&self.file)? != all {
            return Err(Error::Stale);
        }
        Ok((scope, health))
    }
}

fn probe(path: &Path) -> Result<()> {
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(std::time::Duration::from_millis(80))?;
    if db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? != 1 {
        return Err(Error::Denied);
    }
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM notas n JOIN fragmentos f ON n.id=f.note
        JOIN fragmentos_fts ON f.id=fragmentos_fts.rowid WHERE fragmentos_fts MATCH 'consulta')",
        [],
        |_| Ok(()),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Events, Operation::*, Phase, Progress::*, Target, Uuid};
    #[test]
    fn write_completion_does_not_finish_scans_or_other_targets() {
        let events = Events::default();
        let id = Uuid::new_v4();
        let global = Target::Global;
        let isolated = Target::Isolated(Uuid::new_v4());
        for e in [
            Started(global, Refresh),
            Indexed(global, id, 12, true),
            Started(isolated, Rebuild),
            Started(global, Write(id)),
            Failed(global, Write(id), "error".into()),
            Finished(isolated, Rebuild),
        ] {
            events.send(e)
        }
        let history = events.lock();
        let report = history.targets[&global].scan.as_ref().unwrap();
        assert_eq!(report.phase, Phase::Running);
        assert_eq!(report.counts[&id], (12, true));
        assert_eq!(history.targets[&global].writes[&id], Phase::Failed);
        assert_eq!(
            history.targets[&isolated].scan.as_ref().unwrap().phase,
            Phase::Finished
        );
    }
}
