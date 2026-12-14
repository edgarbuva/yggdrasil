use super::*;

impl Workspace {
    pub(super) fn open_fragment(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(l) = &self.lookup else { return };
        let (Some(session), Some(d)) = (l.session.clone(), &l.search.detail) else {
            return;
        };
        let reference = d.reference.clone();
        let field = l.field.clone();
        let revision = l.search.revision;
        let task = cx
            .background_executor()
            .spawn(async move { session.locate(reference) });
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |v, w, cx| {
                if v.blocked() {
                    return;
                }
                let Some(l) = v
                    .lookup
                    .as_mut()
                    .filter(|l| l.field == field && l.search.revision == revision)
                else {
                    return;
                };
                match result {
                    Ok(Some(location))
                        if location.vault.id == v.vault.id
                            && location.vault.path == v.vault.path =>
                    {
                        v.reveal_location(location, w, cx)
                    }
                    Ok(_) | Err(memory::Error::Denied | memory::Error::Stale) => {
                        if let Some(d) = &l.search.detail {
                            let stale = d.reference.clone();
                            l.search
                                .retain(|r| r.vault != stale.vault || r.path != stale.path);
                        }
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

    fn reveal_location(
        &mut self,
        location: memory::Location,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = location.vault.path.join(location.evidence.reference.path);
        self.lookup = None;
        let existing = self.panes.items.iter().find_map(|(&id, p)| {
            p.tabs
                .iter()
                .position(|t| t.path() == Some(&path))
                .map(|i| (id, i))
        });
        if let Some((id, i)) = existing {
            self.panes.active = id;
            self.panes.items.get_mut(&id).unwrap().activate(i);
            let tab = self.panes.current();
            tab.read_id += 1;
            tab.loading = None;
            tab.error = None;
            if !self
                .panes
                .tabs()
                .any(|t| t.path() == Some(&path) && t.dirty(cx))
            {
                for t in self.panes.tabs_mut().filter(|t| t.path() == Some(&path)) {
                    if let (Some((_, base)), Some(editor)) = (&mut t.note, &t.editor)
                        && base.as_ref() != location.source
                    {
                        *base = location.source.clone().into();
                        editor.update(cx, |e, cx| e.sync(base.clone(), cx));
                    }
                }
            }
        } else {
            if self.panes.current().shown().is_some() {
                self.panes.add(self.panes.active);
            }
            let id = self.panes.current().id;
            self.install(id, path, Ok(location.source.clone()), false, w, cx);
        }
        if let Some(editor) = self.panes.current().editor.clone() {
            w.focus(&editor.read(cx).focus_handle(cx), cx);
            if editor.read(cx).content.as_ref() != location.source {
                self.announce(
                    "La nota abierta difiere de la revisión guardada. Se conservó el texto.",
                    cx,
                );
                return;
            }
            editor.update(cx, |e, cx| {
                e.highlight_fragment(location.evidence.range, w, cx)
            });
        }
    }
}
