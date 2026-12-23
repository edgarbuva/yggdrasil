//! Cambiar una Base desde sus botones: se toca solo la clave que cambia y el resto del
//! YAML, con sus comentarios, queda como estaba. Antes de darlo por bueno se vuelve a leer
//! y se compara con lo que tenía que decir; si no coincide (YAML en una línea, anclas…) se
//! reescribe el documento entero, sin comentarios pero correcto.
use super::{
    Base,
    query::{dump, yaml_of},
};
use saphyr::{LoadableYamlNode, MarkedYaml, Scalar, Yaml, YamlData};
use serde_json::{Value as J, json};

/// Un paso hasta el mapa que se cambia.
#[derive(Clone, Copy)]
enum Step<'a> {
    Key(&'a str),
    Index(usize),
}

fn name(text: &str) -> Yaml<'static> {
    Yaml::Value(Scalar::String(text.to_owned().into()))
}

/// Un documento como JSON, para juntar lo que ya tiene con lo nuevo.
fn json_of(node: &Yaml) -> J {
    match node {
        Yaml::Mapping(map) => J::Object(
            map.iter()
                .filter_map(|(k, v)| Some((super::text(k)?, json_of(v))))
                .collect(),
        ),
        Yaml::Sequence(items) => J::Array(items.iter().map(json_of).collect()),
        node => {
            if let Some(b) = node.as_bool() {
                json!(b)
            } else if let Some(n) = node.as_integer() {
                json!(n)
            } else if let Some(n) = node.as_floating_point() {
                json!(n)
            } else {
                node.as_str().map_or(J::Null, |s| json!(s))
            }
        }
    }
}

fn load(text: &str) -> Result<Yaml<'_>, String> {
    let docs = Yaml::load_from_str(text).map_err(|e| format!("No se puede leer el YAML: {e}"))?;
    if docs.len() > 1 {
        return Err("El archivo tiene varios documentos YAML: cámbialo a mano.".into());
    }
    Ok(docs
        .into_iter()
        .next()
        .filter(|d| !d.is_null())
        .unwrap_or_else(|| Yaml::Mapping(saphyr::Mapping::new())))
}

/// El sitio de `path` en el árbol.
fn at<'t, 'i>(doc: &'t mut Yaml<'i>, path: &[Step]) -> Option<&'t mut Yaml<'i>> {
    let mut node = doc;
    for step in path {
        node = match (node, step) {
            (Yaml::Mapping(map), Step::Key(key)) => map.get_mut(&name(key))?,
            (Yaml::Sequence(items), Step::Index(i)) => items.get_mut(*i)?,
            _ => return None,
        };
    }
    Some(node)
}

/// Pone (o quita, con `None`) la clave `key` del mapa que hay en `path`.
fn set(text: &str, path: &[Step], key: &str, value: Option<&J>) -> Result<String, String> {
    let mut want = load(text)?;
    let Some(Yaml::Mapping(map)) = at(&mut want, path) else {
        return Err("La Base no tiene la forma que se esperaba: cámbiala en el YAML.".into());
    };
    match value {
        Some(value) => match map.get_mut(&name(key)) {
            Some(old) => *old = yaml_of(value),
            None => {
                map.insert(name(key), yaml_of(value));
            }
        },
        None => {
            map.remove(&name(key));
        }
    }
    if let Some(new) = in_place(text, path, key, value)
        && load(&new).is_ok_and(|got| got == want)
    {
        return Ok(new);
    }
    let whole = dump(&want)?;
    Base::parse(&whole)?;
    Ok(whole)
}

/// El mismo cambio tocando solo las líneas de esa clave. `None` si el mapa no está escrito
/// con una clave por línea.
fn in_place(text: &str, path: &[Step], key: &str, value: Option<&J>) -> Option<String> {
    let docs = MarkedYaml::load_from_str(text).ok()?;
    let mut node = docs.first()?;
    for step in path {
        node = match (&node.data, step) {
            (YamlData::Mapping(map), Step::Key(key)) => {
                map.iter().find(|(k, _)| k.data.as_str() == Some(key))?.1
            }
            (YamlData::Sequence(items), Step::Index(i)) => items.get(*i)?,
            _ => return None,
        };
    }
    let YamlData::Mapping(map) = &node.data else {
        return None;
    };
    // Dónde empieza cada clave: línea (desde 0) y sangría.
    let starts: Vec<(usize, usize, bool)> = map
        .keys()
        .map(|k| {
            let start = k.span.start;
            (start.line() - 1, start.col(), k.data.as_str() == Some(key))
        })
        .collect();
    let (_, col, _) = *starts.first()?;
    let lines: Vec<&str> = text.split('\n').collect();
    // Solo si cada clave va en su línea y delante no hay más que sangría y guiones.
    for (i, (line, c, _)) in starts.iter().enumerate() {
        let before: String = lines.get(*line)?.chars().take(*c).collect();
        if *c != col
            || !before.chars().all(|c| c == ' ' || c == '-' && i == 0)
            || i > 0 && starts[i - 1].0 >= *line
        {
            return None;
        }
    }
    let end_of = |i: usize| {
        let mut end = match starts.get(i + 1) {
            Some((next, ..)) => *next,
            None => {
                let first = starts[i].0 + 1;
                (first..lines.len())
                    .find(|n| {
                        let line = lines[*n].trim_end();
                        let inner = line.trim_start();
                        let indent = line.len() - inner.len();
                        !inner.is_empty()
                            && !inner.starts_with('#')
                            && (indent < col || indent == col && !inner.starts_with("- "))
                    })
                    .unwrap_or(lines.len())
            }
        };
        // Los comentarios y huecos que van detrás no son de esta clave.
        while end > starts[i].0 + 1 {
            let line = lines[end - 1].trim();
            if !line.is_empty() && !line.starts_with('#') {
                break;
            }
            end -= 1;
        }
        end
    };
    let written = match value {
        None => Vec::new(),
        Some(value) => {
            let mut map = saphyr::Mapping::new();
            map.insert(name(key), yaml_of(value));
            let out = dump(&Yaml::Mapping(map)).ok()?;
            out.trim_end()
                .lines()
                .map(|l| {
                    if l.is_empty() {
                        String::new()
                    } else {
                        format!("{}{l}", " ".repeat(col))
                    }
                })
                .collect::<Vec<_>>()
        }
    };
    let (from, to, written) = match starts.iter().position(|(.., mine)| *mine) {
        Some(i) => {
            let from = starts[i].0;
            let mut written = written;
            // La primera clave de una vista lleva delante el guion de la lista.
            let before: String = lines[from].chars().take(col).collect();
            if before.contains('-') {
                let first = written.first_mut()?;
                *first = before + first.trim_start();
            }
            (from, end_of(i), written)
        }
        None => {
            let end = end_of(starts.len() - 1);
            (end, end, written)
        }
    };
    let mut out: Vec<&str> = lines[..from].to_vec();
    out.extend(written.iter().map(String::as_str));
    out.extend(&lines[to..]);
    let mut out = out.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

/// El puesto de la vista `view` (la primera si no se dice).
fn index(text: &str, view: Option<&str>) -> Result<usize, String> {
    let base = Base::parse(text)?;
    match view {
        None if base.views.is_empty() => Err("La Base no tiene vistas.".into()),
        None => Ok(0),
        Some(name) => base
            .views
            .iter()
            .position(|v| v.name == name)
            .ok_or_else(|| format!("La Base no tiene ninguna vista «{name}».")),
    }
}

/// Cambia o quita una clave de una vista: `order`, `sort`, `span`, `cardOrder`…
pub fn set_view(
    text: &str,
    view: Option<&str>,
    key: &str,
    value: Option<&J>,
) -> Result<String, String> {
    let i = index(text, view)?;
    set(text, &[Step::Key("views"), Step::Index(i)], key, value)
}

/// Lo que dice ahora esa clave de la vista.
fn view_value(text: &str, i: usize, key: &str) -> Result<J, String> {
    let mut doc = load(text)?;
    Ok(at(
        &mut doc,
        &[Step::Key("views"), Step::Index(i), Step::Key(key)],
    )
    .map_or(J::Null, |node| json_of(node)))
}

/// Añade una vista del tipo `kind`, con un nombre que no se repita, y dice cuál es.
pub fn add_view(text: &str, kind: &str, title: &str) -> Result<(String, String), String> {
    let base = Base::parse(text)?;
    let mut name = title.to_owned();
    let mut n = 2;
    while base.views.iter().any(|v| v.name == name) {
        name = format!("{title} {n}");
        n += 1;
    }
    let mut doc = load(text)?;
    let mut views = match at(&mut doc, &[Step::Key("views")]).map(|v| json_of(v)) {
        Some(J::Array(views)) => views,
        _ => Vec::new(),
    };
    views.push(json!({ "type": kind, "name": name, "order": ["file.name"] }));
    let new = set(text, &[], "views", Some(&J::Array(views)))?;
    Ok((new, name))
}

/// Cambia la lista de vistas entera.
fn change_views(
    text: &str,
    change: impl FnOnce(&mut Vec<J>) -> Result<(), String>,
) -> Result<String, String> {
    let mut doc = load(text)?;
    let mut views = match at(&mut doc, &[Step::Key("views")]).map(|v| json_of(v)) {
        Some(J::Array(views)) => views,
        _ => return Err("La Base no tiene vistas.".into()),
    };
    change(&mut views)?;
    set(text, &[], "views", Some(&J::Array(views)))
}

/// Quita una vista. La última se queda: una Base sin vistas no enseña nada.
pub fn remove_view(text: &str, view: &str) -> Result<String, String> {
    let i = index(text, Some(view))?;
    change_views(text, |views| {
        if views.len() < 2 {
            return Err("Es la única vista de la Base: añade otra antes de eliminarla.".into());
        }
        views.remove(i);
        Ok(())
    })
}

/// Cambia el nombre de una vista por otro que no tenga ninguna.
pub fn rename_view(text: &str, view: &str, title: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Escribe un nombre para la vista.".into());
    }
    if title == view {
        return Ok(text.to_owned());
    }
    if index(text, Some(title)).is_ok() {
        return Err(format!("Ya hay una vista «{title}»."));
    }
    set_view(text, Some(view), "name", Some(&json!(title)))
}

/// Copia una vista justo detrás de ella, y dice cómo se llama la copia.
pub fn copy_view(text: &str, view: &str) -> Result<(String, String), String> {
    let i = index(text, Some(view))?;
    let title = (1..)
        .map(|n| match n {
            1 => format!("{view} (copia)"),
            n => format!("{view} (copia {n})"),
        })
        .find(|title| index(text, Some(title)).is_err())
        .unwrap_or_default();
    let new = change_views(text, |views| {
        let mut copy = views[i].clone();
        copy["name"] = json!(title);
        views.insert(i + 1, copy);
        Ok(())
    })?;
    Ok((new, title))
}

/// Mueve una vista `by` puestos.
pub fn move_view(text: &str, view: &str, by: isize) -> Result<String, String> {
    let i = index(text, Some(view))?;
    change_views(text, |views| {
        let to = i.saturating_add_signed(by).min(views.len() - 1);
        let moved = views.remove(i);
        views.insert(to, moved);
        Ok(())
    })
}

/// Las condiciones propias de una vista, para enseñarlas como botones: el texto de cada
/// una, en el orden de `remove_filter`.
pub fn filters(text: &str, view: Option<&str>) -> Vec<String> {
    let Ok(value) = index(text, view).and_then(|i| view_value(text, i, "filters")) else {
        return Vec::new();
    };
    parts(value).iter().map(described).collect()
}

/// Las condiciones que se tienen que cumplir todas.
fn parts(value: J) -> Vec<J> {
    match value {
        J::Null => Vec::new(),
        J::Object(mut map) if map.len() == 1 && map.get("and").is_some_and(J::is_array) => {
            match map.remove("and") {
                Some(J::Array(items)) => items,
                _ => Vec::new(),
            }
        }
        other => vec![other],
    }
}

fn described(filter: &J) -> String {
    match filter {
        J::String(s) => s.clone(),
        J::Object(map) => {
            let Some((group, J::Array(items))) = map.iter().next() else {
                return filter.to_string();
            };
            let inner: Vec<String> = items.iter().map(described).collect();
            match group.as_str() {
                "or" => inner.join(" o "),
                "not" => format!("ninguna de: {}", inner.join(", ")),
                _ => inner.join(" y "),
            }
        }
        other => other.to_string(),
    }
}

fn put_filters(text: &str, i: usize, mut list: Vec<J>) -> Result<String, String> {
    let value = match list.len() {
        0 => None,
        1 => list.pop(),
        _ => Some(json!({ "and": list })),
    };
    let path = [Step::Key("views"), Step::Index(i)];
    set(text, &path, "filters", value.as_ref())
}

/// Añade una condición a la vista, además de las que ya tiene.
pub fn add_filter(text: &str, view: Option<&str>, filter: &str) -> Result<String, String> {
    super::expr::Expr::parse(filter)?;
    let i = index(text, view)?;
    let mut list = parts(view_value(text, i, "filters")?);
    list.push(json!(filter.trim()));
    put_filters(text, i, list)
}

/// Quita la condición `which` de la vista.
pub fn remove_filter(text: &str, view: Option<&str>, which: usize) -> Result<String, String> {
    let i = index(text, view)?;
    let mut list = parts(view_value(text, i, "filters")?);
    if which >= list.len() {
        return Err("Esa condición ya no está.".into());
    }
    list.remove(which);
    put_filters(text, i, list)
}

/// Escribe la fórmula `name`, sin tocar las demás.
pub fn set_formula(text: &str, title: &str, source: &str) -> Result<String, String> {
    super::expr::Expr::parse(source)?;
    let value = json!(source.trim());
    let mut doc = load(text)?;
    match at(&mut doc, &[Step::Key("formulas")]) {
        Some(Yaml::Mapping(map)) if !map.is_empty() => {
            set(text, &[Step::Key("formulas")], title, Some(&value))
        }
        _ => set(text, &[], "formulas", Some(&json!({ title: value }))),
    }
}

/// Pone o quita el resumen de una columna de la vista.
pub fn set_summary(
    text: &str,
    view: Option<&str>,
    column: &str,
    summary: Option<&str>,
) -> Result<String, String> {
    let i = index(text, view)?;
    let mut map = match view_value(text, i, "summaries")? {
        J::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    map.retain(|k, _| super::key(k) != column);
    if let Some(summary) = summary {
        map.insert(column.to_owned(), json!(summary));
    }
    let value = (!map.is_empty()).then_some(J::Object(map));
    let path = [Step::Key("views"), Step::Index(i)];
    set(text, &path, "summaries", value.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# Mi base\nfilters: file.inFolder(\"L\")\n\nviews:\n  # La primera\n  - type: table\n    name: Una\n    order: [file.name, autor] # columnas\n    # antes de ordenar\n    sort:\n      - property: autor\n        direction: ASC\n\n  # La segunda\n  - type: cards\n    name: Dos\n# fin\n";

    #[test]
    fn only_the_changed_key_moves() {
        let out = set_view(
            TEXT,
            Some("Una"),
            "order",
            Some(&json!(["file.name", "estado"])),
        )
        .unwrap();
        for kept in [
            "# Mi base",
            "# La primera",
            "# antes de ordenar",
            "# La segunda",
            "# fin",
        ] {
            assert!(out.contains(kept), "{kept}: {out}");
        }
        let base = Base::parse(&out).unwrap();
        assert_eq!(base.views[0].order, ["file.name", "estado"]);
        assert_eq!(base.views[0].sort.len(), 1);
        assert_eq!(base.views[1].name, "Dos");
        // Una clave nueva, en la primera vista y en la última.
        for view in ["Una", "Dos"] {
            let out = set_view(TEXT, Some(view), "limit", Some(&json!(5))).unwrap();
            let base = Base::parse(&out).unwrap();
            assert_eq!(base.view(Some(view)).unwrap().limit, Some(5));
            assert!(
                out.contains("# La segunda") && out.contains("# fin"),
                "{out}"
            );
        }
        // Cambiar la primera clave conserva el guion.
        let out = set_view(TEXT, Some("Dos"), "type", Some(&json!("kanban"))).unwrap();
        assert!(out.contains("  - type: kanban\n    name: Dos"), "{out}");
        // Quitar una clave no se lleva los comentarios.
        let out = set_view(TEXT, Some("Una"), "sort", None).unwrap();
        assert!(Base::parse(&out).unwrap().views[0].sort.is_empty());
        assert!(out.contains("# antes de ordenar") && out.contains("# La segunda"));
    }

    #[test]
    fn filters_add_and_remove() {
        let one = add_filter(TEXT, None, "estado == \"leer\"").unwrap();
        assert_eq!(filters(&one, None), ["estado == \"leer\""]);
        let two = add_filter(&one, None, "paginas > 3").unwrap();
        assert_eq!(filters(&two, None), ["estado == \"leer\"", "paginas > 3"]);
        assert!(Base::parse(&two).unwrap().warnings.is_empty());
        let back = remove_filter(&two, None, 0).unwrap();
        assert_eq!(filters(&back, None), ["paginas > 3"]);
        let none = remove_filter(&back, None, 0).unwrap();
        assert!(filters(&none, None).is_empty());
        assert!(Base::parse(&none).unwrap().views[0].filters.is_none());
        assert!(add_filter(TEXT, None, "paginas >").is_err());
        // Un grupo «o» que ya había se respeta entero.
        let text = "views:\n  - type: table\n    filters:\n      or:\n        - a == 1\n        - b == 2\n";
        let out = add_filter(text, None, "c == 3").unwrap();
        assert_eq!(filters(&out, None), ["a == 1 o b == 2", "c == 3"]);
    }

    #[test]
    fn formulas_summaries_and_views() {
        let out = set_formula(TEXT, "total", "precio * 2").unwrap();
        let out = set_formula(&out, "con iva", "formula.total * 1.21").unwrap();
        let base = Base::parse(&out).unwrap();
        assert_eq!(base.formulas.len(), 2);
        assert!(base.warnings.is_empty() && out.contains("# La primera"));
        let out = set_summary(&out, Some("Una"), "formula.total", Some("Sum")).unwrap();
        let out = set_summary(&out, Some("Una"), "autor", Some("Unique")).unwrap();
        assert_eq!(
            Base::parse(&out).unwrap().views[0].summaries,
            [
                ("formula.total".to_owned(), "Sum".to_owned()),
                ("autor".to_owned(), "Unique".to_owned())
            ]
        );
        let out = set_summary(&out, Some("Una"), "autor", None).unwrap();
        let out = set_summary(&out, Some("Una"), "formula.total", None).unwrap();
        assert!(!out.contains("summaries"));
        let (out, name) = add_view(&out, "calendar", "Una").unwrap();
        assert_eq!(name, "Una 2");
        assert_eq!(Base::parse(&out).unwrap().views.len(), 3);
        // De la nada.
        let (out, _) = add_view("", "table", "Tabla").unwrap();
        assert_eq!(Base::parse(&out).unwrap().views[0].name, "Tabla");
    }

    #[test]
    fn views_are_copied_renamed_moved_and_removed() {
        let names = |text: &str| -> Vec<String> {
            let base = Base::parse(text).unwrap();
            base.views.into_iter().map(|v| v.name).collect()
        };
        let (out, name) = copy_view(TEXT, "Una").unwrap();
        assert_eq!(name, "Una (copia)");
        assert_eq!(names(&out), ["Una", "Una (copia)", "Dos"]);
        assert_eq!(Base::parse(&out).unwrap().views[1].sort.len(), 1);
        let (out, name) = copy_view(&out, "Una").unwrap();
        assert_eq!(name, "Una (copia 2)");
        let out = remove_view(&out, "Una (copia)").unwrap();
        let out = rename_view(&out, "Una (copia 2)", " Tres ").unwrap();
        assert_eq!(names(&out), ["Una", "Tres", "Dos"]);
        let out = move_view(&out, "Dos", -2).unwrap();
        assert_eq!(names(&out), ["Dos", "Una", "Tres"]);
        assert!(out.contains("# Mi base") && out.contains("file.inFolder"));
        assert!(rename_view(&out, "Dos", "Una").is_err());
        assert!(rename_view(&out, "Dos", " ").is_err());
        let one = remove_view(&remove_view(&out, "Dos").unwrap(), "Una").unwrap();
        assert_eq!(names(&one), ["Tres"]);
        assert!(remove_view(&one, "Tres").is_err());
    }

    /// Con el YAML escrito en una línea, o con guiones sin sangría, dice lo mismo.
    #[test]
    fn any_yaml_shape_ends_up_right() {
        for text in [
            "views: [{type: table, name: Una}, {type: cards, name: Dos}]\n",
            "views:\n- type: table\n  name: Una\n- type: cards\n  name: Dos",
            "views:\n  -\n    type: table\n    name: Una\n  - type: cards\n    name: Dos\nformulas: {}\n",
            "{\"views\": [{\"type\": \"table\", \"name\": \"Una\"}, {\"type\": \"cards\", \"name\": \"Dos\"}]}",
            "views:\r\n  - type: table\r\n    name: Una\r\n  - type: cards\r\n    name: Dos\r\n",
        ] {
            let mut now = text.to_owned();
            for view in ["Una", "Dos"] {
                now = set_view(&now, Some(view), "order", Some(&json!(["ñ: x", "- b"]))).unwrap();
                now = add_filter(&now, Some(view), "nota != \"a: 'b' #c\"").unwrap();
                now = set_formula(&now, &format!("f {view}"), "1 + 1").unwrap();
            }
            let base = Base::parse(&now).unwrap_or_else(|e| panic!("{text}: {e}\n{now}"));
            assert_eq!(base.formulas.len(), 2, "{now}");
            for view in &base.views {
                assert_eq!(view.order, ["ñ: x", "- b"], "{now}");
                assert!(matches!(view.filters, Some(super::super::Filter::Expr(_))));
            }
        }
    }
}
