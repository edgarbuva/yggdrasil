//! The worker is serial. Requests arriving before or during a scan can consume
//! the same result, but only after resolving their own UUID against its snapshot.
use super::*;
use std::sync::Mutex;

struct Request {
    submitted: std::time::Instant,
    id: Uuid,
    expected: Option<IndexScope>,
    op: Operation,
    result: mpsc::Sender<Result<()>>,
}

impl Request {
    fn resolve(&self, all: &[Vault]) -> Result<Target> {
        let t = target(all, self.id)?;
        if let Some(scope) = &self.expected
            && &IndexScope::resolve(all, self.id)? != scope
        {
            return Err(Error::Stale);
        }
        Ok(t)
    }
}

#[derive(Default)]
pub(super) struct Requests(Mutex<Vec<Arc<Request>>>);

impl Engine {
    pub fn refresh(&self, id: Uuid) -> Job<()> {
        self.enqueue(id, None, Operation::Refresh)
    }
    pub fn rebuild(&self, id: Uuid) -> Job<()> {
        self.enqueue(id, None, Operation::Rebuild)
    }

    /// User actions and retries must carry the exact scope displayed before dispatch.
    pub fn maintain(&self, scope: IndexScope, op: Operation) -> Job<()> {
        self.enqueue(scope.owner, Some(scope), op)
    }

    fn enqueue(&self, id: Uuid, expected: Option<IndexScope>, op: Operation) -> Job<()> {
        let (result, rx) = mpsc::channel();
        let request = Arc::new(Request {
            submitted: std::time::Instant::now(),
            id,
            expected,
            op,
            result,
        });
        let pending = self.events.requests.clone();
        let mut list = self.events.requests.0.lock().unwrap();
        if self
            .queue
            .send(Box::new({
                let request = request.clone();
                move |store| pending.process(store, &request)
            }))
            .is_ok()
        {
            list.push(request);
        } else {
            self.events
                .send(Progress::Rejected(Some(id), op, Error::Stopped.to_string()));
        }
        Job { rx, session: None }
    }
}

impl Requests {
    fn process(&self, store: &Store, request: &Arc<Request>) {
        {
            let mut list = self.0.lock().unwrap();
            let Some(pos) = list.iter().position(|r| Arc::ptr_eq(r, request)) else {
                return;
            };
            list.swap_remove(pos);
        }
        let op = request.op;
        let prepare = || {
            if !matches!(op, Operation::Refresh | Operation::Rebuild) {
                return Err(Error::Denied);
            }
            let all = storage::load(&store.file)?;
            Ok((request.resolve(&all)?, all))
        };
        let (t, all) = match prepare() {
            Ok(data) => data,
            Err(e) => {
                store
                    .events
                    .send(Progress::Rejected(Some(request.id), op, e.to_string()));
                let _ = request.result.send(Err(e));
                return;
            }
        };
        store.events.clear_error(Some(request.id));
        let outcome = store.sync(t, &all, op == Operation::Rebuild, true);
        let _ = request.result.send(outcome);
    }

    pub(super) fn finish(
        &self,
        events: &Events,
        t: Target,
        op: Operation,
        all: &[Vault],
        since: Option<std::time::Instant>,
        outcome: &Result<()>,
    ) {
        let mut list = self.0.lock().unwrap();
        // Close admission before observers can submit a retry from the terminal event.
        events.send(match outcome {
            Ok(()) => Progress::Finished(t, op),
            Err(e) => Progress::Failed(t, op, e.to_string()),
        });
        // A request submitted after a registry update may already describe
        // the new scope. Let its queued task resolve that snapshot itself.
        if matches!(outcome, Err(Error::Stale)) {
            return;
        }
        list.retain(|other| {
            if since.is_some_and(|start| other.submitted < start)
                || other.op != op
                || other.resolve(all).ok() != Some(t)
            {
                return true;
            }
            events.clear_error(Some(other.id));
            let joined = match outcome {
                Ok(()) => Ok(()),
                Err(Error::Suspended) => Err(Error::Suspended),
                Err(Error::Unavailable(_, message)) => Err(Error::Unavailable(t, message.clone())),
                Err(e) => Err(Error::Unavailable(t, e.to_string())),
            };
            let _ = other.result.send(joined);
            false
        });
    }
}
