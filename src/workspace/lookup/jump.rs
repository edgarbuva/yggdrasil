use super::*;

/// Markdown and the index both use byte offsets into the unnormalized UTF-8 source.
pub(super) fn editor_range(
    content: &str,
    saved: &str,
    e: &memory::Evidence,
) -> Option<std::ops::Range<usize>> {
    (content == saved && content.get(e.range.clone()) == Some(e.text.as_str()))
        .then(|| e.range.clone())
}

impl Workspace {
    pub(super) fn open_fragment(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(l) = &self.lookup else { return };
        let Some(d) = &l.search.detail else { return };
        let r = d.reference.clone();
        if r.vault == self.vault.id {
            self.resolve_fragment(r, w, cx)
        } else {
            self.navigate(Navigation::Fragment(Box::new(r)), w, cx);
        }
    }

    pub(in crate::workspace) fn restore_lookup_focus(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(l) = &self.lookup {
            w.focus(&l.field.read(cx).focus_handle(cx), cx);
        }
    }

    pub(in crate::workspace) fn resolve_fragment(
        &mut self,
        reference: Reference,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.restore_lookup_focus(w, cx);
        let Some(l) = &self.lookup else { return };
        let Some(session) = l.session.clone() else {
            return;
        };
        if l.search
            .detail
            .as_ref()
            .is_none_or(|d| d.reference != reference)
        {
            return;
        }
        let field = l.field.clone();
        let revision = l.search.revision;
        let local = reference.vault == self.vault.id;
        enum Jump {
            Here(memory::Location),
            Away(memory::Location, Vec<Entry>),
        }
        let delivery = session.delivery();
        let task = cx.background_executor().spawn(async move {
            if local {
                session.locate(reference).map(|l| l.map(Jump::Here))
            } else {
                let Some((vault, dest)) = session.destination(reference)? else {
                    return Ok(None);
                };
                let entries = browse(&vault.path)?;
                Ok(session
                    .preview_arrival(dest)?
                    .filter(|l| l.vault == vault)
                    .map(|l| Jump::Away(l, entries)))
            }
        });
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |v, w, cx| {
                if v.blocked() || !delivery() {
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
                    Ok(Some(Jump::Here(location)))
                        if location.vault.id == v.vault.id
                            && location.vault.path == v.vault.path =>
                    {
                        v.reveal_location(location, w, cx)
                    }
                    Ok(Some(Jump::Away(location, entries))) => {
                        v.replace_session(location.vault.clone(), entries, w, cx);
                        v.reveal_location(location, w, cx)
                    }
                    Ok(_) | Err(memory::Error::Denied | memory::Error::Pending | memory::Error::Stale) => {
                        if let Some(d) = &l.search.detail {
                            let stale = d.reference.clone();
                            l.selection.retain(|r|r.vault!=stale.vault || r.path!=stale.path);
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
        let path = location.vault.path.join(&location.evidence.reference.path);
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
            let Some(range) = editor_range(
                &editor.read(cx).content,
                &location.source,
                &location.evidence,
            ) else {
                self.announce(
                    "La nota abierta difiere de la revisión guardada. Se conservó el texto.",
                    cx,
                );
                return;
            };
            editor.update(cx, |e, cx| e.highlight_fragment(range, w, cx));
        }
    }
}
