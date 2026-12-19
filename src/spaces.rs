//! Espacios de trabajo: la disposición de paneles y pestañas guardada con un nombre. Es cosa de
//! la ventana: se guarda en la carpeta de datos, por bóveda, nunca dentro de las notas.
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{io, path::Path};

const KEY: &str = "spaces";
/// Espacios por bóveda y pestañas por panel: más que esto no se guarda.
const PER_VAULT: usize = 20;
const PER_PANE: usize = 30;
/// Pestañas que no son notas.
pub const MAP: &str = ":mapa";
pub const JOURNAL: &str = ":diario";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Shape {
    /// Un panel: sus pestañas (rutas desde la raíz con «/», o `MAP` y `JOURNAL`) y la que se ve.
    Pane { tabs: Vec<String>, current: usize },
    /// Dos mitades, una al lado de otra o (con `down`) una encima de otra.
    Split {
        down: bool,
        first: Box<Shape>,
        second: Box<Shape>,
    },
}

impl Shape {
    /// Cuántas pestañas tiene en total.
    pub fn count(&self) -> usize {
        match self {
            Self::Pane { tabs, .. } => tabs.len(),
            Self::Split { first, second, .. } => first.count() + second.count(),
        }
    }

    /// Cuántos paneles tiene.
    pub fn panes(&self) -> usize {
        match self {
            Self::Pane { .. } => 1,
            Self::Split { first, second, .. } => first.panes() + second.panes(),
        }
    }

    /// Sin las pestañas que ya no existen (`exists` dice si una ruta sigue ahí). Un panel que
    /// se queda vacío conserva una pestaña nueva.
    pub fn keep(self, exists: &dyn Fn(&str) -> bool) -> Self {
        match self {
            Self::Pane { tabs, current } => {
                let wanted = tabs.get(current).cloned();
                let tabs: Vec<String> = tabs
                    .into_iter()
                    .filter(|t| t == MAP || t == JOURNAL || exists(t))
                    .take(PER_PANE)
                    .collect();
                let current = wanted
                    .and_then(|w| tabs.iter().position(|t| *t == w))
                    .unwrap_or(0);
                Self::Pane { tabs, current }
            }
            Self::Split {
                down,
                first,
                second,
            } => Self::Split {
                down,
                first: Box::new(first.keep(exists)),
                second: Box::new(second.keep(exists)),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Space {
    pub name: String,
    pub shape: Shape,
}

/// Los espacios guardados de la bóveda `root`, en el orden en que se guardaron.
pub fn load(data: &Path, root: &Path) -> Vec<Space> {
    crate::storage::setting_in(data, KEY)
        .and_then(|all| {
            let list = all.get(root.to_string_lossy().as_ref())?.clone();
            serde_json::from_value(list).ok()
        })
        .unwrap_or_default()
}

fn store(data: &Path, root: &Path, edit: impl FnOnce(&mut Vec<Space>)) -> io::Result<()> {
    let vault = root.to_string_lossy().into_owned();
    let mut list = load(data, root);
    edit(&mut list);
    let value = serde_json::to_value(&list).map_err(io::Error::other)?;
    crate::storage::revise(data, KEY, |mut all| {
        if !all.is_object() {
            all = json!({});
        }
        let map = all.as_object_mut().unwrap();
        if list.is_empty() {
            map.remove(&vault);
        } else {
            map.insert(vault, value);
        }
        all
    })
}

/// Guarda un espacio. Uno con el mismo nombre se reemplaza; pasados los que caben, se olvida
/// el más antiguo.
pub fn save(data: &Path, root: &Path, space: Space) -> io::Result<()> {
    store(data, root, |list| {
        list.retain(|s| !s.name.eq_ignore_ascii_case(&space.name));
        list.push(space);
        while list.len() > PER_VAULT {
            list.remove(0);
        }
    })
}

pub fn remove(data: &Path, root: &Path, name: &str) -> io::Result<()> {
    store(data, root, |list| {
        list.retain(|s| !s.name.eq_ignore_ascii_case(name))
    })
}

/// «3 pestañas en 2 paneles»
pub fn summary(shape: &Shape) -> String {
    let (tabs, panes) = (shape.count(), shape.panes());
    let tabs = if tabs == 1 {
        "1 pestaña".to_owned()
    } else {
        format!("{tabs} pestañas")
    };
    if panes == 1 {
        tabs
    } else {
        format!("{tabs} en {panes} paneles")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape() -> Shape {
        Shape::Split {
            down: false,
            first: Box::new(Shape::Pane {
                tabs: vec!["Ñandú.md".into(), "Borrada.md".into(), MAP.into()],
                current: 1,
            }),
            second: Box::new(Shape::Pane {
                tabs: vec![JOURNAL.into()],
                current: 0,
            }),
        }
    }

    #[test]
    fn spaces_are_saved_by_vault_replaced_by_name_and_removed() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let (data, root) = (dir.path(), Path::new("/bóveda"));
        save(
            data,
            root,
            Space {
                name: "Escribir".into(),
                shape: shape(),
            },
        )?;
        save(
            data,
            root,
            Space {
                name: "escribir".into(),
                shape: Shape::Pane {
                    tabs: vec![],
                    current: 0,
                },
            },
        )?;
        let list = load(data, root);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "escribir");
        assert!(load(data, Path::new("/otra")).is_empty());
        remove(data, root, "ESCRIBIR")?;
        assert!(load(data, root).is_empty());
        let saved = serde_json::to_value(Space {
            name: "a".into(),
            shape: shape(),
        })
        .unwrap();
        assert_eq!(saved["shape"]["kind"], "split");
        Ok(())
    }

    #[test]
    fn missing_notes_are_dropped_and_the_shown_tab_follows() {
        let kept = shape().keep(&|t| t != "Borrada.md");
        assert_eq!(summary(&kept), "3 pestañas en 2 paneles");
        let Shape::Split { first, .. } = kept else {
            panic!()
        };
        assert_eq!(
            *first,
            Shape::Pane {
                tabs: vec!["Ñandú.md".into(), MAP.into()],
                current: 0
            }
        );
    }
}
