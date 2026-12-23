//! Bases: vistas de notas y sus propiedades guardadas en archivos `.base`, con un
//! subconjunto del formato de Obsidian (YAML). Sin GPUI: lo comparten la app y el MCP.
//! El formato está en `docs/bases.md`.
use saphyr::{LoadableYamlNode, Yaml};
use std::{collections::BTreeMap, path::Path};

pub mod edit;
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

/// El lenguaje de un bloque de código que es una consulta viva: una Base en línea.
pub const QUERY_LANGUAGE: &str = "consulta";

/// Claves de arriba de una Base: con alguna, el bloque es el YAML de una Base.
const BASE_KEYS: [&str; 5] = ["filters", "properties", "views", "formulas", "summaries"];

/// Una consulta en línea (bloque `consulta`): el YAML de una Base, o uno o varios
/// filtros, uno por línea, que tienen que cumplirse todos. Sin vistas, una lista por
/// nombre.
pub fn inline(text: &str) -> Result<Base, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Escribe un filtro, como file.hasTag(\"idea\"), o el YAML de una Base.".into());
    }
    let yaml = Yaml::load_from_str(text).ok();
    let is_base = yaml
        .as_ref()
        .and_then(|docs| {
            docs.first()?
                .as_mapping()
                .map(|m| m.keys().any(|k| text_is_key(k)))
        })
        .unwrap_or(false);
    let mut base = if is_base {
        Base::parse(text)?
    } else {
        let lines: Vec<Filter> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|line| match expr::Expr::parse(line) {
                Ok(e) => Filter::Expr(e),
                Err(error) => Filter::Bad {
                    text: line.to_owned(),
                    error,
                },
            })
            .collect();
        Base {
            filters: Some(Filter::And(lines)),
            ..Base::default()
        }
    };
    if base.views.is_empty() {
        base.views.push(View {
            kind: "table".into(),
            name: "Lista".into(),
            order: vec!["file.name".into()],
            sort: vec![("file.name".into(), false)],
            ..View::default()
        });
    }
    Ok(base)
}

/// Una nota de la lista.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// Ruta desde la bóveda, sin `.md`.
    pub id: String,
    pub name: String,
    /// Las demás columnas, ya con su título: «Estado: hecho · Páginas: 320».
    pub rest: String,
}

/// Lo que se enseña de una consulta.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub hits: Vec<Hit>,
    /// Cuántas cumplen, sin contar la propia nota.
    pub total: usize,
}

/// Las filas de una tabla como lista, sin la nota que contiene la consulta.
pub fn found_of(table: query::Table, root: &Path, me: &Path, most: usize) -> Found {
    let mine = table.rows.iter().filter(|r| r.path == me).count();
    let titles: Vec<String> = table.columns.iter().map(|c| c.title.clone()).collect();
    let hits = table
        .rows
        .into_iter()
        .filter(|r| r.path != me)
        .take(most)
        .filter_map(|row| {
            let id = crate::links::id(root, &row.path)?.to_string();
            let mut cells = row.cells.into_iter();
            let name = cells.next().unwrap_or_default();
            let rest = cells
                .zip(titles.iter().skip(1))
                .filter(|(cell, _)| !cell.trim().is_empty())
                .map(|(cell, title)| format!("{title}: {cell}"))
                .collect::<Vec<_>>()
                .join(" · ");
            Some(Hit { id, name, rest })
        })
        .collect();
    Found {
        hits,
        total: table.total - mine,
    }
}

/// Notas que se escriben de cada consulta al exportar.
const EXPORTED: usize = 200;

/// Cambia cada bloque `consulta` por la lista de notas que cumplen, para exportar: lo
/// que se ve en la app, fijado en ese momento. `me` es la nota, que no se lista.
pub fn expand_queries(text: &str, root: &Path, me: &Path) -> String {
    use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
    if !text.contains(QUERY_LANGUAGE) {
        return text.to_owned();
    }
    let (mut out, mut last) = (String::new(), 0);
    let mut events = Parser::new(text).into_offset_iter();
    while let Some((event, range)) = events.next() {
        let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) = event else {
            continue;
        };
        if info.split_whitespace().next() != Some(QUERY_LANGUAGE) {
            continue;
        }
        let mut inner = String::new();
        for (event, _) in events.by_ref() {
            match event {
                Event::Text(part) => inner.push_str(&part),
                Event::End(TagEnd::CodeBlock) => break,
                _ => {}
            }
        }
        out.push_str(&text[last..range.start]);
        out.push_str(&listed(&inner, root, me));
        last = range.end;
    }
    out.push_str(&text[last..]);
    out
}

/// Una consulta como lista Markdown.
fn listed(source: &str, root: &Path, me: &Path) -> String {
    let found = inline(source)
        .and_then(|base| query::query(root, &base, None))
        .map(|table| found_of(table, root, me, EXPORTED));
    match found {
        Err(why) => format!("*Consulta: {why}*\n"),
        Ok(found) if found.hits.is_empty() => "*Ninguna hoja cumple la consulta.*\n".into(),
        Ok(found) => {
            let mut out = String::new();
            for hit in &found.hits {
                out.push_str(&format!("- {}", hit.name));
                if !hit.rest.is_empty() {
                    out.push_str(&format!(" ({})", hit.rest));
                }
                out.push('\n');
            }
            let more = found.total.saturating_sub(found.hits.len());
            if more > 0 {
                out.push_str(&format!("- … y {more} más\n"));
            }
            out
        }
    }
}

fn text_is_key(node: &Yaml) -> bool {
    text(node).is_some_and(|k| BASE_KEYS.contains(&k.as_str()))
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
    /// Las columnas calculadas, `formula.x`.
    pub formulas: expr::Formulas,
    /// Los resúmenes propios: una expresión sobre `values`.
    pub summaries: expr::Formulas,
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
    /// Kanban: la propiedad que hace las columnas (`groupBy`).
    pub group: Option<String>,
    /// Kanban: columnas en este orden, aunque estén vacías (`groups`).
    pub groups: Vec<String>,
    /// Calendario: la propiedad de fecha (`date`).
    pub date: Option<String>,
    /// Tarjetas: la propiedad con la portada (`image`); por defecto `cover`.
    pub image: Option<String>,
    /// Calendario: `week` enseña una semana; si no, un mes (`span`).
    pub span: Option<String>,
    /// Resumen de cada columna al pie: la clave y su nombre (`Sum`, `Average`…).
    pub summaries: Vec<(String, String)>,
    /// Kanban y tarjetas: las rutas en el orden en que se dejaron a mano (`cardOrder`).
    pub cards: Vec<String>,
    pub warnings: Vec<String>,
}

/// Tipos de vista que se pueden ver.
pub const VIEW_KINDS: [&str; 4] = ["table", "cards", "kanban", "calendar"];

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
                "formulas" | "summaries" => {
                    let known = if name == "formulas" {
                        &mut base.formulas
                    } else {
                        &mut base.summaries
                    };
                    for (name, source) in value.as_mapping().into_iter().flatten() {
                        let (Some(name), Some(source)) = (text(name), text(source)) else {
                            continue;
                        };
                        let expr = expr::Expr::parse(&source);
                        if let Err(why) = &expr {
                            base.warnings
                                .push(format!("La fórmula «{name}» no se entiende. {why}"));
                        }
                        known.insert(name, expr);
                    }
                }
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
            // `groupBy: estado` o, como Obsidian, `groupBy: { property: estado }`.
            "groupBy" => {
                view.group = text(value)
                    .or_else(|| value.as_mapping_get("property").and_then(text))
                    .map(|k| key(&k))
            }
            "groups" => {
                view.groups = value
                    .as_vec()
                    .into_iter()
                    .flatten()
                    .filter_map(text)
                    .collect()
            }
            "date" => view.date = text(value).map(|k| key(&k)),
            "span" => view.span = text(value),
            "summaries" => {
                view.summaries = value
                    .as_mapping()
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, v)| Some((key(&text(k)?), text(v)?)))
                    .collect()
            }
            "cardOrder" => {
                view.cards = value
                    .as_vec()
                    .into_iter()
                    .flatten()
                    .filter_map(text)
                    .collect()
            }
            "image" => view.image = text(value).map(|k| key(&k)),
            other => view
                .warnings
                .push(format!("«{other}» se conserva pero aún no se usa.")),
        }
    }
    if !VIEW_KINDS.contains(&view.kind.as_str()) {
        view.warnings.push(format!(
            "La vista «{}» es de tipo «{}», que aún no se puede ver.",
            view.name, view.kind
        ));
    }
    if view.kind == "kanban" && view.group.is_none() {
        view.warnings.push(format!(
            "La vista «{}» es un kanban sin groupBy: di qué propiedad hace las columnas.",
            view.name
        ));
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_inline_query_is_filters_or_a_base() {
        let lines = inline("file.hasTag(\"idea\")\n\n# comentario\nestado != \"hecho\"\n").unwrap();
        assert!(
            matches!(&lines.filters, Some(Filter::And(l)) if l.len() == 2
            && l.iter().all(|f| matches!(f, Filter::Expr(_))))
        );
        assert_eq!(lines.views.len(), 1);
        assert_eq!(lines.views[0].order, ["file.name"]);
        let base = inline("filters: file.inFolder(\"Ñu\")\nviews:\n  - type: table\n    order: [file.name, estado]\n").unwrap();
        assert_eq!(base.views[0].order, ["file.name", "estado"]);
        let no_views = inline("filters: estado == 1\n").unwrap();
        assert_eq!(no_views.views[0].name, "Lista");
        // Lo que no es un filtro no da una lista de toda la bóveda: da el error.
        let bad = inline("estado: hecho").unwrap();
        assert!(matches!(&bad.filters, Some(Filter::And(l)) if matches!(l[0], Filter::Bad { .. })));
        assert!(inline("  \n").is_err());
    }

    #[test]
    fn exporting_fixes_each_query_as_a_list() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("Una.md"), "---\nestado: hecho\n---\n#idea").unwrap();
        std::fs::write(root.join("Dos.md"), "#idea").unwrap();
        let me = root.join("Índice.md");
        let text = "# Ideas\n\n```consulta\nfilters: file.hasTag(\"idea\")\nviews:\n  - type: table\n    order: [file.name, estado]\n```\n\n```consulta\nfile.hasTag(\"nada\")\n```\n\n```consulta\nestado >\n```\n\n```rust\nconsulta\n```\n";
        std::fs::write(&me, text).unwrap();
        let out = expand_queries(text, root, &me);
        assert!(
            out.starts_with("# Ideas\n\n- Dos\n- Una (estado: hecho)\n"),
            "{out}"
        );
        assert!(out.contains("*Ninguna hoja cumple la consulta.*"), "{out}");
        assert!(out.contains("*Consulta: El filtro «estado >»"), "{out}");
        assert!(out.contains("```rust\nconsulta\n```"), "{out}");
        assert_eq!(expand_queries("sin nada", root, &me), "sin nada");
    }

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
            "formulas:\n  x: \"1\"\nsummaries:\n  y: 'values.mean()'\n{}    groupBy:\n      property: autor\n    columnSize: 3\n  - type: map\n    name: Mapa\n",
            EXAMPLE
        );
        let base = Base::parse(&yaml).unwrap();
        let all = base.warnings.join(" ");
        assert!(
            all.is_empty() && base.formulas.contains_key("x") && base.summaries.contains_key("y"),
            "{all}"
        );
        // groupBy ya se entiende (para un kanban); columnSize todavía no.
        assert_eq!(base.views[0].group.as_deref(), Some("autor"));
        assert!(base.views[0].warnings.join(" ").contains("columnSize"));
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
