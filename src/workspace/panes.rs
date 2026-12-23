use super::*;

/// Nota que se está leyendo. Vale mientras `read_id` siga siendo el de la pestaña.
pub(super) struct Loading {
    pub read_id: u64,
    pub path: PathBuf,
    /// La espera ya se nota: hay que enseñar que sigue en marcha.
    pub slow: bool,
    pub cloud: bool,
}

#[derive(Default)]
pub(super) struct Tab {
    #[cfg(any(windows, target_os = "macos"))]
    pub(super) surface: std::rc::Rc<super::embedded::Surface>,
    pub id: usize,
    pub board: Option<canvases::Board>,
    pub note: Option<(PathBuf, SharedString)>,
    pub editor: Option<Entity<input::TextInput>>,
    /// Vista previa con formato junto al Markdown puro, en la misma pestaña.
    pub preview: Option<Entity<input::TextInput>>,
    pub preview_scroll: ScrollHandle,
    /// Desplazamiento del Markdown y de la vista previa en el último cuadro: el que cambió
    /// arrastra al otro.
    pub scrolled: std::cell::Cell<(Pixels, Pixels)>,
    pub read_id: u64,
    pub loading: Option<Loading>,
    /// Notas abiertas en esta pestaña: cada una entra con su propio gesto.
    pub opened: usize,
    pub error: Option<String>,
    pub scroll: ScrollHandle,
    pub backlinks: backlinks::Backlinks,
    /// La pestaña enseña el mapa de nodos en vez de una nota.
    pub map: Option<(Entity<mapping::NoteMap>, Subscription)>,
    /// El archivo SQL de la pestaña se ve como diagrama en vez de como código.
    pub schema: Option<(Entity<schema_map::SchemaMap>, Subscription)>,
    /// La Base de la pestaña se ve como tabla en vez de como YAML.
    pub base: Option<(Entity<super::bases_view::BasesView>, Subscription)>,
    /// La pestaña enseña el diagrama de todas las tablas de la bóveda.
    pub tables: Option<sql_files::VaultTables>,
    /// La pestaña enseña una vista de un plugin.
    pub plugin: Option<super::plugin_ui::PluginTab>,
    /// La pestaña enseña el diario continuo.
    pub journal: Option<(Entity<super::journal_view::JournalView>, Subscription)>,
    /// La pestaña enseña una página web.
    #[cfg(any(windows, target_os = "macos"))]
    pub web: Option<super::web::WebTab>,
}

impl Tab {
    /// Con la vista previa abierta, los dos lados van a la par: se desplaza el que no se
    /// movió hasta la misma proporción que el que sí, para ver siempre lo que se edita.
    pub fn sync_scroll(&self) {
        if self.preview.is_none() {
            return;
        }
        let (source, preview) = (&self.scroll, &self.preview_scroll);
        let (most_source, most_preview) = (source.max_offset().y, preview.max_offset().y);
        if most_source <= px(0.) || most_preview <= px(0.) {
            return;
        }
        let (at_source, at_preview) = (source.offset().y, preview.offset().y);
        let (was_source, was_preview) = self.scrolled.get();
        if at_source != was_source {
            let to = at_source * (most_preview / most_source);
            preview.set_offset(point(preview.offset().x, to));
            self.scrolled.set((at_source, to));
        } else if at_preview != was_preview {
            let to = at_preview * (most_source / most_preview);
            source.set_offset(point(source.offset().x, to));
            self.scrolled.set((to, at_preview));
        }
    }

    /// Si `field` es el editor o la vista previa de esta pestaña.
    pub fn owns(&self, field: &Entity<input::TextInput>) -> bool {
        self.editor.as_ref() == Some(field) || self.preview.as_ref() == Some(field)
    }
    /// No enseña nada todavía: se puede usar para lo siguiente que se abra.
    pub fn blank(&self) -> bool {
        #[cfg(any(windows, target_os = "macos"))]
        if self.web.is_some() {
            return false;
        }
        self.shown().is_none()
            && self.map.is_none()
            && self.journal.is_none()
            && self.tables.is_none()
            && self.plugin.is_none()
    }
    /// La pestaña tiene abierto un archivo SQL.
    pub fn is_base(&self) -> bool {
        self.path().is_some_and(crate::bases::is_base)
    }
    pub fn is_sql(&self) -> bool {
        self.path().is_some_and(crate::sql::is_sql)
    }
    pub fn path(&self) -> Option<&Path> {
        self.note.as_ref().map(|(path, _)| path.as_path())
    }
    pub fn loading(&self) -> Option<&Loading> {
        self.loading
            .as_ref()
            .filter(|loading| loading.read_id == self.read_id)
    }
    /// Lo que la persona acaba de pedir, aunque todavía no haya llegado.
    pub fn shown(&self) -> Option<&Path> {
        self.loading()
            .map(|loading| loading.path.as_path())
            .or_else(|| self.board.as_ref().map(|b| b.path.as_path()))
            .or(self.path())
    }
    pub fn dirty(&self, cx: &App) -> bool {
        match (&self.note, &self.editor) {
            (Some((_, base)), Some(editor)) => editor.read(cx).content != *base,
            _ => false,
        }
    }
    pub fn finish_read(&mut self, id: u64, path: PathBuf, result: io::Result<String>) {
        if id != self.read_id {
            return;
        }
        self.loading = None;
        match result {
            Ok(text) => {
                self.map = None;
                self.journal = None;
                self.schema = None;
                self.base = None;
                self.tables = None;
                self.plugin = None;
                self.board = None;
                #[cfg(any(windows, target_os = "macos"))]
                {
                    self.web = None;
                    self.surface = Default::default();
                }
                self.opened += 1;
                self.note = Some((path, text.into()));
                self.error = None;
                self.scroll = ScrollHandle::new();
            }
            Err(e) => self.error = Some(format!("{} · {e}", path.display())),
        }
    }
}

pub(super) struct Pane {
    pub tabs: Vec<Tab>,
    pub current: usize,
    pub strip: ScrollHandle,
}

impl Pane {
    fn new(id: usize) -> Self {
        Self {
            tabs: vec![Tab {
                id,
                ..Default::default()
            }],
            current: 0,
            strip: ScrollHandle::new(),
        }
    }
    pub fn activate(&mut self, index: usize) {
        self.current = index;
        self.strip.scroll_to_item(index);
    }
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }
}

#[derive(Clone, Copy)]
pub(super) enum Direction {
    Right,
    Down,
}

pub(super) enum Layout {
    Leaf(usize),
    Split(Direction, Box<Layout>, Box<Layout>),
}

impl Layout {
    fn split(&mut self, target: usize, new: usize, direction: Direction) {
        match self {
            Self::Leaf(id) if *id == target => {
                *self = Self::Split(
                    direction,
                    Box::new(Self::Leaf(target)),
                    Box::new(Self::Leaf(new)),
                )
            }
            Self::Leaf(_) => {}
            Self::Split(_, a, b) => {
                a.split(target, new, direction);
                b.split(target, new, direction);
            }
        }
    }

    // Promote the sibling into the freed space and focus its nearest leaf.
    fn remove(&mut self, target: usize) -> Option<usize> {
        let Self::Split(_, first, second) = self else {
            return None;
        };
        let sibling = match (&**first, &**second) {
            (Self::Leaf(id), _) if *id == target => second,
            (_, Self::Leaf(id)) if *id == target => first,
            _ => return first.remove(target).or_else(|| second.remove(target)),
        };
        *self = std::mem::replace(sibling.as_mut(), Self::Leaf(target));
        Some(self.first())
    }

    fn first(&self) -> usize {
        match self {
            Self::Leaf(id) => *id,
            Self::Split(_, a, _) => a.first(),
        }
    }
}

pub(super) struct Panes {
    pub layout: Layout,
    pub items: HashMap<usize, Pane>,
    pub active: usize,
    next: usize,
}

impl Default for Panes {
    fn default() -> Self {
        Self {
            layout: Layout::Leaf(0),
            items: HashMap::from([(0, Pane::new(0))]),
            active: 0,
            next: 1,
        }
    }
}

impl Panes {
    pub fn tabs(&self) -> impl Iterator<Item = &Tab> {
        self.items.values().flat_map(|pane| &pane.tabs)
    }
    pub fn tabs_mut(&mut self) -> impl Iterator<Item = &mut Tab> {
        self.items.values_mut().flat_map(|pane| &mut pane.tabs)
    }
    pub fn current(&mut self) -> &mut Tab {
        let pane = self.items.get_mut(&self.active).unwrap();
        &mut pane.tabs[pane.current]
    }

    pub fn add(&mut self, id: usize) {
        let pane = self.items.get_mut(&id).unwrap();
        pane.tabs.push(Tab {
            id: self.next,
            ..Default::default()
        });
        self.next += 1;
        pane.activate(pane.tabs.len() - 1);
        self.active = id;
    }

    /// Una pestaña nueva al final del panel que no pasa a ser la actual. Devuelve su id.
    pub fn add_behind(&mut self, id: usize) -> usize {
        let pane = self.items.get_mut(&id).unwrap();
        let tab = self.next;
        pane.tabs.push(Tab {
            id: tab,
            ..Default::default()
        });
        self.next += 1;
        tab
    }

    /// El primer panel de la disposición.
    pub fn layout_first(&self) -> usize {
        self.layout.first()
    }

    pub fn split(&mut self, id: usize, direction: Direction) {
        self.layout.split(id, self.next, direction);
        self.active = self.next;
        self.items.insert(self.next, Pane::new(self.next));
        self.next += 1;
    }

    pub fn relocate(&mut self, tab_id: usize, destination: usize, slot: usize) {
        let Some((source, index)) = self.items.iter().find_map(|(&id, pane)| {
            pane.tabs
                .iter()
                .position(|t| t.id == tab_id)
                .map(|i| (id, i))
        }) else {
            return;
        };
        if !self.items.contains_key(&destination) {
            return;
        }
        let pane = self.items.get_mut(&source).unwrap();
        let tab = pane.tabs.remove(index);
        let mut slot = slot;
        if source == destination {
            if index < slot {
                slot -= 1;
            }
        } else {
            self.after_removal(source, index);
        }
        let target = self.items.get_mut(&destination).unwrap();
        let slot = slot.min(target.tabs.len());
        target.tabs.insert(slot, tab);
        target.activate(slot);
        self.active = destination;
    }

    /// Cierra lo que enseñe `path`, o algo de dentro si es una carpeta.
    pub fn close_path(&mut self, path: &Path) {
        let targets: Vec<_> = self
            .items
            .iter()
            .flat_map(|(&id, p)| {
                p.tabs.iter().enumerate().rev().filter_map(move |(i, t)| {
                    (t.path().is_some_and(|p| p.starts_with(path))
                        || t.board.as_ref().is_some_and(|b| b.path.starts_with(path)))
                    .then_some((id, i))
                })
            })
            .collect();
        for (id, i) in targets {
            self.close(id, i);
        }
    }

    pub fn close(&mut self, id: usize, index: usize) {
        self.items.get_mut(&id).unwrap().tabs.remove(index);
        self.after_removal(id, index);
    }

    /// Enseña la primera pestaña que cumpla `matches`, en el panel que esté.
    pub fn reveal(&mut self, matches: impl Fn(&Tab) -> bool) -> bool {
        let mut ids: Vec<usize> = self.items.keys().copied().collect();
        ids.sort();
        for id in ids {
            let pane = self.items.get_mut(&id).unwrap();
            if let Some(index) = pane.tabs.iter().position(&matches) {
                pane.activate(index);
                self.active = id;
                return true;
            }
        }
        false
    }

    /// Cierra las pestañas del panel menos la de id `keep` (o todas, sin ella).
    pub fn close_except(&mut self, id: usize, keep: Option<usize>) {
        let pane = self.items.get_mut(&id).unwrap();
        pane.tabs.retain(|tab| Some(tab.id) == keep);
        pane.current = 0;
        if pane.tabs.is_empty() {
            self.after_removal(id, 0);
        } else {
            pane.activate(0);
        }
    }

    fn after_removal(&mut self, id: usize, index: usize) {
        let pane = self.items.get_mut(&id).unwrap();
        if !pane.tabs.is_empty() {
            let current = if index < pane.current {
                pane.current - 1
            } else {
                pane.current.min(pane.tabs.len() - 1)
            };
            pane.activate(current);
        } else if self.items.len() == 1 {
            self.add(id);
        } else {
            self.items.remove(&id);
            let neighbor = self.layout.remove(id).expect("panel in layout");
            if self.active == id {
                self.active = neighbor;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Direction, Panes};

    #[test]
    fn closing_nested_panels_restores_sibling_and_preserves_other_tabs() {
        let mut panes = Panes::default();
        panes.add(0);
        let selected = panes.current().id;
        panes.split(0, Direction::Right);
        let right = panes.active;
        panes.split(right, Direction::Down);
        panes.close(panes.active, 0);
        assert_eq!(panes.active, right);
        panes.close(right, 0);
        assert_eq!(panes.current().id, selected);
        panes.close(0, 0);
        assert_eq!(panes.current().id, selected);
        panes.close(0, 0);
        assert_ne!(panes.current().id, selected);
        assert!(panes.current().note.is_none());
        assert_eq!(panes.items.len(), 1);
    }

    #[test]
    fn closing_others_keeps_one_tab_and_closing_all_leaves_an_empty_one() {
        let mut panes = Panes::default();
        panes.add(0);
        panes.add(0);
        let kept = panes.items[&0].tabs[1].id;
        panes.close_except(0, Some(kept));
        assert_eq!(panes.items[&0].tabs.len(), 1);
        assert_eq!(panes.current().id, kept);
        panes.close_except(0, None);
        assert_eq!(panes.items[&0].tabs.len(), 1);
        assert_ne!(panes.current().id, kept);
        // En un panel de varios, cerrar todo quita el panel.
        panes.split(0, Direction::Right);
        let right = panes.active;
        panes.add(right);
        panes.close_except(right, None);
        assert_eq!(panes.items.len(), 1);
        assert_eq!(panes.active, 0);
    }

    #[test]
    fn reveal_shows_the_tab_that_matches_in_any_panel() {
        let mut panes = Panes::default();
        panes.current().read_id = 7;
        panes.add(0);
        panes.split(0, Direction::Right);
        assert!(panes.reveal(|tab| tab.read_id == 7));
        assert_eq!(panes.active, 0);
        assert_eq!(panes.items[&0].current, 0);
        assert!(!panes.reveal(|tab| tab.read_id == 8));
        assert_eq!(panes.active, 0);
    }

    #[test]
    fn moves_tabs_without_replacing_identity_or_pending_reads() {
        let mut panes = Panes::default();
        panes.current().read_id = 9;
        panes.add(0);
        panes.relocate(0, 0, 2);
        assert_eq!(panes.current().id, 0);
        assert_eq!(panes.items[&0].current, 1);
        panes.split(0, Direction::Right);
        let right = panes.active;
        panes.relocate(0, right, 0);
        assert_eq!(panes.current().read_id, 9);
        assert_eq!(panes.items[&right].current, 0);
        panes.relocate(1, right, usize::MAX);
        assert_eq!(panes.items.len(), 1);
        assert_eq!(panes.items[&right].tabs.len(), 3);
        assert_eq!(panes.current().id, 1);
        panes.relocate(1, 42, 0);
        assert_eq!(panes.current().id, 1);
    }

    #[test]
    fn a_requested_note_shows_at_once_until_it_arrives_or_is_replaced() {
        use super::{Loading, Path};
        let mut tab = super::Tab::default();
        tab.finish_read(0, "A.md".into(), Ok("a".into()));
        tab.read_id = 1;
        tab.loading = Some(Loading {
            read_id: 1,
            path: "B.md".into(),
            slow: false,
            cloud: false,
        });
        assert_eq!(tab.shown(), Some(Path::new("B.md")));
        assert_eq!(tab.path(), Some(Path::new("A.md")));
        // Editar o volver a la nota anterior anula la lectura.
        tab.read_id = 2;
        assert_eq!(tab.shown(), Some(Path::new("A.md")));
        tab.finish_read(1, "B.md".into(), Ok("b".into()));
        assert_eq!(tab.path(), Some(Path::new("A.md")));
    }
}
