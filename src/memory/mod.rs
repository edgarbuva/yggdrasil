//! Local memory. Each engine owns a serialized worker. Enqueuing a save never waits for SQLite.
mod access;
mod index;
mod privacy;
mod purge;
pub use access::Access;
pub use privacy::{Participation, conflict_copy, guarded_folder, guarded_move, participation};
mod transition;
pub use transition::{change_scope, note_mutation};
mod markdown;
mod query;
use crate::storage::{self, Scope, Vault};
use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Global,
    Isolated(Uuid),
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Contexto pendiente")]
    Pending,
    #[error("Memoria suspendida. Completa el cambio de contexto en el administrador.")]
    Suspended,
    #[error("Fuente no autorizada")]
    Denied,
    #[error("Sesión reemplazada")]
    Stale,
    #[error("Índice {0:?} no disponible: {1}")]
    Unavailable(Target, String),
    #[error("Motor detenido")]
    Stopped,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    identity: [u8; 16],
    pub vault: Uuid,
    pub note: i64,
    pub fragment: i64,
    pub revision: [u8; 32],
    pub path: PathBuf,
    session: (u64, Uuid),
    scope_version: u64,
    owner_version: u64,
    engine: Uuid,
}
#[derive(Clone, Debug)]
pub struct Evidence {
    pub reference: Reference,
    pub title: String,
    pub section: String,
    pub range: std::ops::Range<usize>,
    pub text: String,
}
#[derive(Debug)]
pub struct Hit {
    pub reference: Reference,
    pub title: String,
    pub section: String,
    pub excerpt: String,
}
#[derive(Debug)]
pub struct Results {
    pub target: Target,
    pub hits: Vec<Hit>,
    /// At least one authorized matching source was unavailable or changed.
    pub incomplete: bool,
}
#[derive(Debug)]
pub struct Context {
    pub fragments: Vec<Evidence>,
    pub omitted: usize,
}
mod maintenance;
mod status;
use status::Events;
pub use status::{
    Health, IndexScope, Operation, Phase, Progress, Report, Status, start_local, startup_error,
};
#[derive(Debug)]
pub enum Change {
    Saved(PathBuf),
    Moved(PathBuf, PathBuf),
    Removed(PathBuf),
    Registry,
    Opened(Uuid),
}

struct Store {
    file: PathBuf,
    dir: PathBuf,
    events: Events,
}
type Task = Box<dyn FnOnce(&Store) + Send>;
#[derive(Clone)]
pub struct Engine {
    events: Events,
    file: PathBuf,
    queue: mpsc::Sender<Task>,
    generation: Arc<AtomicU64>,
    rules: Arc<AtomicU64>,
    id: Uuid,
}
#[derive(Clone)]
pub struct Session {
    engine: Engine,
    generation: u64,
    vault: Uuid,
}
type References<T> = fn(&T) -> Vec<&Reference>;
pub struct Job<T> {
    rx: mpsc::Receiver<Result<T>>,
    session: Option<(Session, References<T>)>,
}
impl<T> Job<T> {
    pub fn wait(self) -> Result<T> {
        let result = self.rx.recv().map_err(|_| Error::Stopped)?;
        if let Some((s, references)) = self.session {
            s.check()?;
            if let Ok(value) = &result {
                // The worker may have delivered to the channel before a scope
                // change. Only revalidate the owner and returned sources.
                let all = storage::load(&s.engine.file)?;
                let scope = target(&all, s.vault)?;
                let current =
                    |id, version| all.iter().any(|v| v.id == id && v.scope_version == version);
                let refs = references(value);
                let identity = (!refs.is_empty())
                    .then(|| s.engine.identity(scope))
                    .transpose()?;
                for r in refs {
                    if Some(r.identity) != identity {
                        return Err(Error::Stale);
                    }
                    if !current(s.vault, r.owner_version)
                        || !current(r.vault, r.scope_version)
                        || target(&all, r.vault).ok() != Some(scope)
                        || !index::allowed(&all, r.vault, &r.path)
                    {
                        return Err(Error::Stale);
                    }
                }
                s.check()?;
            }
        }
        result
    }
}

impl Engine {
    pub fn start(file: PathBuf) -> io::Result<(Self, mpsc::Receiver<Progress>)> {
        let (tx, rx) = mpsc::channel();
        let engine = Self::launch(file, Events::observed(tx))?;
        Ok((engine, rx))
    }
    fn launch(file: PathBuf, events: Events) -> io::Result<Self> {
        let dir = file
            .parent()
            .ok_or(io::ErrorKind::InvalidInput)?
            .join("memory");
        let (queue, rx) = mpsc::channel::<Task>();
        let history = events.clone();
        let registry = file.clone();
        thread::Builder::new()
            .name("memory".into())
            .spawn(move || {
                let store = Store { file, dir, events };
                for task in rx {
                    task(&store);
                }
            })?;
        let engine = Self {
            events: history,
            file: registry,
            queue,
            generation: Default::default(),
            rules: Default::default(),
            id: Uuid::new_v4(),
        };
        engine.notify(Change::Registry);
        Ok(engine)
    }
    fn run<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Store) -> Result<T> + Send + 'static,
    ) -> Job<T> {
        let (tx, rx) = mpsc::channel();
        let _ = self.queue.send(Box::new(move |s| {
            let _ = tx.send(f(s));
        }));
        Job { rx, session: None }
    }
    pub fn activate(&self, vault: Uuid) -> Session {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        Session {
            engine: self.clone(),
            generation,
            vault,
        }
    }
    pub fn registry_path(&self) -> &Path {
        &self.file
    }

    pub fn notify(&self, event: Change) -> Job<()> {
        if matches!(event, Change::Registry) {
            self.rules.fetch_add(1, Ordering::SeqCst);
        }
        self.run(move |s| s.change(event))
    }
    pub fn exclude(&self, id: Uuid, path: PathBuf, exclude: bool) -> Exclusion {
        let rules = self.rules.clone();
        let (tx, saved) = mpsc::channel();
        let refresh = self.run(move |s| {
            let result = if relative(&path) {
                storage::set_excluded(&s.file, id, &path, exclude).map_err(Error::Io)
            } else {
                Err(Error::Denied)
            };
            let ok = result.is_ok();
            if ok {
                rules.fetch_add(1, Ordering::SeqCst);
            }
            let _ = tx.send(result);
            if ok && exclude {
                s.purge(Some(id))
            } else if ok {
                s.refresh(id, false)
            } else {
                Err(Error::Denied)
            }
        });
        Exclusion { saved, refresh }
    }
}

/// Persistence is the authorization boundary. Never wait for SQLite to update views.
pub struct Exclusion {
    saved: mpsc::Receiver<Result<Vec<Vault>>>,
    refresh: Job<()>,
}
impl Exclusion {
    pub fn persisted(self) -> Result<(Vec<Vault>, Job<()>)> {
        Ok((
            self.saved.recv().map_err(|_| Error::Stopped)??,
            self.refresh,
        ))
    }
    pub fn wait(self) -> Result<()> {
        self.persisted()?.1.wait()
    }
}
impl Session {
    /// Guard the interval between a worker finishing and the UI delivering its data.
    pub fn delivery(&self) -> impl Fn() -> bool + use<> {
        let session = self.clone();
        let rules = self.engine.rules.load(Ordering::SeqCst);
        let generation = self.engine.events.generation(self.vault);
        move || {
            session.check().is_ok()
                && session.engine.events.generation(session.vault) == generation
                && session.engine.rules.load(Ordering::SeqCst) == rules
        }
    }

    fn check(&self) -> Result<()> {
        if self.engine.generation.load(Ordering::SeqCst) != self.generation {
            return Err(Error::Stale);
        }
        Ok(())
    }
    fn submit<T: Send + 'static>(
        &self,
        references: References<T>,
        f: impl FnOnce(&Store, &Session) -> Result<T> + Send + 'static,
    ) -> Job<T> {
        let session = self.clone();
        let mut job = self.engine.run(move |s| {
            session.check()?;
            f(s, &session)
        });
        job.session = Some((self.clone(), references));
        job
    }
    pub fn search(&self, text: String, limit: usize) -> Job<Results> {
        self.submit(
            |v: &Results| v.hits.iter().map(|h| &h.reference).collect(),
            move |s, session| s.search(session, &text, limit),
        )
    }
    pub fn resolve(&self, r: Reference) -> Job<Option<Evidence>> {
        self.submit(
            |v: &Option<Evidence>| v.iter().map(|e| &e.reference).collect(),
            move |s, session| Ok(s.context(session, vec![r])?.fragments.pop()),
        )
    }
    pub fn context(&self, refs: Vec<Reference>) -> Job<Context> {
        self.submit(
            |v: &Context| v.fragments.iter().map(|e| &e.reference).collect(),
            move |s, session| s.context(session, refs),
        )
    }
}

fn relative(p: &Path) -> bool {
    p.to_str().is_some()
        && !p.as_os_str().is_empty()
        && p.components().all(|x| matches!(x, Component::Normal(_)))
}
fn target(vaults: &[Vault], id: Uuid) -> Result<Target> {
    match storage::authorized_scope(vaults, id) {
        Some(Scope::Global) => Ok(Target::Global),
        Some(Scope::Isolated) => Ok(Target::Isolated(id)),
        None if vaults.iter().any(|v| v.id == id && v.pending()) => Err(Error::Pending),
        None => Err(Error::Denied),
    }
}
fn digest(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}
fn scoped<T>(t: Target, res: Result<T>) -> Result<T> {
    res.map_err(|e| match e {
        Error::Sql(_) | Error::Io(_) => Error::Unavailable(t, e.to_string()),
        _ => e,
    })
}

static LOCAL: OnceLock<Engine> = OnceLock::new();
pub fn local() -> Option<&'static Engine> {
    LOCAL.get()
}

pub fn confirmed(change: Change) {
    if let Some(engine) = LOCAL.get() {
        if matches!(change, Change::Opened(_)) {
            engine.generation.fetch_add(1, Ordering::SeqCst);
        }
        engine.notify(change);
    }
}
#[cfg(test)]
mod tests;

/// Saved bytes and their verified location. Load on a background executor.
pub struct Location {
    pub vault: Vault,
    pub source: String,
    pub evidence: Evidence,
}

impl Session {
    pub fn locate(&self, reference: Reference) -> Result<Option<Location>> {
        let Some(evidence) = self.resolve(reference).wait()? else {
            return Ok(None);
        };
        let r = &evidence.reference;
        let all = storage::load(&self.engine.file)?;
        if !all
            .iter()
            .any(|v| v.id == self.vault && v.scope_version == r.owner_version)
            || target(&all, self.vault)? != target(&all, r.vault)?
        {
            return Ok(None);
        }
        let Some(vault) = all
            .iter()
            .find(|v| v.id == r.vault && v.scope_version == r.scope_version)
        else {
            return Ok(None);
        };
        let Some(source) = index::source(&all, vault, &r.path) else {
            return Ok(None);
        };
        if digest(&source) != r.revision
            || source.get(evidence.range.clone()) != Some(evidence.text.as_str())
        {
            return Ok(None);
        }
        self.check()?;
        if storage::load(&self.engine.file)? != all {
            return Err(Error::Stale);
        }
        Ok(Some(Location {
            vault: vault.clone(),
            source,
            evidence,
        }))
    }
}

/// Opaque, single-use handoff. No Markdown or permission is transferred.
pub struct Destination {
    reference: Reference,
    origin: Uuid,
    range: std::ops::Range<usize>,
}

impl Session {
    pub fn destination(&self, r: Reference) -> Result<Option<(Vault, Destination)>> {
        if r.vault == self.vault {
            return Err(Error::Denied);
        }
        let Some(location) = self.locate(r)? else {
            return Ok(None);
        };
        Ok(Some((
            location.vault,
            Destination {
                reference: location.evidence.reference,
                origin: self.vault,
                range: location.evidence.range,
            },
        )))
    }

    /// Stage a distinct destination session under the current cancellation epoch.
    /// Only the UI commit (Opened) invalidates the original session.
    pub fn preview_arrival(&self, destination: Destination) -> Result<Option<Location>> {
        if destination.origin != self.vault
            || destination.reference.session != (self.generation, self.vault)
        {
            return Err(Error::Stale);
        }
        let next = Self {
            vault: destination.reference.vault,
            ..self.clone()
        };
        next.arrive(destination)
    }

    fn arrive(&self, destination: Destination) -> Result<Option<Location>> {
        let mut r = destination.reference;
        let all = storage::load(&self.engine.file)?;
        if r.engine != self.engine.id
            || r.vault != self.vault
            || target(&all, self.vault)? != Target::Global
            || target(&all, destination.origin)? != Target::Global
            || !all
                .iter()
                .any(|v| v.id == destination.origin && v.scope_version == r.owner_version)
        {
            return Err(Error::Denied);
        }
        // resolve reconstructs the reference from SQLite and compares every field.
        r.session = (self.generation, self.vault);
        r.owner_version = r.scope_version;
        let location = self.locate(r)?;
        if storage::load(&self.engine.file)? != all {
            return Err(Error::Stale);
        }
        Ok(location.filter(|l| l.evidence.range == destination.range))
    }
}
