//! Ejecutar una vista de una Base: recorrer las notas, filtrar, sacar las columnas,
//! ordenar y cortar. De cada nota solo se guarda la ruta y el texto de sus celdas.
use super::{
    Base, Filter,
    expr::{Computed, Expr, Follow, Linked, Note, Val, compare, shown, targets},
};
use crate::{
    links::{self, Id, Names},
    properties::{self, Kind, Value},
};
use jiff::civil::DateTime;
use saphyr::{Scalar, Yaml};
use std::{
    cell::RefCell,
    cmp::Ordering,
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    /// `file.name`, `estado`…
    pub key: String,
    pub title: String,
    pub editable: bool,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub path: PathBuf,
    pub cells: Vec<String>,
    /// La nota a la que lleva cada celda de una relación; vacío si no hay relaciones.
    pub targets: Vec<Option<PathBuf>>,
    /// Kanban: el valor de su columna («» sin valor). Calendario: su día, AAAA-MM-DD.
    pub group: Option<String>,
    /// Tarjetas: el icono y la portada de la nota.
    pub icon: Option<String>,
    pub cover: Option<String>,
}

/// Las columnas de un kanban.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub key: String,
    pub title: String,
    pub kind: Kind,
    /// Si mover una tarjeta cambia la propiedad: no en campos de archivo ni relaciones.
    pub movable: bool,
    /// Las columnas en orden: las de `groups`, las demás por orden alfabético y «» (sin
    /// valor) al final, si alguna nota no lo tiene.
    pub values: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Table {
    pub view: String,
    /// `table`, `cards`, `kanban` o `calendar`.
    pub kind: String,
    /// Kanban: la propiedad de las columnas y sus valores.
    pub group: Option<Group>,
    pub views: Vec<String>,
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    /// Cuántas notas cumplen, antes de `limit`.
    pub total: usize,
    pub warnings: Vec<String>,
    /// La carpeta que se recorrió: una nota de fuera no cambia la tabla.
    pub scope: PathBuf,
    /// Si sigue relaciones: entonces cualquier nota de la bóveda puede cambiarla.
    pub follows: bool,
    /// El resumen de cada columna, si alguna lo tiene; si no, vacío.
    pub sums: Vec<Option<Sum>>,
    /// Calendario: una semana en vez de un mes.
    pub week: bool,
    /// La propiedad de fecha del calendario, para crear una nota en un día.
    pub date: Option<String>,
    /// Lo que lleva una nota nueva para cumplir los filtros.
    pub demands: Vec<(String, Value)>,
}

/// El resumen de una columna.
#[derive(Debug, Clone, PartialEq)]
pub struct Sum {
    /// Su nombre en el YAML: `Sum`, `Average`…
    pub key: String,
    pub value: String,
}

/// Los resúmenes que hay de serie, con el nombre de Obsidian y el que se enseña.
pub const SUMMARIES: [(&str, &str); 14] = [
    ("Sum", "Suma"),
    ("Average", "Media"),
    ("Median", "Mediana"),
    ("Min", "Mínimo"),
    ("Max", "Máximo"),
    ("Range", "Rango"),
    ("Stddev", "Desviación"),
    ("Earliest", "La primera"),
    ("Latest", "La última"),
    ("Checked", "Marcadas"),
    ("Unchecked", "Sin marcar"),
    ("Filled", "Con valor"),
    ("Empty", "Vacías"),
    ("Unique", "Distintas"),
];

/// El resumen `name` de los valores de una columna; `None` si no existe.
fn summarize(name: &str, values: &[Val], own: &super::expr::Formulas) -> Option<String> {
    use super::expr::number;
    let empty = |v: &&Val| match v {
        Val::Null => true,
        Val::Text(t) => t.trim().is_empty(),
        Val::List(l) => l.is_empty(),
        _ => false,
    };
    let ask = |source: &str| {
        let list = Val::List(values.to_vec());
        let note = Note {
            values: Some(&list),
            ..Note::default()
        };
        Expr::parse(source).and_then(|e| e.eval(&note)).ok()
    };
    let count = |n: usize| Some(n.to_string());
    let spread = || {
        let n: Vec<f64> = values
            .iter()
            .filter_map(|v| match v {
                Val::Num(n) => Some(*n),
                _ => None,
            })
            .collect();
        let mean = n.iter().sum::<f64>() / n.len() as f64;
        (n.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n.len() as f64).sqrt()
    };
    if let Some(expr) = own.get(name) {
        let list = Val::List(values.to_vec());
        let note = Note {
            values: Some(&list),
            ..Note::default()
        };
        return Some(match expr.as_ref().map(|e| e.eval(&note)) {
            Ok(Ok(value)) => shown(&value),
            _ => "?".to_owned(),
        });
    }
    let found = match name {
        "Sum" => ask("values.sum()"),
        "Average" => ask("values.mean().round(2)"),
        "Median" => ask("values.median()"),
        "Min" | "Earliest" => ask("values.min()"),
        "Max" | "Latest" => ask("values.max()"),
        "Range" => ask("(values.max() - values.min()).round(2)"),
        "Stddev" => {
            let s = spread();
            return Some(if s.is_finite() {
                number((s * 100.).round() / 100.)
            } else {
                String::new()
            });
        }
        "Checked" => return count(values.iter().filter(|v| **v == Val::Bool(true)).count()),
        "Unchecked" => return count(values.iter().filter(|v| **v != Val::Bool(true)).count()),
        "Filled" => return count(values.iter().filter(|v| !empty(v)).count()),
        "Empty" => return count(values.iter().filter(empty).count()),
        "Unique" => {
            let mut seen = std::collections::HashSet::new();
            for v in values.iter().filter(|v| !empty(v)) {
                match v {
                    Val::List(items) => seen.extend(items.iter().map(|i| shown(i).to_lowercase())),
                    v => {
                        seen.insert(shown(v).to_lowercase());
                    }
                }
            }
            return count(seen.len());
        }
        _ => return None,
    };
    Some(found.map(|v| shown(&v)).unwrap_or_default())
}

/// Lo más que se lee de una nota cuando hacen falta sus etiquetas o enlaces.
const BODY: u64 = 256 * 1024;
/// Columnas de propiedades que se ponen solas cuando la vista no dice `order`.
const DEFAULT_COLUMNS: usize = 8;

/// Resuelve los enlaces de las relaciones durante una consulta. Lee solo el principio de
/// cada nota enlazada, una vez, y lo suelta al acabar la consulta.
struct Follower<'a> {
    root: &'a Path,
    names: Names,
    read: RefCell<HashMap<Id, Rc<Linked>>>,
}

impl<'a> Follower<'a> {
    fn new(root: &'a Path) -> Self {
        Self {
            root,
            names: Names::of_paths(root, &properties::notes(root)),
            read: RefCell::default(),
        }
    }

    fn id(&self, target: &str, from: &str) -> Option<Id> {
        let from = from.strip_suffix(".md").unwrap_or(from);
        self.names.resolve(target, from)
    }

    fn follow(&self, target: &str, from: &str) -> Option<Rc<Linked>> {
        let id = self.id(target, from)?;
        let mut read = self.read.borrow_mut();
        let linked = read.entry(id.clone()).or_insert_with(|| {
            let path = links::path(self.root, &id);
            let props = properties::parse(&properties::head(&path));
            Rc::new(Linked { path, props })
        });
        Some(linked.clone())
    }
}

/// Una nota que cumple, mientras se ordena.
struct Hit {
    path: PathBuf,
    cells: Vec<String>,
    targets: Vec<Option<PathBuf>>,
    keys: Vec<Val>,
    /// Los valores de las columnas con resumen.
    sums: Vec<Val>,
    /// El tipo de la propiedad de cada celda, si la nota la tiene.
    kinds: Vec<Option<Kind>>,
    /// Todas sus propiedades, solo si la vista no dice qué columnas quiere.
    props: Vec<(String, Value)>,
    group: Option<String>,
    group_kind: Option<Kind>,
    icon: Option<String>,
    cover: Option<String>,
}

/// El día de un valor de celda, AAAA-MM-DD, si empieza por una fecha.
pub fn day_of(cell: &str) -> Option<String> {
    let day = cell.trim().get(..10)?;
    day.parse::<jiff::civil::Date>().ok()?;
    Some(day.to_owned())
}

fn read(path: &Path, whole: bool) -> String {
    if !whole {
        return properties::head(path);
    }
    let mut bytes = Vec::new();
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.take(BODY).read_to_end(&mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn local(time: std::io::Result<std::time::SystemTime>) -> Option<DateTime> {
    let stamp = jiff::Timestamp::try_from(time.ok()?).ok()?;
    Some(stamp.to_zoned(jiff::tz::TimeZone::system()).datetime())
}

/// Lo que se ve en la celda de `key`.
fn cell(key: &str, expr: Option<&Expr>, note: &Note) -> String {
    if key == "file.name" {
        // Como Obsidian, el nombre se lee sin la extensión.
        let name = note.path.rsplit('/').next().unwrap_or(note.path);
        return name.strip_suffix(".md").unwrap_or(name).to_owned();
    }
    if let Some(prop) = note.props.iter().find(|p| p.key == key) {
        return prop.value.plain();
    }
    // Una fecha del archivo siempre lleva su hora; las demás, solo si la tienen.
    match expr.and_then(|e| e.eval(note).ok()) {
        Some(Val::Date(d)) if key.starts_with("file.") => d.strftime("%Y-%m-%d %H:%M").to_string(),
        Some(value) => shown(&value),
        None => String::new(),
    }
}

/// La expresión de una columna o de una clave de orden.
fn column_expr(key: &str) -> Option<Expr> {
    // `proyecto.estado` o `proyecto.asFile().properties.estado`: una relación.
    if !key.starts_with("file.")
        && !key.starts_with("formula")
        && key.contains('.')
        && let Ok(e) = Expr::parse(key)
        && e.relation().is_some()
    {
        return Some(e);
    }
    let source = if key.starts_with("formula[") {
        key.to_owned()
    } else if let Some(name) = key.strip_prefix("formula.") {
        let name = name.replace('\\', "\\\\").replace('"', "\\\"");
        format!("formula[\"{name}\"]")
    } else if key.starts_with("file.") {
        key.to_owned()
    } else {
        format!(
            "note[\"{}\"]",
            key.replace('\\', "\\\\").replace('"', "\\\"")
        )
    };
    Expr::parse(&source).ok()
}

/// El primer error de un filtro, o si cumple la nota.
fn check(filter: &Filter, note: &Note) -> Result<bool, String> {
    match filter {
        Filter::And(list) => {
            for f in list {
                if !check(f, note)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Filter::Or(list) => {
            for f in list {
                if check(f, note)? {
                    return Ok(true);
                }
            }
            Ok(list.is_empty())
        }
        Filter::Not(list) => {
            for f in list {
                if check(f, note)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Filter::Expr(e) => e.truthy(note),
        Filter::Bad { text, error } => Err(format!("El filtro «{text}» no se entiende. {error}")),
    }
}

/// El primer filtro roto, para no recorrer la bóveda en balde.
fn broken(filter: &Filter) -> Option<String> {
    match filter {
        Filter::And(l) | Filter::Or(l) | Filter::Not(l) => l.iter().find_map(broken),
        Filter::Bad { text, error } => Some(format!("El filtro «{text}» no se entiende. {error}")),
        Filter::Expr(_) => None,
    }
}

/// Si alguna expresión del filtro cumple `test`.
fn any_expr(filter: &Filter, test: &dyn Fn(&Expr) -> bool) -> bool {
    match filter {
        Filter::And(l) | Filter::Or(l) | Filter::Not(l) => l.iter().any(|f| any_expr(f, test)),
        Filter::Expr(e) => test(e),
        Filter::Bad { .. } => false,
    }
}

/// Lo que piden las condiciones que se tienen que cumplir todas.
fn demands(filter: &Filter, out: &mut Vec<(String, Value)>) {
    match filter {
        Filter::And(list) => list.iter().for_each(|f| demands(f, out)),
        Filter::Expr(e) => {
            for (key, value) in e.demands() {
                let value = match value {
                    Val::Text(t) if key == "tags" => {
                        Value::List(vec![t.trim_start_matches('#').to_owned()])
                    }
                    Val::Null => continue,
                    Val::Bool(b) => Value::Check(b),
                    v => properties::infer(&shown(&v)),
                };
                match out.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, Value::List(all))) => {
                        if let Value::List(more) = value {
                            all.extend(more);
                        }
                    }
                    Some(_) => {}
                    None => out.push((key, value)),
                }
            }
        }
        _ => {}
    }
}

/// La carpeta a la que se puede limitar el recorrido: un `file.inFolder("X")` del nivel
/// `and` de arriba.
pub(super) fn walk_root(filter: Option<&Filter>) -> Option<String> {
    match filter? {
        Filter::Expr(e) => e.folder(),
        Filter::And(list) => list.iter().find_map(|f| walk_root(Some(f))),
        _ => None,
    }
}

/// Puesto de un valor al ordenar: el tipo de la mayoría primero, luego los demás, y los
/// vacíos al final, en los dos sentidos.
fn rank(v: &Val, main: u8) -> u8 {
    match v {
        Val::Null => 2,
        v if kind_of(v) == main => 0,
        _ => 1,
    }
}

fn kind_of(v: &Val) -> u8 {
    match v {
        Val::Null => 0,
        Val::Bool(_) => 1,
        Val::Num(_) => 2,
        Val::Date(_) => 3,
        Val::Text(_) => 4,
        Val::List(_) => 5,
    }
}

fn order(a: &Val, b: &Val, main: u8, descending: bool) -> Ordering {
    let (ra, rb) = (rank(a, main), rank(b, main));
    if ra != rb {
        return ra.cmp(&rb);
    }
    let by = compare(a, b).unwrap_or_else(|| {
        let text = |v: &Val| format!("{v:?}").to_lowercase();
        text(a).cmp(&text(b))
    });
    if descending && ra == 0 {
        by.reverse()
    } else {
        by
    }
}

pub fn query(root: &Path, base: &Base, view: Option<&str>) -> Result<Table, String> {
    let chosen = base.view(view).ok_or_else(|| match view {
        Some(name) => format!("La Base no tiene ninguna vista «{name}»."),
        None => "La Base no tiene vistas.".to_owned(),
    })?;
    let parts: Vec<Filter> = base
        .filters
        .iter()
        .chain(chosen.filters.iter())
        .cloned()
        .collect();
    let filter = Filter::And(parts);
    if let Some(error) = broken(&filter) {
        return Err(error);
    }
    let start = match walk_root(Some(&filter)) {
        None => root.to_owned(),
        Some(folder) => {
            // Solo nombres de carpeta: ni «..», ni rutas absolutas, ni unidades.
            let inside = Path::new(&folder).components().all(|c| {
                matches!(
                    c,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )
            });
            if !inside {
                return Err(format!("La carpeta «{folder}» está fuera de la rama."));
            }
            root.join(folder)
        }
    };
    let chosen_order: Vec<String> = chosen.order.iter().map(|k| super::key(k)).collect();
    let column_exprs: Vec<Option<Expr>> = chosen_order.iter().map(|k| column_expr(k)).collect();
    let sort_exprs: Vec<(Option<Expr>, bool)> = chosen
        .sort
        .iter()
        .map(|(k, d)| (column_expr(k), *d))
        .collect();
    let relations: Vec<Option<&str>> = column_exprs
        .iter()
        .map(|e| e.as_ref().and_then(Expr::relation))
        .collect();
    // Lo que se va a evaluar decide qué hay que leer: con una fórmula, lo de todas.
    let any = |test: &dyn Fn(&Expr) -> bool| {
        any_expr(&filter, test)
            || column_exprs.iter().flatten().any(test)
            || sort_exprs.iter().any(|(e, _)| e.as_ref().is_some_and(test))
    };
    let formulas = any(&Expr::uses_formulas);
    let any = |test: &dyn Fn(&Expr) -> bool| {
        any(test) || formulas && base.formulas.values().flatten().any(test)
    };
    let whole = any(&Expr::needs_body);
    let any_relation = any(&Expr::follows);
    let follower = any_relation.then(|| Follower::new(root));
    let follow_fn = |target: &str, from: &str| follower.as_ref()?.follow(target, from);
    let follow: Option<Follow> = any_relation.then_some(&follow_fn);
    // Kanban y calendario agrupan por una propiedad; las tarjetas leen icono y portada.
    let group_key = match chosen.kind.as_str() {
        "kanban" => chosen.group.clone(),
        "calendar" => chosen.date.clone(),
        _ => None,
    };
    let group_expr = group_key.as_deref().and_then(column_expr);
    let cards = chosen.kind == "cards";
    let summed: Vec<(usize, &str)> = chosen
        .summaries
        .iter()
        .filter_map(|(k, name)| {
            let column = chosen_order.iter().position(|c| c == k)?;
            Some((column, name.as_str()))
        })
        .collect();
    let image = chosen.image.clone().unwrap_or_else(|| "cover".to_owned());
    let mut hits = Vec::new();
    let paths = if start.is_dir() {
        properties::notes(&start)
    } else {
        Vec::new()
    };
    for path in paths {
        let Ok(inner) = path.strip_prefix(root) else {
            continue;
        };
        let rel = inner.to_string_lossy().replace('\\', "/");
        let text = read(&path, whole);
        let props = properties::parse(&text);
        let (tags, links) = if whole {
            let links = crate::links::find(&text)
                .into_iter()
                .map(|l| text[l.target].to_owned())
                .collect();
            (crate::tags::all(&text), links)
        } else {
            (Vec::new(), Vec::new())
        };
        let meta = std::fs::metadata(&path).ok();
        let computed = Computed::new(&base.formulas);
        let note = Note {
            path: &rel,
            props: &props,
            tags: whole.then_some(tags.as_slice()),
            links: whole.then_some(links.as_slice()),
            text: whole.then_some(text.as_str()),
            size: meta.as_ref().map_or(0, |m| m.len()),
            mtime: meta.as_ref().and_then(|m| local(m.modified())),
            ctime: meta.as_ref().and_then(|m| local(m.created())),
            follow,
            formulas: Some(&computed),
            values: None,
        };
        if !check(&filter, &note)? {
            continue;
        }
        let cells = chosen_order
            .iter()
            .zip(&column_exprs)
            .map(|(k, e)| cell(k, e.as_ref(), &note))
            .collect();
        let targets = match &follower {
            Some(follower) if relations.iter().any(Option::is_some) => relations
                .iter()
                .map(|link| {
                    let prop = props.iter().find(|p| Some(p.key.as_str()) == *link)?;
                    let target = targets(&prop.value).into_iter().next()?;
                    let id = follower.id(&target, &rel)?;
                    Some(links::path(root, &id))
                })
                .collect(),
            _ => Vec::new(),
        };
        let kinds = chosen_order
            .iter()
            .map(|k| props.iter().find(|p| p.key == *k).map(|p| p.value.kind()))
            .collect();
        let keys = sort_exprs
            .iter()
            .map(|(e, _)| {
                e.as_ref()
                    .and_then(|e| e.eval(&note).ok())
                    .unwrap_or(Val::Null)
            })
            .collect();
        let sums = summed
            .iter()
            .map(|(i, _)| {
                column_exprs[*i]
                    .as_ref()
                    .and_then(|e| e.eval(&note).ok())
                    .unwrap_or(Val::Null)
            })
            .collect();
        let all = if chosen_order.is_empty() {
            props
                .iter()
                .map(|p| (p.key.clone(), p.value.clone()))
                .collect()
        } else {
            Vec::new()
        };
        let group = group_key
            .as_deref()
            .map(|k| cell(k, group_expr.as_ref(), &note));
        let group = match (chosen.kind.as_str(), group) {
            ("calendar", Some(text)) => day_of(&text),
            (_, group) => group,
        };
        let group_kind = group_key
            .as_deref()
            .and_then(|k| props.iter().find(|p| p.key == k))
            .map(|p| p.value.kind());
        let prop_text = |key: &str| {
            props
                .iter()
                .find(|p| p.key == key)
                .map(|p| p.value.plain())
                .filter(|v| !v.trim().is_empty())
        };
        let (icon, cover) = if cards {
            (
                prop_text("icon").filter(|i| crate::emoji::valid(i)),
                prop_text(&image),
            )
        } else {
            (None, None)
        };
        hits.push(Hit {
            path,
            cells,
            targets,
            group,
            group_kind,
            icon,
            cover,
            keys,
            sums,
            kinds,
            props: all,
        });
    }
    // El tipo que más sale en cada clave de orden.
    let mains: Vec<u8> = (0..sort_exprs.len())
        .map(|i| {
            let mut count = [0usize; 6];
            for h in &hits {
                count[kind_of(&h.keys[i]) as usize] += 1;
            }
            count[0] = 0;
            (0..6).max_by_key(|k| count[*k]).unwrap_or(0) as u8
        })
        .collect();
    hits.sort_by(|a, b| {
        for (i, (_, descending)) in sort_exprs.iter().enumerate() {
            let o = order(&a.keys[i], &b.keys[i], mains[i], *descending);
            if o != Ordering::Equal {
                return o;
            }
        }
        Ordering::Equal
    });
    // El orden dejado a mano va antes que el de la vista; lo que no está en él, detrás.
    if !chosen.cards.is_empty() && matches!(chosen.kind.as_str(), "kanban" | "cards") {
        let places: HashMap<&str, usize> = chosen
            .cards
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        hits.sort_by_cached_key(|h| {
            let id = links::id(root, &h.path);
            id.and_then(|id| places.get(&*id.to_string()).copied())
                .unwrap_or(usize::MAX)
        });
    }
    let total = hits.len();
    if let Some(limit) = chosen.limit {
        hits.truncate(limit);
    }
    let group = match (chosen.kind.as_str(), &group_key) {
        ("kanban", Some(key)) => {
            let mut values: Vec<String> = chosen.groups.clone();
            let mut others: Vec<String> = hits
                .iter()
                .filter_map(|h| h.group.clone())
                .filter(|g| !g.is_empty() && !values.iter().any(|v| v.eq_ignore_ascii_case(g)))
                .collect();
            others.sort_by_key(|g| g.to_lowercase());
            others.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
            values.extend(others);
            if hits
                .iter()
                .any(|h| h.group.as_deref().is_none_or(str::is_empty))
            {
                values.push(String::new());
            }
            let relation = group_expr.as_ref().is_some_and(|e| e.relation().is_some());
            Some(Group {
                key: key.clone(),
                title: base.names.get(key).cloned().unwrap_or_else(|| key.clone()),
                kind: hits.iter().find_map(|h| h.group_kind).unwrap_or(Kind::Text),
                movable: !key.starts_with("file.") && !key.starts_with("formula.") && !relation,
                values,
            })
        }
        _ => None,
    };
    let mut sums: Vec<Option<Sum>> = Vec::new();
    let mut unknown = Vec::new();
    for (n, (column, name)) in summed.iter().enumerate() {
        let values: Vec<Val> = hits
            .iter_mut()
            .map(|h| std::mem::replace(&mut h.sums[n], Val::Null))
            .collect();
        match summarize(name, &values, &base.summaries) {
            Some(value) => {
                sums.resize(chosen_order.len(), None);
                sums[*column] = Some(Sum {
                    key: (*name).to_owned(),
                    value,
                });
            }
            None => unknown.push(format!("No hay un resumen «{name}».")),
        }
    }
    // Sin `order`: el nombre y las propiedades en el orden en que aparecen.
    let keys: Vec<String> = if chosen_order.is_empty() {
        let mut keys = vec!["file.name".to_owned()];
        for h in &hits {
            for (k, _) in &h.props {
                if keys.len() <= DEFAULT_COLUMNS && !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
        }
        keys
    } else {
        chosen_order
    };
    let columns = keys
        .iter()
        .enumerate()
        .map(|(i, key)| {
            let mut count = std::collections::HashMap::<Kind, usize>::new();
            for h in &hits {
                let value = h
                    .props
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.kind())
                    .or_else(|| h.kinds.get(i).copied().flatten())
                    .or_else(|| {
                        let cell = h.cells.get(i)?;
                        (!cell.is_empty()).then(|| properties::infer(cell).kind())
                    });
                if let Some(kind) = value {
                    *count.entry(kind).or_default() += 1;
                }
            }
            Column {
                key: key.clone(),
                title: base.names.get(key).cloned().unwrap_or_else(|| {
                    if let Some(name) = key.strip_prefix("formula.") {
                        return name.to_owned();
                    }
                    key.strip_prefix("file.").map_or_else(
                        || key.clone(),
                        |f| {
                            if f == "name" {
                                "Nombre".into()
                            } else {
                                f.to_owned()
                            }
                        },
                    )
                }),
                editable: !key.starts_with("file.")
                    && !key.starts_with("formula.")
                    && relations.get(i).copied().flatten().is_none(),
                kind: count
                    .into_iter()
                    .max_by_key(|(_, n)| *n)
                    .map_or(Kind::Text, |(k, _)| k),
            }
        })
        .collect::<Vec<_>>();
    let rows = hits
        .into_iter()
        .map(|h| {
            let cells = if h.cells.is_empty() {
                keys.iter()
                    .map(|k| {
                        if k == "file.name" {
                            let name = h.path.file_stem().map(|s| s.to_string_lossy().into_owned());
                            name.unwrap_or_default()
                        } else {
                            h.props
                                .iter()
                                .find(|(key, _)| key == k)
                                .map(|(_, v)| v.plain())
                                .unwrap_or_default()
                        }
                    })
                    .collect()
            } else {
                h.cells
            };
            Row {
                path: h.path,
                cells,
                targets: h.targets,
                group: h.group,
                icon: h.icon,
                cover: h.cover,
            }
        })
        .collect();
    let mut warnings = base.warnings.clone();
    warnings.extend(chosen.warnings.iter().cloned());
    warnings.extend(unknown);
    let mut date = group_key.clone().filter(|_| chosen.kind == "calendar");
    // Calendario sin `date`: la primera columna de fecha.
    let mut rows: Vec<Row> = rows;
    if chosen.kind == "calendar" && group_key.is_none() {
        match columns.iter().position(|c| c.kind == Kind::Date) {
            Some(i) => {
                date = columns[i].editable.then(|| columns[i].key.clone());
                for row in &mut rows {
                    row.group = row.cells.get(i).and_then(|c| day_of(c));
                }
            }
            None => warnings.push(format!(
                "La vista «{}» es un calendario sin date: di qué propiedad de fecha usar.",
                chosen.name
            )),
        }
    }
    let mut wanted = Vec::new();
    demands(&filter, &mut wanted);
    Ok(Table {
        sums,
        week: chosen.span.as_deref() == Some("week"),
        date: date.filter(|d| !d.starts_with("file.") && !d.starts_with("formula")),
        demands: wanted,
        view: chosen.name.clone(),
        kind: chosen.kind.clone(),
        group,
        views: base.views.iter().map(|v| v.name.clone()).collect(),
        columns,
        rows,
        total,
        warnings,
        scope: start,
        follows: any_relation,
    })
}

/// Ordena por una columna al pulsar su título: números como números, texto sin
/// mayúsculas, vacíos al final.
pub fn sort_rows(rows: &mut [Row], column: usize, descending: bool) {
    let val = |r: &Row| {
        let cell = r.cells.get(column).map_or("", |c| c.trim());
        if cell.is_empty() {
            Val::Null
        } else {
            cell.replace(',', ".")
                .parse::<f64>()
                .map_or_else(|_| Val::Text(cell.to_owned()), Val::Num)
        }
    };
    let mut count = [0usize; 6];
    for r in rows.iter() {
        count[kind_of(&val(r)) as usize] += 1;
    }
    count[0] = 0;
    let main = (0..6).max_by_key(|k| count[*k]).unwrap_or(0) as u8;
    rows.sort_by(|a, b| order(&val(a), &val(b), main, descending));
}

pub(super) fn yaml_of(value: &serde_json::Value) -> Yaml<'static> {
    use serde_json::Value as J;
    match value {
        J::Null => Yaml::Value(Scalar::Null),
        J::Bool(b) => Yaml::Value(Scalar::Boolean(*b)),
        J::Number(n) => match n.as_i64() {
            Some(i) => Yaml::Value(Scalar::Integer(i)),
            None => Yaml::Value(Scalar::FloatingPoint(n.as_f64().unwrap_or(0.).into())),
        },
        J::String(s) => Yaml::Value(Scalar::String(s.clone().into())),
        J::Array(items) => Yaml::Sequence(items.iter().map(yaml_of).collect()),
        J::Object(map) => {
            let mut out = saphyr::Mapping::new();
            for (k, v) in map {
                out.insert(Yaml::Value(Scalar::String(k.clone().into())), yaml_of(v));
            }
            Yaml::Mapping(out)
        }
    }
}

/// Una definición en JSON, escrita como YAML. Se vuelve a leer para no escribir nada que
/// luego no se entienda.
pub fn to_yaml(definition: &serde_json::Value) -> Result<String, String> {
    if !definition.is_object() {
        return Err("La definición es un objeto con filters, properties y views.".into());
    }
    let out = dump(&yaml_of(definition))?;
    Base::parse(&out)?;
    Ok(out)
}

/// Un árbol de YAML como texto, sin la raya de arriba.
pub(super) fn dump(doc: &Yaml) -> Result<String, String> {
    let mut out = String::new();
    saphyr::YamlEmitter::new(&mut out)
        .dump(doc)
        .map_err(|e| format!("No se pudo escribir el YAML: {e}"))?;
    Ok(out.strip_prefix("---\n").unwrap_or(&out).to_owned() + "\n")
}

/// Cuántos archivos de una tabla se vigilan como mucho para notar cambios de fuera.
const WATCH: usize = 2000;

/// Los archivos de los que sale la tabla: sus filas y las notas a las que llevan sus
/// relaciones, sin repetir y como mucho `WATCH`.
pub fn watched(table: &Table) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = table
        .rows
        .iter()
        .flat_map(|row| std::iter::once(&row.path).chain(row.targets.iter().flatten()))
        .cloned()
        .collect();
    files.sort_unstable();
    files.dedup();
    files.truncate(WATCH);
    files.shrink_to_fit();
    files
}

/// Una huella de la fecha y el tamaño de `files`: cambia si alguno se escribe, se borra o
/// aparece. Solo pregunta al sistema por cada archivo, sin leerlo.
pub fn fingerprint(files: &[PathBuf]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for file in files {
        match std::fs::metadata(file) {
            Ok(meta) => {
                meta.len().hash(&mut hasher);
                meta.modified().ok().hash(&mut hasher);
            }
            Err(_) => 0u8.hash(&mut hasher),
        }
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn vault() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (path, text) in [
            (
                "Libros/Año ñandú.md",
                "---\npaginas: 320\nestado: pendiente\n---\nUno",
            ),
            ("Libros/B.md", "---\npaginas: 120\n---\n"),
            ("Libros/C.md", "---\npaginas: mucho\n---\n"),
            ("Libros/Sub/D.md", "Sin propiedades #novela/negra"),
            ("Otra/E.md", "---\npaginas: 900\ntags: [novela]\n---\n"),
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    fn names(table: &Table) -> Vec<&str> {
        table.rows.iter().map(|r| r.cells[0].as_str()).collect()
    }

    fn base(direction: &str, limit: &str) -> Base {
        Base::parse(&format!(
            "filters: file.inFolder(\"Libros\")\nviews:\n  - type: table\n    order: [file.name, paginas]\n    sort:\n      - property: paginas\n        direction: {direction}\n{limit}"
        ))
        .unwrap()
    }

    #[test]
    fn filters_sorts_and_limits() {
        let dir = vault();
        let table = query(dir.path(), &base("DESC", ""), None).unwrap();
        assert_eq!(names(&table), ["Año ñandú", "B", "C", "D"]);
        assert_eq!(table.total, 4);
        assert_eq!(table.rows[0].cells[1], "320");
        assert!(table.rows[0].path.ends_with("Libros/Año ñandú.md"));
        // Guardar una nota fuera de esa carpeta no tiene por qué repetir la consulta.
        assert_eq!(table.scope, dir.path().join("Libros"));
        let all = Base::parse("views:\n  - type: table\n").unwrap();
        assert_eq!(query(dir.path(), &all, None).unwrap().scope, dir.path());
        let cut = query(dir.path(), &base("DESC", "    limit: 2\n"), None).unwrap();
        assert_eq!(cut.rows.len(), 2);
        assert_eq!(cut.total, 4);
    }

    #[test]
    fn missing_values_go_last_both_ways() {
        let dir = vault();
        let table = query(dir.path(), &base("ASC", ""), None).unwrap();
        assert_eq!(names(&table), ["B", "Año ñandú", "C", "D"]);
    }

    #[test]
    fn a_bad_expression_lists_nothing() {
        let dir = vault();
        let bad = Base::parse("views:\n  - type: table\n    filters: 'paginas >'\n").unwrap();
        let error = query(dir.path(), &bad, None).unwrap_err();
        assert!(
            error.contains("paginas >") && error.contains("posición"),
            "{error}"
        );
    }

    #[test]
    fn tags_come_from_text_and_properties() {
        let dir = vault();
        let tagged =
            Base::parse("filters: file.hasTag(\"novela\")\nviews:\n  - type: table\n").unwrap();
        let mut found = names(&query(dir.path(), &tagged, None).unwrap())
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        found.sort();
        assert_eq!(found, ["D", "E"]);
    }

    /// El tipo de una columna sale de los valores de verdad, no del texto que se pinta:
    /// una casilla se pinta «sí»/«no» y una fecha con hora cambia de forma.
    #[test]
    fn column_kinds_come_from_the_values() {
        let dir = vault();
        fs::write(
            dir.path().join("Otra/F.md"),
            "---\nleido: false\nvisto: 2026-03-01\n---\n",
        )
        .unwrap();
        let named = Base::parse(
            "filters: file.inFolder(\"Otra\")\nviews:\n  - type: table\n    order: [file.name, leido, visto, paginas]\n",
        )
        .unwrap();
        let table = query(dir.path(), &named, None).unwrap();
        let kinds: Vec<_> = table.columns.iter().map(|c| c.kind).collect();
        assert_eq!(kinds[1..], [Kind::Check, Kind::Date, Kind::Number]);
    }

    #[test]
    fn default_columns() {
        let dir = vault();
        let plain = Base::parse(
            "filters: file.inFolder(\"Libros\")\nproperties:\n  paginas:\n    displayName: Páginas\nviews:\n  - type: table\n",
        )
        .unwrap();
        let table = query(dir.path(), &plain, None).unwrap();
        let keys: Vec<_> = table.columns.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["file.name", "paginas", "estado"]);
        assert_eq!(table.columns[1].title, "Páginas");
        assert_eq!(table.columns[1].kind, Kind::Number);
        assert!(!table.columns[0].editable && table.columns[1].editable);
    }

    #[test]
    fn only_the_named_folder_is_walked() {
        let only = |yaml: &str| walk_root(Base::parse(yaml).unwrap().filters.as_ref());
        assert_eq!(
            only("filters: file.inFolder(\"Libros\")\n"),
            Some("Libros".into())
        );
        assert_eq!(
            only("filters:\n  and:\n    - estado == 1\n    - file.inFolder(\"Ñu/Sub\")\n"),
            Some("Ñu/Sub".into())
        );
        assert_eq!(only("filters:\n  or:\n    - file.inFolder(\"Ñu\")\n"), None);
        assert_eq!(only("filters: '!file.inFolder(\"Ñu\")'\n"), None);
        // Una carpeta que no existe da una tabla vacía, no un error.
        let dir = vault();
        let missing =
            Base::parse("filters: file.inFolder(\"Nada\")\nviews:\n  - type: table\n").unwrap();
        assert_eq!(query(dir.path(), &missing, None).unwrap().total, 0);
    }

    /// Una Base no lee nada fuera de la bóveda, la escriba quien la escriba.
    #[test]
    fn a_folder_outside_the_vault_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let (root, outside) = (dir.path().join("v"), dir.path().join("fuera"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secreto.md"), "---\nclave: 1\n---\n").unwrap();
        for folder in ["../fuera", "Libros/../../fuera", "./../fuera", "/../fuera"] {
            let base = Base::parse(&format!(
                "filters: file.inFolder(\"{folder}\")\nviews:\n  - type: table\n"
            ))
            .unwrap();
            let error = query(&root, &base, None).unwrap_err();
            assert!(error.contains("fuera de la rama"), "{folder}: {error}");
        }
        // Una ruta absoluta nunca lee la carpeta de fuera. En Unix, la que empieza por «/» se
        // lee dentro de la bóveda y da una tabla vacía; en Windows, la que lleva unidad («C:»)
        // es un error.
        let absolute = outside.to_string_lossy().into_owned();
        let base = Base::parse(&format!(
            "filters: file.inFolder(\"{absolute}\")\nviews:\n  - type: table\n"
        ))
        .unwrap();
        match query(&root, &base, None) {
            Ok(table) => assert_eq!(table.total, 0, "{absolute}"),
            Err(error) => assert!(error.contains("fuera de la rama"), "{absolute}: {error}"),
        }
    }

    #[test]
    fn a_view_by_name_and_a_missing_one() {
        let dir = vault();
        let two = Base::parse(
            "views:\n  - type: table\n    name: Una\n  - type: table\n    name: Dos\n    filters: file.inFolder(\"Otra\")\n",
        )
        .unwrap();
        let table = query(dir.path(), &two, Some("Dos")).unwrap();
        assert_eq!((table.view.as_str(), table.total), ("Dos", 1));
        assert_eq!(table.views, ["Una", "Dos"]);
        assert!(query(dir.path(), &two, Some("Tres")).is_err());
    }

    #[test]
    fn clicking_a_title_sorts_numbers_as_numbers() {
        let row = |cells: [&str; 2]| Row {
            path: PathBuf::new(),
            cells: cells.map(str::to_owned).to_vec(),
            targets: Vec::new(),
            group: None,
            icon: None,
            cover: None,
        };
        let mut rows = vec![
            row(["a", "10"]),
            row(["b", ""]),
            row(["c", "9"]),
            row(["d", "x"]),
        ];
        sort_rows(&mut rows, 1, false);
        let order: Vec<_> = rows.iter().map(|r| r.cells[0].as_str()).collect();
        assert_eq!(order, ["c", "a", "d", "b"]);
        sort_rows(&mut rows, 1, true);
        let order: Vec<_> = rows.iter().map(|r| r.cells[0].as_str()).collect();
        assert_eq!(order, ["a", "c", "d", "b"]);
    }

    #[test]
    fn changes_from_outside_change_the_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("P")).unwrap();
        fs::write(root.join("P/Alfa.md"), "---\nestado: activo\n---\n").unwrap();
        fs::write(root.join("T.md"), "---\nproyecto: \"[[Alfa]]\"\n---\n").unwrap();
        fs::write(root.join("U.md"), "---\nproyecto: \"[[Alfa]]\"\n---\n").unwrap();
        let base = Base::parse(
            "filters: file.inFolder(\"\")\nviews:\n  - type: table\n    order: [file.name, proyecto.estado]\n",
        )
        .unwrap();
        let table = query(root, &base, None).unwrap();
        let files = watched(&table);
        // Las dos filas y el proyecto, una sola vez aunque lo enlacen las dos.
        assert_eq!(
            files,
            [root.join("P/Alfa.md"), root.join("T.md"), root.join("U.md")]
        );
        let before = fingerprint(&files);
        assert_eq!(before, fingerprint(&files));
        fs::write(
            root.join("P/Alfa.md"),
            "---\nestado: cerrado y terminado\n---\n",
        )
        .unwrap();
        let after = fingerprint(&files);
        assert_ne!(before, after);
        fs::remove_file(root.join("U.md")).unwrap();
        assert_ne!(after, fingerprint(&files));
    }

    #[test]
    fn edit_value_follows_the_column_type() {
        use crate::properties::{Value, read};
        assert!(matches!(read(Kind::Number, "3,5"), Ok(Value::Number(_))));
        assert!(matches!(read(Kind::List, "a, b"), Ok(Value::List(l)) if l.len() == 2));
        assert!(read(Kind::Date, "ayer").is_err());
        let base = Base::parse(&crate::bases::new_base_yaml("Libros/Ñu")).unwrap();
        assert_eq!(base.views[0].kind, "table");
        assert_eq!(base.views[0].order, ["file.name"]);
        assert_eq!(walk_root(base.filters.as_ref()), Some("Libros/Ñu".into()));
        // En la raíz no hay filtro de carpeta: se ven todas las notas.
        let all = Base::parse(&crate::bases::new_base_yaml("")).unwrap();
        assert!(all.filters.is_none());
        // Un nombre con comillas no rompe el YAML ni la expresión.
        let odd = Base::parse(&crate::bases::new_base_yaml("Dice \"hola\"")).unwrap();
        assert_eq!(
            walk_root(odd.filters.as_ref()),
            Some("Dice \"hola\"".into())
        );
    }

    /// Una relación sigue el enlace en columnas, filtros y orden; su columna no se edita
    /// y lleva a la nota enlazada, que puede estar fuera de la carpeta recorrida.
    #[test]
    fn relations_in_columns_filters_and_sort() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (path, text) in [
            (
                "Proyectos/Alfa.md",
                "---\nestado: activo\nprioridad: 2\n---\n",
            ),
            (
                "Proyectos/Beta.md",
                "---\nestado: parado\nprioridad: 1\n---\n",
            ),
            ("Tareas/Uno.md", "---\nproyecto: \"[[Alfa]]\"\n---\n"),
            ("Tareas/Dos.md", "---\nproyecto: \"[[Beta]]\"\n---\n"),
            ("Tareas/Tres.md", "---\nproyecto: \"[[No existe]]\"\n---\n"),
            (
                "Tareas/Cuatro.md",
                "---\nproyecto: \"[[Proyectos/Alfa|A]]\"\n---\n",
            ),
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let base = Base::parse(
            "filters: file.inFolder(\"Tareas\")\nproperties:\n  proyecto.estado:\n    displayName: Estado\nviews:\n  - type: table\n    order: [file.name, proyecto.estado, proyecto]\n    sort:\n      - property: proyecto.asFile().properties.prioridad\n        direction: ASC\n      - property: file.name\n        direction: ASC\n",
        )
        .unwrap();
        let table = query(root, &base, None).unwrap();
        let rows: Vec<_> = table
            .rows
            .iter()
            .map(|r| (r.cells[0].as_str(), r.cells[1].as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Dos", "parado"),
                ("Cuatro", "activo"),
                ("Uno", "activo"),
                ("Tres", "")
            ]
        );
        assert!(table.follows);
        assert_eq!(table.columns[1].title, "Estado");
        assert!(!table.columns[1].editable && table.columns[2].editable);
        assert_eq!(
            table.rows[0].targets[1],
            Some(root.join("Proyectos/Beta.md"))
        );
        assert_eq!(table.rows[0].targets[2], None);
        assert_eq!(table.rows[3].targets[1], None);
        let active = Base::parse(
            "filters:\n  and:\n    - file.inFolder(\"Tareas\")\n    - proyecto.estado == \"activo\"\nviews:\n  - type: table\n",
        )
        .unwrap();
        let mut found = names(&query(root, &active, None).unwrap())
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        found.sort();
        assert_eq!(found, ["Cuatro", "Uno"]);
        // Sin relaciones no se lee nada más ni cambia con notas de fuera.
        let plain =
            Base::parse("filters: file.inFolder(\"Tareas\")\nviews:\n  - type: table\n").unwrap();
        let table = query(root, &plain, None).unwrap();
        assert!(!table.follows && table.rows.iter().all(|r| r.targets.is_empty()));
    }

    /// Un bloque `consulta` busca también por texto y sale por nombre.
    #[test]
    fn an_inline_query_finds_by_text_and_sorts_by_name() {
        let dir = vault();
        let by_text = crate::bases::inline("file.hasText(\"uno\")").unwrap();
        assert_eq!(
            names(&query(dir.path(), &by_text, None).unwrap()),
            ["Año ñandú"]
        );
        let in_books = crate::bases::inline("file.inFolder(\"Libros\")").unwrap();
        assert_eq!(
            names(&query(dir.path(), &in_books, None).unwrap()),
            ["Año ñandú", "B", "C", "D"]
        );
    }

    fn board() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in [
            (
                "T/A.md",
                "---\nestado: hecho\nfecha: 2026-03-02\nicon: 🐢\ncover: azul\n---\n",
            ),
            (
                "T/B.md",
                "---\nestado: en curso\nfecha: 2026-03-02 10:00\n---\n",
            ),
            (
                "T/C.md",
                "---\nestado: Hecho\nfecha: pronto\nicon: no\n---\n",
            ),
            ("T/D.md", "Sin propiedades"),
        ] {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    fn view(dir: &tempfile::TempDir, yaml: &str) -> Table {
        let order = if yaml.contains("order:") {
            ""
        } else {
            "    order: [file.name, estado]\n"
        };
        let base = Base::parse(&format!(
            "filters: file.inFolder(\"T\")\nviews:\n  - sort:\n      - property: file.name\n        direction: ASC\n{order}{yaml}"
        ))
        .unwrap();
        query(dir.path(), &base, None).unwrap()
    }

    fn groups(table: &Table) -> Vec<(&str, Option<&str>)> {
        table
            .rows
            .iter()
            .map(|r| (r.cells[0].as_str(), r.group.as_deref()))
            .collect()
    }

    #[test]
    fn a_kanban_groups_by_a_property_in_order() {
        let dir = board();
        let table = view(
            &dir,
            "    type: kanban\n    groupBy:\n      property: note.estado\n    groups: [pendiente, hecho]\n",
        );
        assert_eq!(table.kind, "kanban");
        let group = table.group.clone().unwrap();
        assert_eq!(
            (group.key.as_str(), group.kind, group.movable),
            ("estado", Kind::Text, true)
        );
        // Las de `groups` primero, aunque estén vacías; «Hecho» cae en «hecho»; sin valor, al final.
        assert_eq!(group.values, ["pendiente", "hecho", "en curso", ""]);
        assert_eq!(
            groups(&table),
            [
                ("A", Some("hecho")),
                ("B", Some("en curso")),
                ("C", Some("Hecho")),
                ("D", Some(""))
            ]
        );
        let by_file = view(&dir, "    type: kanban\n    groupBy: file.folder\n");
        assert!(!by_file.group.unwrap().movable);
        let missing = Base::parse("views:\n  - type: kanban\n").unwrap();
        assert!(missing.views[0].warnings[0].contains("groupBy"));
        assert!(
            Base::parse("views:\n  - type: map\n").unwrap().views[0].warnings[0].contains("aún no")
        );
    }

    #[test]
    fn a_calendar_puts_each_note_on_its_day() {
        let dir = board();
        let table = view(&dir, "    type: calendar\n    date: fecha\n");
        assert_eq!(
            groups(&table),
            [
                ("A", Some("2026-03-02")),
                ("B", Some("2026-03-02")),
                ("C", None),
                ("D", None)
            ]
        );
        // Sin `date`, la primera columna de fecha; sin ninguna, un aviso.
        let fallback = view(&dir, "    type: calendar\n    order: [file.name, fecha]\n");
        assert_eq!(fallback.rows[0].group.as_deref(), Some("2026-03-02"));
        let none = view(&dir, "    type: calendar\n");
        assert!(none.warnings.iter().any(|w| w.contains("date")));
    }

    #[test]
    fn cards_read_the_icon_and_cover() {
        let dir = board();
        let table = view(&dir, "    type: cards\n");
        let heads: Vec<_> = table
            .rows
            .iter()
            .map(|r| (r.icon.as_deref(), r.cover.as_deref()))
            .collect();
        assert_eq!(
            heads,
            [
                (Some("🐢"), Some("azul")),
                (None, None),
                (None, None),
                (None, None)
            ]
        );
        assert_eq!(day_of("2026-03-02 10:00"), Some("2026-03-02".into()));
        assert_eq!(day_of("pronto"), None);
    }

    #[test]
    fn to_yaml_round_trips() {
        let definition = serde_json::json!({
            "filters": { "and": ["file.inFolder(\"Ñu\")"] },
            "views": [{ "type": "table", "name": "T", "order": ["file.name"], "limit": 5 }]
        });
        let yaml = to_yaml(&definition).unwrap();
        let base = Base::parse(&yaml).unwrap();
        assert!(matches!(&base.filters, Some(Filter::And(list)) if list.len() == 1));
        assert_eq!(base.views[0].name, "T");
        assert_eq!(base.views[0].order, ["file.name"]);
        assert_eq!(base.views[0].limit, Some(5));
        assert!(to_yaml(&serde_json::json!("texto")).is_err());
    }

    #[test]
    fn formulas_and_summaries_in_a_table() {
        let dir = vault();
        let yaml = "filters:\n  and:\n    - file.inFolder(\"Libros\")\n    - estado != \"x\" || formula.doble == null\nformulas:\n  doble: paginas * 2\n  etiquetas: file.tags.length\n  mala: paginas *\nsummaries:\n  propio: values.sum() + 1\nviews:\n  - type: table\n    order: [file.name, paginas, formula.doble, formula.etiquetas]\n    sort:\n      - property: formula.doble\n        direction: DESC\n    summaries:\n      formula.doble: Sum\n      paginas: propio\n      file.name: Filled\n      formula.etiquetas: Nada\n";
        let base = Base::parse(yaml).unwrap();
        let table = query(dir.path(), &base, None).unwrap();
        assert_eq!(names(&table), ["Año ñandú", "B", "C", "D"]);
        assert_eq!(table.rows[0].cells[2], "640");
        assert_eq!(table.rows[2].cells[2], "", "un texto no se multiplica");
        assert_eq!(table.rows[3].cells[3], "1", "la fórmula lee las etiquetas");
        assert_eq!(table.columns[2].title, "doble");
        assert!(!table.columns[2].editable && table.columns[2].kind == Kind::Number);
        let sums: Vec<_> = table
            .sums
            .iter()
            .map(|s| s.as_ref().map(|s| s.value.as_str()))
            .collect();
        assert_eq!(sums, [Some("4"), Some("441"), Some("880"), None]);
        let warnings = table.warnings.join(" ");
        assert!(
            warnings.contains("«mala»") && warnings.contains("«Nada»"),
            "{warnings}"
        );
    }

    #[test]
    fn every_summary_has_a_value() {
        let nums = [Val::Num(2.), Val::Num(4.), Val::Null, Val::Bool(true)];
        let own = Default::default();
        for (name, _) in SUMMARIES {
            assert!(summarize(name, &nums, &own).is_some(), "{name}");
            assert!(summarize(name, &[], &own).is_some(), "{name}");
        }
        let of = |name| summarize(name, &nums, &own).unwrap();
        assert_eq!((of("Sum"), of("Average")), ("6".into(), "3".into()));
        assert_eq!((of("Stddev"), of("Range")), ("1".into(), "2".into()));
        assert_eq!((of("Empty"), of("Checked")), ("1".into(), "1".into()));
        assert_eq!(summarize("Otro", &nums, &own), None);
    }

    #[test]
    fn cards_keep_the_order_left_by_hand() {
        let dir = vault();
        let yaml = "filters: file.inFolder(\"Libros\")\nviews:\n  - type: cards\n    cardOrder: [Libros/C, Libros/Nada, Libros/Año ñandú]\n    sort:\n      - property: file.name\n        direction: DESC\n";
        let table = query(dir.path(), &Base::parse(yaml).unwrap(), None).unwrap();
        assert_eq!(names(&table), ["C", "Año ñandú", "D", "B"]);
    }

    #[test]
    fn a_new_note_takes_what_the_filters_ask() {
        let dir = vault();
        let yaml = "filters:\n  and:\n    - file.hasTag(\"novela\")\n    - paginas == 3\n    - or: [a == 1, b == 2]\nviews:\n  - type: calendar\n    date: visto\n    span: week\n    filters: leido == true\n";
        let table = query(dir.path(), &Base::parse(yaml).unwrap(), None).unwrap();
        assert!(table.week);
        assert_eq!(table.date.as_deref(), Some("visto"));
        assert_eq!(
            table.demands,
            [
                ("tags".to_owned(), Value::List(vec!["novela".into()])),
                ("paginas".to_owned(), Value::Number("3".into())),
                ("leido".to_owned(), Value::Check(true)),
            ]
        );
    }
}
