//! Enlaces entre notas vistos desde la ventana: mantiene al día el grafo de la bóveda, abre o crea
//! la nota de un enlace, enseña quién enlaza con la que se lee y corrige los enlaces al moverla.
use super::*;
use crate::links::{self, Graph, Move};
use panes::Tab;
use std::sync::Arc;

/// Notas que se enseñan al final de otra, y líneas de cada una.
const MAX_SOURCES: usize = 100;
const MAX_LINES: usize = 3;

#[derive(Default)]
pub(super) struct Links {
    /// `None` hasta terminar la primera lectura.
    graph: Option<Arc<Graph>>,
    /// Sube con cada cambio que se pueda ver.
    rev: u64,
    /// Distingue las lecturas de una bóveda de las de la siguiente.
    session: u64,
    scanning: bool,
    again: bool,
    /// Título al que ir cuando la nota llegue.
    jump: Option<(PathBuf, String)>,
}

impl Links {
    /// El grafo de la bóveda, cuando ya se leyó.
    pub(super) fn graph(&self) -> Option<&Arc<Graph>> {
        self.graph.as_ref()
    }

    /// Sube con cada cambio del grafo que se pueda ver.
    pub(super) fn rev(&self) -> u64 {
        self.rev
    }
}

pub(super) struct Source {
    path: PathBuf,
    name: SharedString,
    folder: String,
    icon: Option<SharedString>,
    lines: Vec<SharedString>,
}

/// Lo que se enseña al final de una nota. Lo anterior se queda mientras llega lo nuevo.
#[derive(Default)]
pub(super) struct Backlinks {
    asked: Option<(PathBuf, u64)>,
    path: PathBuf,
    sources: Vec<Source>,
    total: usize,
    /// Menciones sin enlazar: solo se buscan al pedirlo, y se sueltan al cambiar de nota.
    mentions: Option<Mentions>,
    /// Notas parecidas sin enlazar: igual, solo al pedirlo.
    similar: Option<Similars>,
}

/// Cuántas notas parecidas se enseñan.
const MAX_SIMILAR: usize = 6;

pub(super) struct Similars {
    path: PathBuf,
    /// Ruta, nombre y motivo. `None` mientras se calcula.
    found: Option<Vec<(PathBuf, SharedString, SharedString)>>,
    _task: Task<()>,
}

/// Cuántas notas con menciones se enseñan.
const MAX_MENTIONS: usize = 30;

pub(super) struct Mentions {
    path: PathBuf,
    /// `None` mientras se busca.
    found: Option<Vec<(PathBuf, SharedString, Vec<crate::mentions::Mention>)>>,
    _task: Task<()>,
}

fn lines(text: &str, graph: &Graph, from: &str, to: &str) -> Vec<SharedString> {
    let mut lines: Vec<SharedString> = Vec::new();
    for link in links::find(text) {
        if lines.len() == MAX_LINES {
            break;
        }
        let target = graph.names.resolve(&text[link.target.clone()], from);
        if target.as_deref() == Some(to) {
            let line = links::excerpt(text, &link).into();
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    lines
}

fn collect(root: &Path, graph: &Graph, to: &str) -> (Vec<Source>, usize) {
    let all = graph.sources(to);
    let total = all.len();
    let sources = all
        .into_iter()
        .take(MAX_SOURCES)
        .map(|id| {
            let path = links::path(root, &id);
            let text = outside::read(&path).unwrap_or_default();
            Source {
                name: links::name(&id).to_owned().into(),
                folder: links::folder(&id).replace('/', " / "),
                icon: graph.names.icon(&id).cloned(),
                lines: lines(&text, graph, &id, to),
                path,
            }
        })
        .collect();
    (sources, total)
}

/// Corrige en el disco los enlaces de las notas cerradas cuando otra se mueve.
pub(super) struct Relink {
    root: PathBuf,
    old: Option<Arc<Graph>>,
    open: Vec<PathBuf>,
}

pub(super) struct Relinked {
    root: PathBuf,
    graph: Graph,
    change: Move,
    links: usize,
    notes: usize,
    failed: usize,
}

impl Relink {
    /// Se llama con la nota ya en `new`.
    pub fn run(self, registry: Option<&Path>, old: &Path, new: &Path) -> Option<Relinked> {
        let (from, to) = (links::id(&self.root, old)?, links::id(&self.root, new)?);
        self.rewrite(registry, old, new, |names| Move::new(from, to, names))
    }

    /// Lo mismo con una carpeta entera, ya en `new`.
    pub fn run_folder(self, registry: Option<&Path>, old: &Path, new: &Path) -> Option<Relinked> {
        let (from, to) = (
            folders::folder_id(&self.root, old)?,
            folders::folder_id(&self.root, new)?,
        );
        self.rewrite(registry, old, new, |names| Move::folder(from, to, names))
    }

    fn rewrite(
        self,
        registry: Option<&Path>,
        old: &Path,
        new: &Path,
        change: impl FnOnce(Arc<links::Names>) -> Move,
    ) -> Option<Relinked> {
        let mut graph = Graph::scan(&self.root, self.old.as_deref());
        let change = change(graph.names.clone());
        let (mut links, mut notes, mut failed) = (0, 0, 0);
        for id in change.affected(&graph) {
            let path = links::path(&self.root, &id);
            let shown = folders::repath(&path, new, old).unwrap_or_else(|| path.clone());
            // Las abiertas se corrigen en su editor, donde puede haber cambios sin guardar.
            if self.open.contains(&shown) {
                continue;
            }
            let saved = outside::read(&path).and_then(|text| {
                let Some((next, count)) = change.rewrite(&text, &id) else {
                    return Ok(None);
                };
                let saved = outside::save(registry, &path, &text, &next)?;
                Ok(Some((saved.text, count)))
            });
            match saved {
                Ok(Some((text, count))) => {
                    graph.learn(&id, &text);
                    links += count;
                    notes += 1;
                }
                Ok(None) => {}
                Err(_) => failed += 1,
            }
        }
        Some(Relinked {
            root: self.root,
            graph,
            change,
            links,
            notes,
            failed,
        })
    }
}

fn summary(links: usize, notes: usize) -> String {
    let links = match links {
        1 => "1 enlace actualizado".into(),
        _ => format!("{links} enlaces actualizados"),
    };
    match notes {
        1 => format!("{links} en 1 hoja"),
        _ => format!("{links} en {notes} hojas"),
    }
}

/// Dónde crear la nota de un enlace roto: junto a la que lo tiene, salvo que diga la carpeta.
fn missing(root: &Path, from: &Path, target: &str) -> io::Result<(PathBuf, String)> {
    let target = target.trim().replace('\\', "/");
    let (dir, name) = match target.rsplit_once('/') {
        Some((dir, name)) => {
            let parts: Vec<_> = dir.split('/').filter(|part| !part.is_empty()).collect();
            if !parts.iter().all(|part| storage::valid(part)) {
                return Err(io::Error::other("La carpeta del enlace no es válida."));
            }
            let dir = parts.iter().fold(root.to_owned(), |dir, p| dir.join(p));
            (dir, name.to_owned())
        }
        None => (from.parent().unwrap_or(root).to_owned(), target),
    };
    controls::note_name(&name)?;
    Ok((dir, name))
}

impl Workspace {
    fn id(&self, path: &Path) -> Option<links::Id> {
        links::id(&self.vault.path, path)
    }

    /// Olvida la bóveda anterior y lee la actual.
    pub(super) fn reset_links(&mut self, cx: &mut Context<Self>) {
        self.links = Links {
            session: self.links.session + 1,
            rev: self.links.rev + 1,
            ..Default::default()
        };
        self.survey_links(cx);
    }

    /// Pone al día el grafo con lo que haya en el disco. Solo lee las notas que cambiaron.
    pub(super) fn survey_links(&mut self, cx: &mut Context<Self>) {
        self.survey_types(cx);
        self.survey_notes(cx);
        if self.links.scanning {
            self.links.again = true;
            return;
        }
        self.links.scanning = true;
        let (session, rev) = (self.links.session, self.links.rev);
        let (root, old) = (self.vault.path.clone(), self.links.graph.clone());
        let job = cx
            .background_executor()
            .spawn(async move { Graph::scan(&root, old.as_deref()) });
        cx.spawn(async move |this, cx| {
            let graph = job.await;
            this.update(cx, |view, cx| {
                if view.links.session != session {
                    return;
                }
                view.links.scanning = false;
                let again = std::mem::take(&mut view.links.again);
                // Algo cambió aquí durante la lectura: lo leído puede ser anterior.
                let stale = view.links.rev != rev;
                if !stale {
                    view.adopt_links(graph, cx);
                }
                if again || stale {
                    view.survey_links(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn adopt_links(&mut self, graph: Graph, cx: &mut Context<Self>) {
        if self.links.graph.as_deref() != Some(&graph) {
            self.links.graph = Some(Arc::new(graph));
            self.links.rev += 1;
            cx.notify();
        }
        self.relate(cx);
    }

    /// Cuenta a los editores qué notas hay y cuál es la suya.
    pub(super) fn relate(&self, cx: &mut Context<Self>) {
        let Some(graph) = &self.links.graph else {
            return;
        };
        for tab in self.panes.tabs() {
            if let (Some(editor), Some(id)) = (&tab.editor, tab.path().and_then(|p| self.id(p))) {
                editor.update(cx, |field, cx| field.relate(&graph.names, &id, cx));
            }
            if let Some((map, _)) = &tab.map {
                map.update(cx, |map, cx| map.set_graph(graph, cx));
            }
        }
    }

    /// Abre el mapa de nodos en el panel `pane`: en la pestaña actual si está vacía, si no
    /// en una nueva.
    pub(super) fn open_map(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        let center = self.panes.items[&pane]
            .tab()
            .path()
            .and_then(|path| self.id(path));
        let current = self.panes.items[&pane].tab();
        if !current.blank() {
            self.panes.add(pane);
        }
        let map = cx.new(mapping::NoteMap::new);
        let root = self.vault.path.clone();
        let events = cx.subscribe_in(&map, window, move |view, _, event, window, cx| {
            let mapping::MapEvent::Open(id) = event;
            // Una etiqueta no es un archivo: se buscan sus notas.
            if crate::map::is_tag(id) {
                view.open_palette_with(id, window, cx);
            } else {
                view.open_in_tab(links::path(&root, id), window, cx);
            }
        });
        map.update(cx, |map, cx| {
            map.set_center(center, cx);
            if let Some(graph) = &self.links.graph {
                map.set_graph(graph, cx);
            }
        });
        let pane = self.panes.items.get_mut(&pane).unwrap();
        let index = pane.current;
        pane.tabs[index].map = Some((map, events));
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Cuenta a los mapas abiertos qué nota se acaba de abrir.
    pub(super) fn center_maps(&self, path: &Path, cx: &mut Context<Self>) {
        let Some(id) = self.id(path) else { return };
        for tab in self.panes.tabs() {
            if let Some((map, _)) = &tab.map {
                map.update(cx, |map, cx| map.set_center(Some(id.clone()), cx));
            }
        }
    }

    /// Abre el diario continuo en el panel `pane`.
    pub(super) fn open_journal(
        &mut self,
        pane: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.panes.items[&pane].tab();
        if !current.blank() {
            self.panes.add(pane);
        }
        let root = self.vault.path.clone();
        let journal = cx.new(|cx| super::journal_view::JournalView::new(root, cx));
        let events = cx.subscribe_in(&journal, window, |view, _, event, window, cx| match event {
            super::journal_view::JournalEvent::Open(path) => {
                view.open_in_tab(path.clone(), window, cx)
            }
            super::journal_view::JournalEvent::Today => view.open_today(window, cx),
        });
        let pane = self.panes.items.get_mut(&pane).unwrap();
        let index = pane.current;
        pane.tabs[index].journal = Some((journal, events));
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Apunta lo que dice ahora una nota.
    pub(super) fn learn(&mut self, path: &Path, text: &str, cx: &mut Context<Self>) {
        self.advanced
            .touched(&self.vault.path, path, self.links.graph.as_deref());
        if crate::types::is_type_file(&self.vault.path, path) {
            self.survey_types(cx);
        }
        let journals: Vec<_> = self
            .panes
            .tabs()
            .filter_map(|t| t.journal.as_ref().map(|(j, _)| j.clone()))
            .collect();
        for journal in journals {
            journal.update(cx, |j, cx| j.changed(path, text, cx));
        }
        let bases: Vec<_> = self
            .panes
            .tabs()
            .filter_map(|t| t.base.as_ref().map(|(b, _)| b.clone()))
            .collect();
        for base in bases {
            base.update(cx, |b, cx| b.changed(path, cx));
        }
        // Las notas abiertas que incrustan esta se rehacen con su texto nuevo.
        let editors: Vec<_> = self
            .panes
            .tabs()
            .flat_map(|t| t.editor.iter().chain(t.preview.iter()).cloned())
            .collect();
        for editor in editors {
            editor.update(cx, |e, cx| e.embed_changed(path, text, cx));
        }
        let Some(id) = self.id(path) else { return };
        if let Some(graph) = &mut self.links.graph
            && Arc::make_mut(graph).learn(&id, text)
        {
            self.links.rev += 1;
            self.relate(cx);
        }
    }

    pub(super) fn forget(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(id) = self.id(path) else { return };
        if let Some(graph) = &mut self.links.graph {
            Arc::make_mut(graph).forget(&id);
            self.links.rev += 1;
            self.relate(cx);
        }
    }

    /// Olvida las notas de una carpeta borrada.
    pub(super) fn forget_folder(&mut self, folder: &Path, cx: &mut Context<Self>) {
        let Some(id) = folders::folder_id(&self.vault.path, folder) else {
            return;
        };
        if let Some(graph) = &mut self.links.graph {
            Arc::make_mut(graph).forget_folder(&id);
            self.links.rev += 1;
            self.relate(cx);
        }
    }

    /// Abre la nota de un enlace. Si no existe la crea; con `open` falso, solo eso.
    pub(super) fn follow_link(
        &mut self,
        from: PathBuf,
        link: &input::NoteLink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(graph), Some(at)) = (&self.links.graph, self.id(&from)) else {
            return;
        };
        let (name, title) = graph.names.split(&link.target, &at);
        let title = title.filter(|title| !title.is_empty()).map(str::to_owned);
        if let Some(id) = graph.names.resolve(&link.target, &at) {
            if link.open {
                self.open_at(links::path(&self.vault.path, &id), title, window, cx);
            }
            return;
        }
        let root = self.vault.path.clone();
        let (dir, name) = match missing(&root, &from, name) {
            Ok(place) => place,
            Err(e) => {
                self.explorer.error = Some(format!("No se pudo crear «{name}». {e}"));
                cx.notify();
                return;
            }
        };
        let (open, session) = (link.open, self.links.session);
        let job = cx.background_executor().spawn(async move {
            let result = explorer::ensure_directory(&root, &dir).and_then(|_| {
                match controls::create_note(&dir, &name) {
                    // Otro programa la creó antes: sirve igual.
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                        Ok(dir.join(controls::note_name(&name)?))
                    }
                    other => other,
                }
            });
            (name, result)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (name, result) = job.await;
            this.update_in(cx, |view, window, cx| {
                if view.links.session != session {
                    return;
                }
                match result {
                    Ok(path) => {
                        if let Some(entries) = view.visible_entries(path.parent()) {
                            explorer::insert_entry(entries, &path, false);
                        }
                        view.learn(&path, "", cx);
                        view.survey_links(cx);
                        if open {
                            view.open_at(path, None, window, cx);
                        }
                    }
                    Err(e) => {
                        view.explorer.error = Some(format!("No se pudo crear «{name}». {e}"));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn open_at(
        &mut self,
        path: PathBuf,
        title: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.links.jump = title.map(|title| (path.clone(), title));
        if self.panes.current().path() == Some(&path) {
            self.jump(&path, window, cx);
        }
        self.navigate(Navigation::Open(path), window, cx);
    }

    /// Va al título que pedía el enlace con el que se abrió `path`.
    pub(super) fn jump(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal_change(path, window, cx);
        let Some((_, title)) = self.links.jump.take_if(|(wanted, _)| wanted == path) else {
            return;
        };
        if let Some(editor) = self.panes.current().editor.clone() {
            editor.update(cx, |field, cx| field.go_to_heading(&title, window, cx));
        }
    }

    // -------------------------------------------------------------- Al mover una nota

    pub(super) fn relink(&self) -> Relink {
        Relink {
            root: self.vault.path.clone(),
            old: self.links.graph.clone(),
            open: self
                .panes
                .tabs()
                .filter_map(|tab| tab.path().map(Path::to_owned))
                .collect(),
        }
    }

    pub(super) fn relinked(&mut self, done: Relinked, window: &mut Window, cx: &mut Context<Self>) {
        if done.root != self.vault.path {
            return;
        }
        let (mut links, mut notes) = (done.links, done.notes);
        // El grafo se leyó del disco después de mover: es el bueno.
        self.links.rev += 1;
        self.links.graph = Some(Arc::new(done.graph));
        self.relate(cx);
        let mut seen: Vec<PathBuf> = Vec::new();
        for path in self.panes.tabs().filter_map(Tab::path) {
            if !seen.iter().any(|other| other == path) {
                seen.push(path.to_owned());
            }
        }
        for path in seen {
            let Some(id) = self.id(&path) else { continue };
            let editors: Vec<_> = self
                .panes
                .tabs()
                .filter(|tab| tab.path() == Some(&path))
                .filter_map(|tab| tab.editor.clone())
                .collect();
            let Some(text) = editors.first().map(|e| e.read(cx).content.clone()) else {
                continue;
            };
            let Some((next, count)) = done.change.rewrite(&text, &id) else {
                continue;
            };
            let next = SharedString::from(next);
            for editor in editors {
                editor.update(cx, |field, cx| field.absorb(next.clone(), cx));
            }
            links += count;
            notes += 1;
            self.learn(&path, &next, cx);
            self.schedule(path, window, cx);
        }
        if done.failed > 0 {
            self.explorer.error = Some(match done.failed {
                1 => "No se pudieron actualizar los enlaces de 1 hoja.".into(),
                n => format!("No se pudieron actualizar los enlaces de {n} hojas."),
            });
        } else if links > 0 {
            self.announce(summary(links, notes), cx);
        }
        cx.notify();
    }

    // -------------------------------------------------------------- Al final de la nota

    /// Busca quién enlaza con cada nota a la vista si algo cambió desde la última vez.
    pub(super) fn load_backlinks(&mut self, cx: &mut Context<Self>) {
        let Some(graph) = self.links.graph.clone() else {
            return;
        };
        let (root, rev) = (self.vault.path.clone(), self.links.rev);
        for pane in self.panes.items.values_mut() {
            let tab = &mut pane.tabs[pane.current];
            let Some(path) = tab.path().map(Path::to_owned) else {
                continue;
            };
            let key = (path, rev);
            if tab.backlinks.asked.as_ref() == Some(&key) {
                continue;
            }
            tab.backlinks.asked = Some(key.clone());
            let target = tab.id;
            let (graph, root) = (graph.clone(), root.clone());
            let job = cx.background_executor().spawn(async move {
                let found = links::id(&root, &key.0).map(|id| collect(&root, &graph, &id));
                (key, found.unwrap_or_default())
            });
            cx.spawn(async move |this, cx| {
                let (key, (sources, total)) = job.await;
                this.update(cx, |view, cx| {
                    let tab = view.panes.tabs_mut().find(|tab| tab.id == target);
                    if let Some(tab) = tab.filter(|t| t.backlinks.asked.as_ref() == Some(&key)) {
                        tab.backlinks.path = key.0;
                        tab.backlinks.sources = sources;
                        tab.backlinks.total = total;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
    }

    pub(super) fn backlinks(&self, tab: &Tab, path: &Path, cx: &Context<Self>) -> Option<Div> {
        let found = &tab.backlinks;
        let mentions = div()
            .child(self.mentions_block(tab, path, cx))
            .child(self.similar_block(tab, path, cx));
        if found.path != path || found.sources.is_empty() {
            return Some(
                div()
                    .w_full()
                    .max_w(theme::column(cx))
                    .pl(px(input::GUTTER - 10.))
                    .pr(px(30.))
                    .child(mentions),
            );
        }
        let t = theme::of(cx);
        let title = match found.total {
            1 => "Enlazada desde 1 hoja".into(),
            n => format!("Enlazada desde {n} hojas"),
        };
        let mut section = div()
            .w_full()
            .max_w(theme::column(cx))
            .pl(px(input::GUTTER - 10.))
            .pr(px(30.))
            .flex()
            .flex_col()
            .child(
                div()
                    .mx(px(10.))
                    .mt(px(20.))
                    .mb(px(8.))
                    .pt(px(16.))
                    .border_t_1()
                    .border_color(t.line)
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .text_color(t.muted)
                    .child(ui::icon("link", 14., t.faint))
                    .child(title),
            );
        for (n, source) in found.sources.iter().enumerate() {
            let target = source.path.clone();
            let hover = t.hover;
            section = section.child(
                div()
                    .id(("backlink", n))
                    .role(Role::Link)
                    .aria_label(source.name.clone())
                    .cursor_pointer()
                    .rounded(t.round(6.))
                    .px(px(10.))
                    .py(px(7.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(motion::hover(hover, 6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(header::badge(source.icon.as_ref(), 16., t.muted))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(source.name.clone()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(t.faint)
                                    .child(source.folder.clone()),
                            ),
                    )
                    .children(source.lines.iter().map(|line| {
                        div()
                            .pl(px(24.))
                            .text_size(px(13.))
                            .line_height(px(19.))
                            .text_color(t.muted)
                            .child(line.clone())
                    }))
                    .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                        if event.modifiers().secondary(cx) {
                            view.open_in_tab(target.clone(), window, cx);
                        } else {
                            view.navigate(Navigation::Open(target.clone()), window, cx);
                        }
                    })),
            );
        }
        if found.total > found.sources.len() {
            section = section.child(
                div()
                    .px(px(10.))
                    .py(px(6.))
                    .text_size(px(13.))
                    .text_color(t.faint)
                    .child(format!("y {} más", found.total - found.sources.len())),
            );
        }
        Some(section.child(mentions))
    }

    /// Calcula, fuera de la interfaz, las notas que se parecen a la de `tab` y no la enlazan.
    fn find_similar(&mut self, tab: usize, cx: &mut Context<Self>) {
        let Some(path) = self
            .panes
            .tabs()
            .find(|t| t.id == tab)
            .and_then(Tab::path)
            .map(Path::to_owned)
        else {
            return;
        };
        let root = self.vault.path.clone();
        // Ni las que enlazan con ella ni aquellas a las que ella enlaza.
        let linked: std::collections::HashSet<PathBuf> =
            match (self.links.graph.clone(), self.id(&path)) {
                (Some(graph), Some(id)) => graph
                    .edges()
                    .into_iter()
                    .filter_map(|(a, b)| {
                        if a == id {
                            Some(b)
                        } else if b == id {
                            Some(a)
                        } else {
                            None
                        }
                    })
                    .map(|id| links::path(&root, &id))
                    .collect(),
                _ => Default::default(),
            };
        let (scan_root, scan_path) = (root.clone(), path.clone());
        let job = cx.background_executor().spawn(async move {
            crate::similar::find(&scan_root, &scan_path, &|p| linked.contains(p), MAX_SIMILAR)
        });
        let task = cx.spawn(async move |this, cx| {
            let found = job.await;
            this.update(cx, |view, cx| {
                let Some(tab) = view.panes.tabs_mut().find(|t| t.id == tab) else {
                    return;
                };
                if let Some(s) = tab.backlinks.similar.as_mut() {
                    s.found = Some(
                        found
                            .iter()
                            .map(|f| {
                                let name = links::id(&root, &f.path)
                                    .map(|id| links::name(&id).to_owned())
                                    .unwrap_or_default();
                                (
                                    f.path.clone(),
                                    name.into(),
                                    crate::similar::reason(f).into(),
                                )
                            })
                            .collect(),
                    );
                    cx.notify();
                }
            })
            .ok();
        });
        if let Some(t) = self.panes.tabs_mut().find(|t| t.id == tab) {
            t.backlinks.similar = Some(Similars {
                path,
                found: None,
                _task: task,
            });
        }
        cx.notify();
    }

    /// «Enlazar»: la nota abierta gana un enlace a la parecida en su apartado «Relacionado».
    fn link_similar(
        &mut self,
        tab: usize,
        other: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self
            .panes
            .tabs()
            .find(|t| t.id == tab)
            .and_then(Tab::path)
            .map(Path::to_owned)
        else {
            return;
        };
        let (Some(graph), Some(from), Some(to)) =
            (self.links.graph.clone(), self.id(&path), self.id(&other))
        else {
            return;
        };
        let Some(target) = graph.names.shortest(&to, &from) else {
            return;
        };
        let text = match self.note_text(&path, cx) {
            Ok(text) => text,
            Err(e) => return self.announce(format!("No se pudo leer la hoja. {e}"), cx),
        };
        let new = crate::mcp::graph::add_related(&text, &format!("- [[{target}]]"));
        if let Err(e) = self.put_text(&path, &text, new, window, cx) {
            return self.announce(format!("No se pudo enlazar. {e}"), cx);
        }
        if let Some(found) = self
            .panes
            .tabs_mut()
            .find(|t| t.id == tab)
            .and_then(|t| t.backlinks.similar.as_mut())
            .and_then(|s| s.found.as_mut())
        {
            found.retain(|(p, _, _)| *p != other);
        }
        cx.notify();
    }

    fn similar_block(&self, tab: &Tab, path: &Path, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let id = tab.id;
        let state = tab.backlinks.similar.as_ref().filter(|s| s.path == path);
        let head = div()
            .mx(px(10.))
            .mt(px(12.))
            .mb(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(13.))
            .text_color(t.muted)
            .child(ui::icon("spark", 14., t.faint));
        let Some(state) = state else {
            return div().child(
                head.child(
                    div()
                        .id("find-similar")
                        .role(Role::Button)
                        .cursor_pointer()
                        .rounded(t.round(6.))
                        .px(px(4.))
                        .child(motion::hover(t.hover, 6.))
                        .child("Ver hojas parecidas")
                        .on_click(cx.listener(move |v, _, _, cx| v.find_similar(id, cx))),
                ),
            );
        };
        let Some(found) = &state.found else {
            return div().child(head.child("Buscando hojas parecidas…"));
        };
        let title = if found.is_empty() {
            "No hay hojas parecidas sin enlazar"
        } else {
            "Hojas parecidas sin enlazar"
        };
        let mut section = div().flex().flex_col().child(head.child(title));
        for (n, (other, name, why)) in found.iter().enumerate() {
            let (open, link) = (other.clone(), other.clone());
            section = section.child(
                div()
                    .px(px(10.))
                    .py(px(5.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .id(("similar-note", n))
                            .role(Role::Link)
                            .flex_1()
                            .min_w_0()
                            .cursor_pointer()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.5))
                                    .text_color(t.faint)
                                    .child(why.clone()),
                            )
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.navigate(Navigation::Open(open.clone()), w, cx)
                            })),
                    )
                    .child(div().id(("similar-link", n)).flex_none().child(
                        ui::button("link-similar", "Enlazar", ui::Kind::Plain, true, t).on_click(
                            cx.listener(move |v, _, w, cx| v.link_similar(id, link.clone(), w, cx)),
                        ),
                    )),
            );
        }
        section
    }

    /// Busca, fuera de la interfaz, las notas que nombran la de `tab` sin enlazarla.
    fn find_mentions(&mut self, tab: usize, cx: &mut Context<Self>) {
        let Some(path) = self
            .panes
            .tabs()
            .find(|t| t.id == tab)
            .and_then(Tab::path)
            .map(Path::to_owned)
        else {
            return;
        };
        let root = self.vault.path.clone();
        let linked: std::collections::HashSet<PathBuf> =
            match (self.links.graph.clone(), self.id(&path)) {
                (Some(graph), Some(id)) => graph
                    .sources(&id)
                    .into_iter()
                    .map(|id| links::path(&root, &id))
                    .collect(),
                _ => Default::default(),
            };
        let (scan_root, scan_path) = (root.clone(), path.clone());
        let job = cx.background_executor().spawn(async move {
            crate::mentions::scan(
                &scan_root,
                &scan_path,
                &|p| linked.contains(p),
                MAX_MENTIONS,
            )
        });
        let task = cx.spawn(async move |this, cx| {
            let found = job.await;
            this.update(cx, |view, cx| {
                let Some(tab) = view.panes.tabs_mut().find(|t| t.id == tab) else {
                    return;
                };
                if let Some(m) = tab.backlinks.mentions.as_mut() {
                    m.found = Some(
                        found
                            .into_iter()
                            .map(|(p, all)| {
                                let name = links::id(&root, &p)
                                    .map(|id| links::name(&id).to_owned())
                                    .unwrap_or_default();
                                (p, name.into(), all)
                            })
                            .collect(),
                    );
                    cx.notify();
                }
            })
            .ok();
        });
        if let Some(t) = self.panes.tabs_mut().find(|t| t.id == tab) {
            t.backlinks.mentions = Some(Mentions {
                path,
                found: None,
                _task: task,
            });
        }
        cx.notify();
    }

    /// «Enlazar»: la mención pasa a ser `[[enlace]]` en su nota, si sigue donde estaba.
    fn link_mention(
        &mut self,
        tab: usize,
        source: PathBuf,
        range: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(to) = self
            .panes
            .tabs()
            .find(|t| t.id == tab)
            .and_then(Tab::path)
            .map(Path::to_owned)
        else {
            return;
        };
        let (Some(graph), Some(from), Some(to_id)) =
            (self.links.graph.clone(), self.id(&source), self.id(&to))
        else {
            return;
        };
        let Some(target) = graph.names.shortest(&to_id, &from) else {
            return;
        };
        let text = match self.note_text(&source, cx) {
            Ok(text) => text,
            Err(e) => return self.announce(format!("No se pudo leer la hoja. {e}"), cx),
        };
        let own = self.note_text(&to, cx).unwrap_or_default();
        let names = crate::mentions::names(links::name(&to_id), &own);
        let still = crate::mentions::find(&text, &names)
            .into_iter()
            .any(|m| m.range == range);
        if !still {
            self.announce("Esa hoja cambió: vuelve a buscar las menciones.", cx);
            return;
        }
        let new = crate::mentions::link(&text, range.clone(), &target);
        if let Err(e) = self.put_text(&source, &text, new, window, cx) {
            return self.announce(format!("No se pudo enlazar. {e}"), cx);
        }
        // Se quita de la lista; las demás menciones de esa nota se corren.
        let shift = target.len()
            + 4
            + if text[range.clone()] == *target {
                0
            } else {
                range.len() + 1
            };
        let shift = shift as isize - range.len() as isize;
        if let Some(m) = self
            .panes
            .tabs_mut()
            .find(|t| t.id == tab)
            .and_then(|t| t.backlinks.mentions.as_mut())
            && let Some(found) = m.found.as_mut()
        {
            for (_, _, all) in found.iter_mut().filter(|(p, _, _)| *p == source) {
                all.retain(|m| m.range != range);
                for m in all.iter_mut().filter(|m| m.range.start > range.start) {
                    m.range = (m.range.start as isize + shift) as usize
                        ..(m.range.end as isize + shift) as usize;
                }
            }
            found.retain(|(_, _, all)| !all.is_empty());
        }
        cx.notify();
    }

    fn mentions_block(&self, tab: &Tab, path: &Path, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let id = tab.id;
        let state = tab.backlinks.mentions.as_ref().filter(|m| m.path == path);
        let head = div()
            .mx(px(10.))
            .mt(px(16.))
            .mb(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(13.))
            .text_color(t.muted)
            .child(ui::icon("search", 14., t.faint));
        let Some(state) = state else {
            return div().child(
                head.child(
                    div()
                        .id("find-mentions")
                        .role(Role::Button)
                        .cursor_pointer()
                        .rounded(t.round(6.))
                        .px(px(4.))
                        .child(motion::hover(t.hover, 6.))
                        .child("Buscar menciones sin enlazar")
                        .on_click(cx.listener(move |v, _, _, cx| v.find_mentions(id, cx))),
                ),
            );
        };
        let Some(found) = &state.found else {
            return div().child(head.child("Buscando menciones sin enlazar…"));
        };
        let title = match found.len() {
            0 => "Ninguna hoja la nombra sin enlazarla".to_owned(),
            1 => "Mencionada sin enlazar en 1 hoja".to_owned(),
            n if n >= MAX_MENTIONS => format!("Mencionada sin enlazar en {n} hojas o más"),
            n => format!("Mencionada sin enlazar en {n} hojas"),
        };
        let mut section = div().flex().flex_col().child(head.child(title));
        for (n, (source, name, all)) in found.iter().enumerate() {
            let open = source.clone();
            let mut card = div()
                .px(px(10.))
                .py(px(6.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(
                    div()
                        .id(("mention-note", n))
                        .role(Role::Link)
                        .cursor_pointer()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(name.clone())
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.navigate(Navigation::Open(open.clone()), w, cx)
                        })),
                );
            for (k, m) in all.iter().take(3).enumerate() {
                let (source, range) = (source.clone(), m.range.clone());
                card = card.child(
                    div()
                        .pl(px(14.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(13.))
                                .line_height(px(19.))
                                .text_color(t.muted)
                                .child(m.excerpt.clone()),
                        )
                        .child(
                            // Cada botón en su propio ámbito: todos se llaman igual.
                            div().id(("mention-link", n * 8 + k)).flex_none().child(
                                ui::button("link-mention", "Enlazar", ui::Kind::Plain, true, t)
                                    .on_click(cx.listener(move |v, _, w, cx| {
                                        v.link_mention(id, source.clone(), range.clone(), w, cx)
                                    })),
                            ),
                        ),
                );
            }
            section = section.child(card);
        }
        section
    }
}

#[cfg(test)]
mod tests {
    use super::{Graph, Path, Relink, collect, fs, io, missing, summary};

    #[test]
    fn backlinks_show_the_line_of_each_link() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("a"))?;
        fs::write(root.join("Plan.md"), "")?;
        fs::write(
            root.join("a/Uno.md"),
            "- ver [[Plan]]\n\nnada\n\n**Hoy**: [[plan|el plan]]",
        )?;
        let (found, total) = collect(root, &Graph::scan(root, None), "Plan");
        assert_eq!((total, found.len()), (1, 1));
        assert_eq!(found[0].folder, "a");
        assert_eq!(found[0].lines, ["ver Plan", "Hoy: el plan"]);
        Ok(())
    }

    #[test]
    fn renaming_updates_closed_notes_and_leaves_open_ones_to_the_editor() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let note = |name: &str| root.join(format!("{name}.md"));
        fs::write(note("Plan"), "yo: [[Plan]]")?;
        fs::write(note("Cerrada"), "[[Plan]] y [[plan#Hoy|x]]\r\n")?;
        fs::write(note("Abierta"), "[[Plan]]")?;
        let old = std::sync::Arc::new(Graph::scan(root, None));
        fs::rename(note("Plan"), note("Meta"))?;
        // Da igual si el grafo no estaba leído todavía.
        for graph in [Some(old), None] {
            fs::write(note("Cerrada"), "[[Plan]] y [[plan#Hoy|x]]\r\n")?;
            fs::write(note("Meta"), "yo: [[Plan]]")?;
            let job = Relink {
                root: root.to_owned(),
                old: graph,
                open: vec![note("Abierta")],
            };
            let done = job.run(None, &note("Plan"), &note("Meta")).unwrap();
            assert_eq!((done.links, done.notes, done.failed), (3, 2, 0));
            assert_eq!(
                fs::read_to_string(note("Cerrada"))?,
                "[[Meta]] y [[Meta#Hoy|x]]\r\n"
            );
            assert_eq!(fs::read_to_string(note("Meta"))?, "yo: [[Meta]]");
            assert_eq!(fs::read_to_string(note("Abierta"))?, "[[Plan]]");
            assert_eq!(done.graph.sources("Meta"), ["Cerrada".into()]);
        }
        Ok(())
    }

    #[test]
    fn missing_notes_stay_inside_the_vault() {
        let (root, from) = (Path::new("/v"), Path::new("/v/a/Y.md"));
        let place = |target| missing(root, from, target).map(|(dir, name)| dir.join(name));
        assert_eq!(place("Nueva").unwrap(), Path::new("/v/a/Nueva"));
        assert_eq!(place("b/c/Nueva").unwrap(), Path::new("/v/b/c/Nueva"));
        assert_eq!(place("/Nueva").unwrap(), Path::new("/v/Nueva"));
        assert!(place("../Nueva").is_err());
        assert!(place("a/..").is_err());
        assert!(place("a/").is_err());
    }

    #[test]
    fn the_notice_counts_links_and_notes() {
        assert_eq!(summary(1, 1), "1 enlace actualizado en 1 hoja");
        assert_eq!(summary(4, 3), "4 enlaces actualizados en 3 hojas");
    }
}
