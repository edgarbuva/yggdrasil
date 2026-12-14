mod jump;
mod selection;
mod view;
use super::*;
use selection::Selection;
use yggdrasil::memory::{self, Access, Reference, Results, Session};

const PAGE: usize = 40;

#[derive(Default)]
struct Search {
    revision: u64,
    pending: bool,
    result: Option<memory::Result<Results>>,
    selected: Option<usize>,
    detail: Option<Detail>,
    limit: usize,
    more: bool,
}
struct Detail {
    reference: Reference,
    text: Option<String>,
    scroll: ScrollHandle,
}
impl Search {
    fn results(&self) -> Option<&Results> {
        self.result.as_ref()?.as_ref().ok()
    }
    fn refresh_access(&mut self, old: &Access, new: &Access) {
        if !old.same_context(new) {
            self.clear();
        } else if self.pending && old != new {
            // A completed worker may still be waiting to deliver its old snapshot.
            self.clear();
            self.result = Some(Err(memory::Error::Stale));
        } else {
            self.retain(|r| new.includes(r));
        }
    }
    fn dismiss(&mut self) {
        self.revision += 1;
        self.detail = None;
    }
    fn retain(&mut self, mut keep: impl FnMut(&Reference) -> bool) {
        let Some(Ok(r)) = &mut self.result else {
            return;
        };
        let before = r.hits.len();
        r.hits.retain(|h| keep(&h.reference));
        if before != r.hits.len() {
            r.incomplete = true;
            self.selected = None;
            if self
                .detail
                .as_ref()
                .is_some_and(|d| !r.hits.iter().any(|h| h.reference == d.reference))
            {
                self.dismiss();
            }
        }
    }

    fn clear(&mut self) {
        self.revision += 1;
        self.selected = None;
        self.detail = None;
        self.pending = false;
        self.result = None;
        self.more = false;
        self.limit = PAGE;
    }
    fn begin(&mut self, text: &str) -> Option<u64> {
        self.clear();
        self.pending = text.chars().any(char::is_alphanumeric);
        self.pending.then_some(self.revision)
    }
    fn complete(&mut self, revision: u64, result: memory::Result<Results>) {
        if self.revision == revision && self.pending {
            self.pending = false;
            self.result = Some(result.map(|mut r| {
                self.more = r.hits.len() > self.limit;
                r.hits.truncate(self.limit);
                r
            }));
        }
    }
}

pub(super) struct Lookup {
    field: Entity<input::TextInput>,
    previous: Option<FocusHandle>,
    session: Option<Session>,
    search: Search,
    selection: Selection,
    scroll: ScrollHandle,
    _edits: Subscription,
    access: Option<memory::Result<Access>>,
}

impl Workspace {
    pub(super) fn open_lookup(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.blocked() || self.lookup.is_some() || self.prompt.is_some() {
            return;
        }
        self.start_lookup(
            self.engine
                .as_ref()
                .map(|engine| engine.activate(self.vault.id)),
            w,
            cx,
        );
    }

    fn start_lookup(&mut self, session: Option<Session>, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.explorer.dismiss();
        let field = cx.new(|cx| {
            let mut f = input::new(cx);
            f.placeholder = "Buscar en las notas guardadas".into();
            f.bare = true;
            f
        });
        let previous = w.focused(cx);
        w.focus(&field.read(cx).focus_handle(cx), cx);

        let edits = cx.subscribe(&field, |v, field, _: &input::Edited, cx| {
            if let Some(l) = v.lookup.as_mut().filter(|l| l.field == field) {
                l.selection.back();
                l.search.clear();
                cx.notify();
            }
        });
        self.lookup = Some(Lookup {
            session: session.clone(),
            search: Search::default(),
            selection: Selection::default(),
            scroll: ScrollHandle::new(),
            _edits: edits,
            field: field.clone(),
            previous,
            access: None,
        });
        if let Some(session) = session.clone() {
            self.watch_lookup(field.clone(), session, cx);
        }
        let task = cx
            .background_executor()
            .spawn(async move { session.ok_or(memory::Error::Stopped)?.access() });
        cx.spawn(async move |this, cx| {
            let access = task.await;
            this.update(cx, |v, cx| {
                if let Some(l) = v
                    .lookup
                    .as_mut()
                    .filter(|l| l.field == field && l.access.is_none())
                {
                    let submit = l.search.pending && access.is_ok();
                    l.search.pending = false;
                    l.access = Some(access);
                    if submit {
                        v.submit_lookup(cx);
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    // Recheck only the open view. Never let a late poll replace a newer search.
    fn watch_lookup(
        &self,
        field: Entity<input::TextInput>,
        session: Session,
        cx: &mut Context<Self>,
    ) {
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                executor.timer(Duration::from_secs(2)).await;
                let Ok(Some(snapshot)) = this.update(cx, |v, _| {
                    let l = v.lookup.as_ref().filter(|l| l.field == field)?;
                    let mut refs = l
                        .search
                        .results()
                        .map(|r| {
                            r.hits
                                .iter()
                                .map(|h| h.reference.clone())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    refs.extend(l.selection.refs.iter().cloned());
                    Some(
                        (!l.search.pending && l.access.is_some())
                            .then_some((l.search.revision, refs)),
                    )
                }) else {
                    break;
                };
                let Some((revision, refs)) = snapshot else {
                    continue;
                };
                let delivery = session.delivery();
                let session = session.clone();
                let (review, refs) = executor
                    .spawn(async move {
                        let review = match session.review(&refs) {
                            Err(memory::Error::Stale) => session.review(&refs),
                            other => other,
                        };
                        (review, refs)
                    })
                    .await;
                if this
                    .update(cx, |v, cx| {
                        let Some(l) = v
                            .lookup
                            .as_mut()
                            .filter(|l| l.field == field && l.search.revision == revision)
                        else {
                            return;
                        };
                        if !delivery() && review.is_ok() {
                            return;
                        }
                        if !l
                            .search
                            .results()
                            .into_iter()
                            .flat_map(|r| r.hits.iter().map(|h| &h.reference))
                            .chain(l.selection.refs.iter())
                            .eq(refs.iter())
                        {
                            return;
                        }
                        match review {
                            Ok((access, valid)) => {
                                let old = l.access.as_ref().and_then(|a| a.as_ref().ok());
                                if old == Some(&access) && valid.iter().all(|x| *x) {
                                    return;
                                }
                                if old.is_some_and(|a| !a.same_context(&access)) {
                                    l.selection.retain(|_| false);
                                    l.search.clear();
                                } else {
                                    let mut flags = valid.into_iter();
                                    l.search.retain(|_| flags.next().unwrap_or(false));
                                    l.selection.retain(|_| flags.next().unwrap_or(false));
                                }
                                l.access = Some(Ok(access));
                            }
                            Err(e) => {
                                l.search.clear();
                                if matches!(
                                    e,
                                    memory::Error::Stale
                                        | memory::Error::Denied
                                        | memory::Error::Suspended
                                ) {
                                    l.selection.retain(|_| false);
                                }
                                l.selection.back();
                                l.access = Some(Err(e));
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn replaced_index(&mut self, target: memory::Target, cx: &mut Context<Self>) {
        use yggdrasil::storage::Scope;
        let Some(l) = &mut self.lookup else { return };
        if let Some(Ok(access)) = &l.access
            && target
                == match access.scope {
                    Scope::Global => memory::Target::Global,
                    Scope::Isolated => memory::Target::Isolated(access.owner),
                }
        {
            let Some(engine) = &self.engine else { return };
            let stale = |r: &Reference| engine.superseded(target, r);
            let outdated = l
                .search
                .results()
                .is_some_and(|r| r.hits.iter().any(|h| stale(&h.reference)));
            if !outdated && !l.selection.refs.iter().any(stale) {
                return;
            }
            if outdated {
                l.search.clear();
            }
            l.selection.retain(|r| !stale(r));
            l.selection.back();
            l.selection.message = Some("Índice reconstruido. Repite la consulta.".into());
            cx.notify();
        }
    }

    pub(crate) fn invalidate_lookup(&mut self, id: uuid::Uuid, cx: &mut Context<Self>) {
        self.pause_maintenance(id, cx);
        let Some(l) = &mut self.lookup else { return };
        l.selection.retain(|r| self.vault.id != id && r.vault != id);
        if self.vault.id == id {
            l.search.clear();
            l.access = Some(Err(memory::Error::Suspended));
        } else if l.search.pending {
            if !matches!(&l.access,Some(Ok(a)) if a.name(id).is_some()) {
                return;
            }
            l.search.clear();
            l.search.result = Some(Err(memory::Error::Stale));
        } else {
            l.search.retain(|r| r.vault != id);
        }
        cx.notify();
    }

    pub(super) fn visible_sources(&self, id: uuid::Uuid) -> Vec<PathBuf> {
        let Some(l) = &self.lookup else { return vec![] };
        l.search
            .results()
            .into_iter()
            .flat_map(|r| r.hits.iter().map(|h| &h.reference))
            .chain(&l.selection.refs)
            .filter(|r| r.vault == id)
            .map(|r| r.path.clone())
            .collect()
    }

    pub(super) fn revoke_sources(
        &mut self,
        id: uuid::Uuid,
        revoked: &std::collections::HashSet<PathBuf>,
    ) {
        if let Some(l) = &mut self.lookup {
            let keep = |r: &Reference| r.vault != id || !revoked.contains(&r.path);
            l.search.retain(keep);
            l.selection.retain(keep);
        }
    }

    pub(super) fn refresh_lookup(&mut self, records: &[Vault]) {
        if let Some(l) = &mut self.lookup
            && let Some(session) = &l.session
        {
            let access = session.registered_access(records);
            if let (Some(Ok(old)), Ok(new)) = (&l.access, &access) {
                l.selection
                    .retain(|r| old.same_context(new) && new.includes(r));
                l.search.refresh_access(old, new);
            } else {
                l.selection.retain(|_| false);
                l.search.clear();
            }
            l.access = Some(access);
        }
    }

    fn expand_hit(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(l) = &mut self.lookup else { return };
        let Some(hit) = l.search.results().and_then(|r| r.hits.get(index)) else {
            return;
        };
        let Some(session) = l.session.clone() else {
            return;
        };
        let reference = hit.reference.clone();
        let field = l.field.clone();
        l.search.selected = Some(index);
        l.search.dismiss();
        let revision = l.search.revision;
        l.search.detail = Some(Detail {
            reference: reference.clone(),
            text: None,
            scroll: ScrollHandle::new(),
        });
        cx.notify();
        let delivery = session.delivery();
        let job = cx.background_executor().spawn(async move {
            let resolved = session.resolve(reference).wait();
            (session.access(), resolved)
        });
        cx.spawn(async move |this, cx| {
            let (access, resolved) = job.await;
            this.update(cx, |v, cx| {
                let Some(l) = v
                    .lookup
                    .as_mut()
                    .filter(|l| l.field == field && l.search.revision == revision)
                else {
                    return;
                };
                if !delivery() {
                    l.search.dismiss();
                    cx.notify();
                    return;
                }
                let Ok(current) = &access else {
                    l.search.clear();
                    l.access = Some(access);
                    cx.notify();
                    return;
                };
                if !matches!(&l.access,Some(Ok(old)) if old.same_context(current)) {
                    l.search.clear();
                } else {
                    l.search.retain(|r| current.includes(r));
                }
                l.access = Some(access);
                cx.notify();
                let Some(detail) = &mut l.search.detail else {
                    return;
                };
                match resolved {
                    Ok(Some(e)) => detail.text = Some(e.text),
                    Ok(None) | Err(memory::Error::Stale | memory::Error::Denied) => {
                        let stale = detail.reference.clone();
                        l.selection
                            .retain(|r| r.vault != stale.vault || r.path != stale.path);
                        l.search
                            .retain(|r| r.vault != stale.vault || r.path != stale.path);
                    }
                    Err(e) => {
                        l.search.clear();
                        l.search.result = Some(Err(e));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn submit_lookup(&mut self, cx: &mut Context<Self>) {
        self.request_page(PAGE, cx);
    }

    fn request_page(&mut self, limit: usize, cx: &mut Context<Self>) {
        let Some(l) = self.lookup.as_mut() else {
            return;
        };
        if l.access.is_none() {
            l.search.begin(&l.field.read(cx).content);
            cx.notify();
            return;
        }
        let (Some(session), Some(Ok(access))) = (l.session.clone(), l.access.as_ref()) else {
            return;
        };
        let field = l.field.clone();
        let text = field.read(cx).content.to_string();
        cx.notify();
        let Some(revision) = l.search.begin(&text) else {
            return;
        };
        l.search.limit = limit;
        if limit == PAGE {
            l.scroll = ScrollHandle::new();
        }
        let access = access.clone();
        let delivery = session.delivery();
        let job = cx.background_executor().spawn(async move {
            let current = session.access()?;
            if !access.same_context(&current) {
                return Err(memory::Error::Stale);
            }
            let result = session.search(text, limit + 1).wait();
            let after = session.access()?;
            if !current.same_context(&after) {
                return Err(memory::Error::Stale);
            }
            let result = result.map(|mut r| {
                r.hits.retain(|h| after.includes(&h.reference));
                r
            });
            Ok((after, result))
        });
        cx.spawn(async move |this, cx| {
            let response = job.await;
            this.update(cx, |v, cx| {
                let Some(l) = v
                    .lookup
                    .as_mut()
                    .filter(|l| l.field == field && l.search.revision == revision)
                else {
                    return;
                };
                if !delivery() {
                    l.search.complete(revision, Err(memory::Error::Stale));
                    cx.notify();
                    return;
                }
                match response {
                    Ok((access, result)) => {
                        l.access = Some(Ok(access));
                        l.search.complete(revision, result);
                        if limit > PAGE {
                            l.scroll.scroll_to_item(limit - PAGE);
                        }
                    }
                    Err(e) => {
                        l.search.clear();
                        l.access = Some(Err(e));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn close_lookup(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(l) = self.lookup.take() {
            w.focus(l.previous.as_ref().unwrap_or(&self.focus), cx);
            cx.notify();
        }
    }

    pub(super) fn lookup_key(
        &mut self,
        key: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(l) = &mut self.lookup else {
            return false;
        };
        if l.selection.preview.is_some() && matches!(key.key.as_str(), "escape" | "enter") {
            l.selection.back();
            cx.notify();
            return true;
        }
        let count = l.search.results().map_or(0, |r| r.hits.len());
        match key.key.as_str() {
            "escape" | "enter" if l.search.detail.is_some() => {
                l.search.dismiss();
                cx.notify();
            }
            "up" | "down" if count > 0 => {
                let down = key.key == "down";
                if let Some(d) = &l.search.detail {
                    let mut offset = d.scroll.offset();
                    offset.y += px(if down { -60. } else { 60. });
                    d.scroll.set_offset(offset);
                } else {
                    let index = match (l.search.selected, down) {
                        (None, true) => 0,
                        (None, false) => count - 1,
                        (Some(i), true) => (i + 1) % count,
                        (Some(i), false) => (i + count - 1) % count,
                    };
                    l.search.selected = Some(index);
                    l.scroll.scroll_to_item(index);
                }
                cx.notify();
            }
            "escape" => self.close_lookup(w, cx),
            "enter" if key.modifiers.secondary(cx) && l.search.more => {
                let limit = l.search.limit;
                self.request_page(limit + PAGE, cx);
            }
            "enter" => {
                if let Some(i) = l.search.selected {
                    self.expand_hit(i, cx)
                } else {
                    self.submit_lookup(cx)
                }
            }
            "tab" => {}
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests;
