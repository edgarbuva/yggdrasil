//! Bases: vistas de notas y sus propiedades guardadas en archivos `.base`, con un
//! subconjunto del formato de Obsidian (YAML). Sin GPUI: lo comparten la app y el MCP.
//! El formato está en `docs/bases.md`.
use saphyr::{LoadableYamlNode, Yaml};
use std::{collections::BTreeMap, path::Path};

pub mod expr;
pub mod query;

/// El YAML de una Base nueva: una tabla de las notas de `folder` (ruta dentro de la
/// bóveda, con `/`; vacía es toda la bóveda).
pub fn new_base_yaml(folder: &str) -> String {
    let folder = folder.trim_matches('/');
    let mut definition = serde_json::json!({
        "views": [{ "type": "table", "name": "Tabla", "order": ["file.name"] }]
    });
    if !folder.is_empty() {
        let quoted = folder.replace('\\', "\\\\").replace('"', "\\\"");
        definition["filters"] = serde_json::json!(format!("file.inFolder(\"{quoted}\")"));
    }
    query::to_yaml(&definition).unwrap_or_else(|_| "views:\n  - type: table\n".to_owned())
}

/// Si la ruta es la de una Base.
pub fn is_base(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("base"))
}

/// Una Base: filtro común, nombres visibles de las columnas y sus vistas.
#[derive(Debug, Default, PartialEq)]
pub struct Base {
    pub filters: Option<Filter>,
    pub names: BTreeMap<String, String>,
    pub views: Vec<View>,
    pub warnings: Vec<String>,
}

/// Una vista de la Base.
#[derive(Debug, Default, PartialEq)]
pub struct View {
    pub kind: String,
    pub name: String,
    pub filters: Option<Filter>,
    pub order: Vec<String>,
    /// Clave y si va de mayor a menor.
    pub sort: Vec<(String, bool)>,
    pub limit: Option<usize>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    And(Vec<Filter>),
    Or(Vec<Filter>),
    Not(Vec<Filter>),
    Expr(expr::Expr),
    /// Una expresión que no se entiende: la vista no lista filas.
    Bad {
        text: String,
        error: String,
    },
}

impl Base {
    pub fn parse(yaml: &str) -> Result<Base, String> {
        let docs = Yaml::load_from_str(yaml).map_err(|e| {
            let at = e.marker();
            format!(
                "No se puede leer el YAML (línea {}, columna {}): {}",
                at.line(),
                at.col() + 1,
                e.info()
            )
        })?;
        let mut base = Base::default();
        let Some(doc) = docs.first().filter(|d| !d.is_null()) else {
            return Ok(base);
        };
        let Some(map) = doc.as_mapping() else {
            return Err("Una Base es una lista de claves: filters, properties y views.".into());
        };
        for (name, value) in map {
            let name = text(name).unwrap_or_default();
            match name.as_str() {
                "filters" => base.filters = Some(filter(value)),
                "properties" => {
                    for (key_node, props) in value.as_mapping().into_iter().flatten() {
                        if let (Some(k), Some(shown)) = (
                            text(key_node),
                            props.as_mapping_get("displayName").and_then(text),
                        ) {
                            base.names.insert(key(&k), shown);
                        }
                    }
                }
                "views" => {
                    for node in value.as_vec().into_iter().flatten() {
                        base.views.push(view(node));
                    }
                }
                "formulas" | "summaries" => base
                    .warnings
                    .push(format!("«{name}» se conserva pero aún no se calcula.")),
                other => base
                    .warnings
                    .push(format!("«{other}» no se entiende y se deja como está.")),
            }
        }
        Ok(base)
    }

    /// La vista llamada `name`, o la primera.
    pub fn view(&self, name: Option<&str>) -> Option<&View> {
        match name {
            Some(name) => self.views.iter().find(|v| v.name == name),
            None => self.views.first(),
        }
    }
}

/// La clave de una referencia: `note.estado`, `note["estado"]` y `estado` son `estado`;
/// `file.name` y `formula.x` quedan tal cual.
pub fn key(reference: &str) -> String {
    let reference = reference.trim();
    if let Some(inner) = reference
        .strip_prefix("note[")
        .and_then(|r| r.strip_suffix(']'))
    {
        return inner.trim().trim_matches(['"', '\'']).to_owned();
    }
    reference
        .strip_prefix("note.")
        .unwrap_or(reference)
        .to_owned()
}

/// El texto de un escalar de YAML, sea cadena, número o casilla.
fn text(node: &Yaml) -> Option<String> {
    if let Some(s) = node.as_str() {
        return Some(s.to_owned());
    }
    if let Some(n) = node.as_integer() {
        return Some(n.to_string());
    }
    if let Some(f) = node.as_floating_point() {
        return Some(f.to_string());
    }
    node.as_bool().map(|b| b.to_string())
}

/// Un filtro: una expresión, o un grupo `and`, `or` o `not`.
fn filter(node: &Yaml) -> Filter {
    if let Some(source) = text(node) {
        return match expr::Expr::parse(&source) {
            Ok(e) => Filter::Expr(e),
            Err(error) => Filter::Bad {
                text: source,
                error,
            },
        };
    }
    if let Some(map) = node.as_mapping()
        && map.len() == 1
        && let Some((group, list)) = map.iter().next()
    {
        let items = || list.as_vec().into_iter().flatten().map(filter).collect();
        match text(group).as_deref() {
            Some("and") => return Filter::And(items()),
            Some("or") => return Filter::Or(items()),
            Some("not") => return Filter::Not(items()),
            _ => {}
        }
    }
    Filter::Bad {
        text: "(filtro)".into(),
        error: "Un filtro es una expresión o un grupo and, or o not con una lista.".into(),
    }
}

fn view(node: &Yaml) -> View {
    let mut view = View::default();
    for (name, value) in node.as_mapping().into_iter().flatten() {
        let name = text(name).unwrap_or_default();
        match name.as_str() {
            "type" => view.kind = text(value).unwrap_or_default(),
            "name" => view.name = text(value).unwrap_or_default(),
            "filters" => view.filters = Some(filter(value)),
            "order" => {
                view.order = value
                    .as_vec()
                    .into_iter()
                    .flatten()
                    .filter_map(text)
                    .collect()
            }
            "sort" => {
                for item in value.as_vec().into_iter().flatten() {
                    if let Some(property) = item.as_mapping_get("property").and_then(text) {
                        let descending = item
                            .as_mapping_get("direction")
                            .and_then(text)
                            .is_some_and(|d| d.eq_ignore_ascii_case("desc"));
                        view.sort.push((key(&property), descending));
                    }
                }
            }
            "limit" => {
                view.limit = value
                    .as_integer()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| *n > 0)
            }
            other => view
                .warnings
                .push(format!("«{other}» se conserva pero aún no se usa.")),
        }
    }
    if view.kind != "table" {
        view.warnings.push(format!(
            "La vista «{}» es de tipo «{}», que aún no se puede ver.",
            view.name, view.kind
        ));
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"filters:
  and:
    - file.inFolder("Libros")
    - 'estado != "leído"'
properties:
  estado:
    displayName: Estado
views:
  - type: table
    name: Por leer
    filters:
      or:
        - file.hasTag("novela")
        - 'paginas > 300'
    order: [file.name, autor, estado, paginas]
    sort:
      - property: paginas
        direction: DESC
    limit: 100
"#;

    #[test]
    fn reads_the_obsidian_example() {
        let base = Base::parse(EXAMPLE).unwrap();
        assert!(matches!(&base.filters, Some(Filter::And(list)) if list.len() == 2));
        assert_eq!(base.names["estado"], "Estado");
        let view = base.view(None).unwrap();
        assert_eq!(view.kind, "table");
        assert_eq!(view.name, "Por leer");
        assert_eq!(view.order, ["file.name", "autor", "estado", "paginas"]);
        assert_eq!(view.sort, [("paginas".to_owned(), true)]);
        assert_eq!(view.limit, Some(100));
        assert!(matches!(&view.filters, Some(Filter::Or(list)) if list.len() == 2));
        assert!(base.warnings.is_empty() && view.warnings.is_empty());
        assert_eq!(base.view(Some("Por leer")), Some(view));
        assert!(base.view(Some("Otra")).is_none());
    }

    #[test]
    fn unknown_keys_become_warnings() {
        let yaml = format!(
            "formulas:\n  x: \"1\"\nsummaries:\n  y: 'values.mean()'\n{}    groupBy:\n      property: autor\n  - type: cards\n    name: Tarjetas\n",
            EXAMPLE
        );
        let base = Base::parse(&yaml).unwrap();
        let all = base.warnings.join(" ");
        assert!(
            all.contains("formulas") && all.contains("summaries"),
            "{all}"
        );
        assert!(base.views[0].warnings.join(" ").contains("groupBy"));
        assert!(base.views[1].warnings.join(" ").contains("aún no"));
    }

    #[test]
    fn broken_yaml_is_an_error_with_its_line() {
        let error = Base::parse("views:\n  - type: table\n   name: [\n").unwrap_err();
        assert!(error.contains("línea"), "{error}");
    }

    #[test]
    fn references_name_the_same_property() {
        assert_eq!(key("note.estado"), "estado");
        assert_eq!(key("note[\"estado\"]"), "estado");
        assert_eq!(key("estado"), "estado");
        assert_eq!(key("file.name"), "file.name");
    }

    #[test]
    fn a_filter_can_be_a_plain_string() {
        let base =
            Base::parse("filters: 'estado == \"hecho\"'\nviews:\n  - type: table\n").unwrap();
        assert!(matches!(base.filters, Some(Filter::Expr(_))));
        assert_eq!(base.views[0].name, "");
    }
}
