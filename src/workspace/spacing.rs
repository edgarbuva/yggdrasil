//! Espacios de trabajo en la ventana: guardar cómo están los paneles y pestañas con un nombre,
//! y volver a esa disposición. Al cambiar, lo que no está en el espacio nuevo se cierra y se
//! suelta (`trim_soon`). Lo que se guarda vive en `crate::spaces`.
use super::*;
use crate::spaces::{self, JOURNAL, MAP, Shape, Space};
use panes::Layout;

impl Workspace {
    /// La disposición de ahora. Solo cuentan las notas, el mapa y el diario.
    pub(super) fn capture_space(&self) -> Shape {
        fn walk(view: &Workspace, node: &Layout) -> Shape {
            match node {
                Layout::Leaf(id) => {
                    let pane = &view.panes.items[id];
                    let mut tabs = Vec::new();
                    let mut current = 0;
                    for (i, tab) in pane.tabs.iter().enumerate() {
                        let entry = if tab.map.is_some() {
                            Some(MAP.to_owned())
                        } else if tab.journal.is_some() {
                            Some(JOURNAL.to_owned())
                        } else {
                            tab.path()
                                .filter(|p| {
                                    p.extension().is_some_and(|e| e == "md")
                                        || crate::sql::is_sql(p)
                                        || crate::bases::is_base(p)
                                })
                                .and_then(|p| p.strip_prefix(&view.vault.path).ok())
                                .map(|p| {
                                    p.components()
                                        .map(|c| c.as_os_str().to_string_lossy())
                                        .collect::<Vec<_>>()
                                        .join("/")
                                })
                        };
                        if let Some(entry) = entry {
                            if i == pane.current {
                                current = tabs.len();
                            }
                            tabs.push(entry);
                        }
                    }
                    Shape::Pane { tabs, current }
                }
                Layout::Split(direction, a, b) => Shape::Split {
                    down: matches!(direction, panes::Direction::Down),
                    first: Box::new(walk(view, a)),
                    second: Box::new(walk(view, b)),
                },
            }
        }
        walk(self, &self.panes.layout)
    }

    pub(super) fn save_space(&mut self, name: String, cx: &mut Context<Self>) {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        let shape = self.capture_space();
        let summary = spaces::summary(&shape);
        let (data, root) = (storage::data(), self.vault.path.clone());
        let saved = data.and_then(|data| {
            spaces::save(
                &data,
                &root,
                Space {
                    name: name.clone(),
                    shape,
                },
            )
        });
        match saved {
            Ok(()) => self.announce(format!("Espacio «{name}» guardado: {summary}."), cx),
            Err(e) => self.announce(format!("No se pudo guardar el espacio. {e}"), cx),
        }
    }

    pub(super) fn remove_space(&mut self, name: String, cx: &mut Context<Self>) {
        let removed =
            storage::data().and_then(|data| spaces::remove(&data, &self.vault.path, &name));
        match removed {
            Ok(()) => self.announce(format!("Se borró el espacio «{name}»."), cx),
            Err(e) => self.announce(format!("No se pudo borrar el espacio. {e}"), cx),
        }
    }

    /// Los espacios guardados de esta bóveda, para elegir en la paleta.
    pub(super) fn saved_spaces(&self) -> Vec<Space> {
        storage::data()
            .map(|data| spaces::load(&data, &self.vault.path))
            .unwrap_or_default()
    }

    /// Cambia a la disposición `shape`. Llega aquí tras guardar lo pendiente (`navigate`).
    pub(super) fn apply_space(
        &mut self,
        shape: Shape,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.vault.path.clone();
        let shape = shape.keep(&|t| root.join(t).is_file());
        // Lo de antes se suelta entero: editores, mapas, vistas.
        self.panes = Default::default();
        self.build_space(shape, 0, window, cx);
        let first = self.panes.layout_first();
        self.panes.active = first;
        self.focus_editor(window, cx);
        self.trim_soon(window, cx);
        cx.notify();
    }

    fn build_space(
        &mut self,
        shape: Shape,
        pane: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match shape {
            Shape::Split {
                down,
                first,
                second,
            } => {
                let direction = if down {
                    panes::Direction::Down
                } else {
                    panes::Direction::Right
                };
                self.panes.split(pane, direction);
                let new = self.panes.active;
                self.build_space(*first, pane, window, cx);
                self.build_space(*second, new, window, cx);
            }
            Shape::Pane { tabs, current } => {
                let root = self.vault.path.clone();
                for (i, entry) in tabs.iter().enumerate() {
                    if i > 0 {
                        self.panes.add_behind(pane);
                    }
                    let tab = {
                        let p = self.panes.items.get_mut(&pane).unwrap();
                        p.current = p.tabs.len() - 1;
                        p.tabs[p.current].id
                    };
                    self.panes.active = pane;
                    match entry.as_str() {
                        MAP => self.open_map(pane, window, cx),
                        JOURNAL => self.open_journal(pane, window, cx),
                        path => {
                            let path = path.split('/').fold(root.clone(), |p, part| p.join(part));
                            self.read_into(Some(tab), path, window, cx);
                        }
                    }
                }
                let p = self.panes.items.get_mut(&pane).unwrap();
                let shown = current.min(p.tabs.len().saturating_sub(1));
                p.activate(shown);
            }
        }
    }
}
