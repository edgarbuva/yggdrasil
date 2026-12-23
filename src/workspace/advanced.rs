//! La vista avanzada: todas las bóvedas en la barra lateral y, al lado, la lista de notas de
//! la bóveda, de una carpeta o de las plantillas, de la más reciente a la más antigua.
//!
//! La lista sale de un índice ligero (ruta y fecha de cada nota, sin leer ninguna) que se hace
//! en segundo plano y se suelta al volver a la vista simple.
use super::sections::{Head, Section};
use super::shelf::{self, Dir, Item};
use super::*;
use crate::links::Graph;
use crate::status::Status;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

/// Ancho de la columna de la lista de notas.
pub(super) const LIST: f32 = 300.;
/// Más notas que estas no entran en el índice: la memoria queda acotada en bóvedas enormes.
const MAX_NOTES: usize = 50_000;
/// Alto de cada hoja de la lista.
const ROW: f32 = 78.;
/// Principios de hoja que se guardan como mucho para la lista.
const MAX_PREVIEWS: usize = 240;
/// Lo que se lee del principio de cada hoja para su resumen.
const PREVIEW_BYTES: u64 = 4096;

/// Qué notas enseña la lista.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Place {
    /// Todas las de la bóveda.
    #[default]
    All,
    /// Las de todas las ramas registradas, juntas.
    Everywhere,
    /// Las de una carpeta y sus subcarpetas.
    Folder(PathBuf),
    /// Las plantillas de la bóveda.
    Templates,
    /// Los canvas (tableros) de la rama.
    Canvases,
}

/// Qué es cada archivo del índice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Note,
    Template,
    Canvas,
    Base,
}

impl Kind {
    /// Sale entre las hojas de la rama y de su carpeta.
    pub(super) fn listed(self) -> bool {
        matches!(self, Kind::Note | Kind::Base)
    }
}

/// Lo que acota la lista además del sitio. Los dos filtros se suman: «activas con #viaje».
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Filter {
    pub status: Option<Status>,
    /// Una etiqueta entera; vale también para sus subetiquetas.
    pub tag: Option<String>,
}

impl Filter {
    fn any(&self) -> bool {
        self.status.is_some() || self.tag.is_some()
    }
}

/// Una nota del índice. El título sale del nombre del archivo al pintarla.
#[derive(Debug)]
pub(super) struct Row {
    pub path: Box<Path>,
    /// Segundos desde 1970 de la última edición.
    pub modified: u64,
    pub kind: Kind,
}

/// El estado de la lista, que empieza vacía.
struct Listing(ListState);

impl Default for Listing {
    fn default() -> Self {
        Self(ListState::new(0, ListAlignment::Top, px(400.)))
    }
}

#[derive(Default)]
pub(super) struct Advanced {
    /// Las bóvedas registradas, con su nombre e icono.
    vaults: Option<Vec<Vault>>,
    pub place: Place,
    filter: Filter,
    /// Versión del grafo con la que se filtró: si cambia, el estado de alguna nota pudo cambiar.
    seen: u64,
    /// Cuántas notas hay en cada estado, por versión del grafo, para no contarlas en cada cuadro.
    counts: Cell<Option<(u64, [usize; 4])>>,
    rows: Option<Vec<Row>>,
    /// Las hojas de todas las ramas, solo mientras se ven juntas.
    wide: Option<Vec<Row>>,
    /// La hoja de otra rama que hay que abrir en cuanto se cambie a ella.
    pub after: Option<PathBuf>,
    /// Las filas de `rows` que caben en `place`, en orden.
    shown: Vec<u32>,
    scanning: bool,
    again: bool,
    /// Ya se pidió el índice para el próximo momento libre.
    waking: bool,
    /// Cambia con la bóveda: lo que llegue de la anterior se tira.
    epoch: u64,
    /// Las filas que se pintan: las de `shown`, repartidas por carpetas o seguidas.
    items: Vec<Item>,
    list: Listing,
    /// La lista va por fecha en vez de por carpetas.
    pub by_date: bool,
    /// Las carpetas desplegadas en la lista.
    unfolded: HashSet<PathBuf>,
    /// El buscador de la lista, y lo escrito sin tildes ni mayúsculas.
    pub search: Option<Entity<input::TextInput>>,
    pub query: String,
    /// Las carpetas de la rama, en el orden del árbol de la barra lateral.
    pub dirs: Vec<Dir>,
    /// Las que están desplegadas en ese árbol.
    pub open_dirs: HashSet<PathBuf>,
    /// El desplazamiento de la barra lateral.
    pub nav: ScrollHandle,
    /// Cuántas veces cambió lo que enseña la lista: cada cambio estrena su animación de entrada.
    shifts: usize,
    /// Las secciones de la barra lateral que están plegadas.
    pub folded: HashSet<sections::Section>,
    /// Cuántas veces se desplegó cada sección: anima su contenido al aparecer. Va por
    /// sección para que abrir una no vuelva a animar las demás.
    pub unfolds: [u32; sections::Section::COUNT],
    /// Un trozo del principio de las hojas que se están viendo, para la lista. Solo las de la
    /// pantalla y unas pocas más: se suelta al volver a la vista simple.
    previews: RefCell<HashMap<Box<Path>, (u64, SharedString)>>,
    /// Hojas cuyo trozo hay que leer en el próximo momento libre.
    missing: RefCell<Vec<Box<Path>>>,
    reading: bool,
    /// Ya se va a pedir su lectura.
    asked: bool,
    /// Lo que guarda la papelera de Drasil, mientras la vista avanzada está puesta.
    pub trash: Option<Vec<crate::trash::Item>>,
    /// La ventanita de la Papelera está abierta. Empieza cerrada.
    pub trash_open: bool,
    pub look: Option<Look>,
    /// La pestaña con el menú de estados abierto.
    status_menu: Option<usize>,
    /// Las plantillas del menú de «Nueva», mientras está abierto.
    new_menu: Option<Vec<crate::journal::Template>>,
}

/// El diálogo para poner nombre e icono a una bóveda.
pub(super) struct Look {
    path: PathBuf,
    name: Entity<input::TextInput>,
    search: Entity<input::TextInput>,
    icon: Option<String>,
    error: Option<String>,
    saving: bool,
}

/// Todas las notas Markdown de la bóveda y sus plantillas, de la más reciente a la más antigua.
pub(super) fn survey(root: &Path) -> Vec<Row> {
    survey_with(root, &mut Vec::new())
}

/// Lo mismo, apuntando en `dirs` las carpetas por las que pasa.
fn survey_with(root: &Path, dirs: &mut Vec<PathBuf>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut walk = |start: PathBuf, template: bool, rows: &mut Vec<Row>| {
        let stamp = |path: &Path| {
            fs::metadata(path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs())
        };
        let mut pending = vec![start];
        while let Some(dir) = pending.pop() {
            for entry in list(&dir).unwrap_or_default() {
                if rows.len() >= MAX_NOTES {
                    return;
                }
                if entry.folder {
                    if !template {
                        dirs.push(entry.path.clone());
                    }
                    pending.push(entry.path);
                } else if entry.path.extension().is_some_and(|x| x == "md") {
                    rows.push(Row {
                        modified: stamp(&entry.path),
                        path: entry.path.into_boxed_path(),
                        kind: if template { Kind::Template } else { Kind::Note },
                    });
                } else if !template && entry.path.extension().is_some_and(|x| x == "base") {
                    rows.push(Row {
                        modified: stamp(&entry.path),
                        path: entry.path.into_boxed_path(),
                        kind: Kind::Base,
                    });
                } else if !template
                    && canvases::is_canvas(&entry.path)
                    // Un `.canvas` de Obsidian ya importado se ve por su `.ycanvas`.
                    && !(entry.path.extension().is_some_and(|x| x == "canvas")
                        && entry.path.with_extension("ycanvas").exists())
                {
                    rows.push(Row {
                        modified: stamp(&entry.path),
                        path: entry.path.into_boxed_path(),
                        kind: Kind::Canvas,
                    });
                }
            }
        }
    };
    walk(root.to_owned(), false, &mut rows);
    let templates = crate::journal::TEMPLATES_DIR
        .iter()
        .fold(root.to_owned(), |dir, part| dir.join(part));
    walk(templates, true, &mut rows);
    rows.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.path.cmp(&b.path))
    });
    rows.shrink_to_fit();
    rows
}

/// Las hojas de todas las ramas, de la más reciente a la más antigua. Una rama dentro de
/// otra no repite las suyas.
fn survey_all(roots: &[PathBuf]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        for row in survey(root) {
            if rows.len() < MAX_NOTES && row.kind == Kind::Note && seen.insert(row.path.clone()) {
                rows.push(row);
            }
        }
    }
    rows.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.path.cmp(&b.path))
    });
    rows.shrink_to_fit();
    rows
}

/// Las filas que caben en un sitio y en el filtro, por su posición en `rows`. El estado y las
/// etiquetas salen del grafo; sin él, ninguna nota pasa un filtro.
fn select(
    rows: &[Row],
    place: &Place,
    filter: &Filter,
    graph: Option<&Graph>,
    root: &Path,
) -> Vec<u32> {
    let fits = |row: &Row| {
        if !filter.any() {
            return true;
        }
        let (Some(graph), Some(id)) = (graph, crate::links::id(root, &row.path)) else {
            return false;
        };
        filter
            .status
            .is_none_or(|status| graph.status_of(&id) == Some(status))
            && filter.tag.as_deref().is_none_or(|tag| {
                graph
                    .tags_of(&id)
                    .iter()
                    .any(|t| crate::tags::within(t, tag))
            })
    };
    rows.iter()
        .enumerate()
        .filter(|(_, row)| match place {
            Place::All => row.kind.listed(),
            Place::Everywhere => row.kind == Kind::Note,
            Place::Templates => row.kind == Kind::Template,
            Place::Canvases => row.kind == Kind::Canvas,
            Place::Folder(dir) => row.kind.listed() && row.path.starts_with(dir),
        })
        .filter(|(_, row)| fits(row))
        .map(|(i, _)| i as u32)
        .collect()
}

/// Hace cuánto: «hace 5 min», «ayer», «hace 3 semanas»…
/// La capa de los menús que se abren sobre la nota: por encima de todo lo demás.
const MENU_LAYER: usize = 3;

pub(super) fn ago(now: u64, then: u64) -> String {
    let secs = now.saturating_sub(then);
    let (min, hour, day) = (60, 3600, 86_400);
    match secs {
        _ if then == 0 => String::new(),
        s if s < min => "ahora".into(),
        s if s < hour => format!("hace {} min", s / min),
        s if s < day => format!("hace {} h", s / hour),
        s if s < 2 * day => "ayer".into(),
        s if s < 14 * day => format!("hace {} días", s / day),
        s if s < 60 * day => format!("hace {} semanas", s / (7 * day)),
        s if s < 365 * day => format!("hace {} meses", s / (30 * day)),
        s => match s / (365 * day) {
            1 => "hace 1 año".into(),
            n => format!("hace {n} años"),
        },
    }
}

/// El círculo de tareas de una fila: la parte hecha, en octavos, sobre un aro tenue. «2 de 5
/// tareas» al pasar el ratón.
fn ring(id: (&'static str, usize), done: u16, total: u16, cx: &App) -> Stateful<Div> {
    let t = theme::of(cx);
    let eighths = (u32::from(done) * 8 / u32::from(total.max(1))) as usize;
    let arc = match eighths {
        1 => Some("ring-1"),
        2 => Some("ring-2"),
        3 => Some("ring-3"),
        4 => Some("ring-4"),
        5 => Some("ring-5"),
        6 => Some("ring-6"),
        7 => Some("ring-7"),
        _ => None,
    };
    let finished = done >= total;
    let label = format!("{done} de {total} tareas");
    div()
        .id(id)
        .flex_none()
        .relative()
        .size(px(12.))
        .aria_label(label.clone())
        .tooltip(ui::hint(label, None))
        .child(ui::icon(
            "ring",
            12.,
            if finished {
                Status::Done.color(theme::dark(cx))
            } else {
                t.line_strong
            },
        ))
        .children((!finished).then_some(arc).flatten().map(|arc| {
            div()
                .absolute()
                .inset_0()
                .child(ui::icon(arc, 12., t.accent))
        }))
}

/// Los primeros bytes de una hoja, sin partir una letra por la mitad.
fn read_start(path: &Path) -> io::Result<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(PREVIEW_BYTES)
        .read_to_end(&mut bytes)?;
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => {
            let valid = e.utf8_error().valid_up_to();
            let mut bytes = e.into_bytes();
            bytes.truncate(valid);
            String::from_utf8(bytes).unwrap_or_default()
        }
    };
    Ok(text)
}

/// Un resumen de una línea: el texto del principio de la hoja sin propiedades, sin el primer
/// título y sin las marcas de Markdown.
pub(super) fn excerpt(text: &str) -> String {
    const MAX: usize = 160;
    let mut lines = text.lines().map(str::trim).peekable();
    // Las propiedades del principio no son texto; sin el cierre, todo lo es.
    if lines.peek() == Some(&"---") && text.lines().skip(1).any(|l| l.trim() == "---") {
        lines.next();
        for line in lines.by_ref() {
            if line == "---" {
                break;
            }
        }
    }
    let mut out = String::new();
    let mut fence = false;
    let mut first = true;
    for line in lines {
        if line.starts_with("```") || line.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence || line.is_empty() || line.starts_with("<!--") || line.starts_with("|") {
            continue;
        }
        if line
            .chars()
            .all(|c| matches!(c, '-' | '*' | '_' | '=' | ' '))
        {
            continue;
        }
        // «#idea» es una etiqueta; un título lleva espacio tras sus almohadillas.
        let heading = line.starts_with('#') && line.trim_start_matches('#').starts_with(' ');
        let plain = if heading {
            line.trim_start_matches('#').trim_start()
        } else {
            line
        };
        // El primer título suele repetir el nombre de la hoja.
        if heading && first && out.is_empty() {
            first = false;
            continue;
        }
        let plain = [
            "- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "- ", "* ", "+ ", "> ",
        ]
        .iter()
        .find_map(|mark| plain.strip_prefix(mark))
        .unwrap_or(plain);
        let plain = match plain.split_once(". ") {
            Some((n, rest)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => rest,
            _ => plain,
        };
        let clean: String = plain
            .replace("[[", "")
            .replace("]]", "")
            .chars()
            .filter(|c| !matches!(c, '*' | '`' | '~'))
            .collect();
        let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        if clean.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str(" · ");
        }
        out.push_str(&clean);
        if out.chars().count() >= MAX {
            break;
        }
    }
    if out.chars().count() > MAX {
        out = out
            .chars()
            .take(MAX)
            .collect::<String>()
            .trim_end()
            .to_owned();
        out.push('…');
    }
    out
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Advanced {
    /// La fila que corresponde a la posición `at` de `listed_rows`, que no cuenta los títulos.
    fn item_of(&self, at: usize) -> Option<usize> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| !matches!(item, Item::Loose(_)))
            .nth(at)
            .map(|(i, _)| i)
    }

    /// Lleva la fila `at` de la lista a la vista, si no lo está.
    pub(super) fn reveal(&self, at: usize) {
        if let Some(item) = self.item_of(at) {
            self.show_item(item);
        }
    }

    fn show_item(&self, item: usize) {
        let list = &self.list.0;
        let view = list.viewport_bounds();
        let shown = list
            .bounds_for_item(item)
            .is_some_and(|b| b.top() >= view.top() && b.bottom() <= view.bottom());
        if !shown {
            // Con un par de filas por encima, para ver de dónde sale.
            list.scroll_to(ListOffset {
                item_ix: item.saturating_sub(2),
                offset_in_item: px(0.),
            });
        }
    }

    pub(super) fn to_top(&self) {
        self.list.0.scroll_to(ListOffset::default());
    }

    /// Dónde abrir el menú de la fila `at` de la lista, en la ventana.
    pub(super) fn row_point(&self, at: usize) -> Point<Pixels> {
        let list = &self.list.0;
        let bounds = self.item_of(at).and_then(|item| list.bounds_for_item(item));
        bounds.map_or_else(
            || list.viewport_bounds().origin,
            |b| point(b.left() + px(24.), b.bottom()),
        )
    }

    pub(super) fn unfolded(&self, dir: &Path) -> bool {
        self.unfolded.contains(dir)
    }

    /// Pliega o despliega una carpeta de la lista.
    pub(super) fn flip(&mut self, dir: &Path) {
        if !self.unfolded.remove(dir) {
            self.unfolded.insert(dir.to_owned());
        }
    }

    /// Pliega o despliega una carpeta de la barra lateral.
    pub(super) fn flip_dir(&mut self, dir: &Path) {
        if !self.open_dirs.remove(dir) {
            self.open_dirs.insert(dir.to_owned());
        }
    }

    /// Despliega en la barra lateral las carpetas que llevan a `path`.
    pub(super) fn open_to(&mut self, path: &Path, root: &Path) {
        let ups = path.ancestors().skip(1).take_while(|up| *up != root);
        self.open_dirs.extend(ups.map(Path::to_owned));
    }

    /// Dónde se ve una hoja: donde ya se está mirando, si ahí sale, o entre todas.
    pub(super) fn place_for(&self, path: &Path, root: &Path) -> Place {
        let kind = (self.rows.iter().flatten())
            .find(|row| *row.path == *path)
            .map_or(Kind::Note, |row| row.kind);
        match (kind, &self.place) {
            (Kind::Template, _) => Place::Templates,
            (Kind::Canvas, _) => Place::Canvases,
            (Kind::Note | Kind::Base, Place::Folder(dir))
                if path.starts_with(dir) && dir != root =>
            {
                Place::Folder(dir.clone())
            }
            _ => Place::All,
        }
    }

    /// Despliega en la lista las carpetas de `path` y lo lleva a la vista.
    pub(super) fn reveal_path(&mut self, path: &Path, graph: Option<&Graph>, root: &Path) {
        let base = self.base(root).to_owned();
        let ups = path.ancestors().skip(1).take_while(|up| *up != base);
        self.unfolded.extend(ups.map(Path::to_owned));
        self.arrange(graph, root);
        let rows = self.listed().unwrap_or_default();
        let item = self.items.iter().position(
            |item| matches!(item, Item::Note { at, .. } if *rows[*at as usize].path == *path),
        );
        if let Some(item) = item {
            self.show_item(item);
        }
    }

    /// La carpeta desde la que se cuentan los grupos de la lista.
    fn base<'a>(&'a self, root: &'a Path) -> &'a Path {
        match &self.place {
            Place::Folder(dir) => dir,
            _ => root,
        }
    }

    /// La lista va por carpetas: al buscar, al filtrar o por fecha es una sola.
    fn grouped(&self) -> bool {
        !self.by_date
            && self.query.is_empty()
            && !self.filter.any()
            && matches!(self.place, Place::All | Place::Folder(_))
    }

    /// Rehace las filas a partir de `shown`, sin mover la lista de donde está.
    pub(super) fn arrange(&mut self, _graph: Option<&Graph>, root: &Path) {
        let grouped = self.grouped();
        self.items = match self.listed().filter(|_| grouped) {
            Some(rows) => shelf::group(rows, &self.shown, self.base(root), &self.unfolded),
            None => (self.shown.iter())
                .map(|&at| Item::Note { at, depth: 0 })
                .collect(),
        };
        let top = self.list.0.logical_scroll_top();
        self.list.0.reset(self.items.len());
        self.list.0.scroll_to(top);
    }

    /// Vuelve a contar las hojas de cada carpeta. `dirs` si cambiaron las carpetas.
    fn recount(&mut self, dirs: Option<Vec<PathBuf>>, root: &Path) {
        let dirs = dirs.unwrap_or_else(|| {
            let old = std::mem::take(&mut self.dirs);
            old.into_iter().map(|dir| dir.path).collect()
        });
        self.dirs = shelf::tree(dirs, self.rows.as_deref().unwrap_or_default(), root);
    }

    /// Vuelve a la vista simple: el índice y la lista de bóvedas salen de la memoria.
    pub(super) fn rest(&mut self) {
        if self.rows.is_some() || self.vaults.is_some() {
            self.rows = None;
            self.wide = None;
            self.vaults = None;
            self.trash = None;
            self.previews = RefCell::default();
            self.missing = RefCell::default();
            self.shown = Vec::new();
            self.items = Vec::new();
            self.list.0.reset(0);
            self.dirs = Vec::new();
            self.search = None;
            self.query = String::new();
            self.look = None;
            self.new_menu = None;
            self.epoch += 1;
            self.scanning = false;
        }
    }

    /// La vista avanzada está puesta y aún no tiene índice: lo pide, una sola vez.
    pub(super) fn wake(&mut self, view: WeakEntity<Workspace>, cx: &mut App) {
        if self.rows.is_none() && !self.scanning && !self.waking {
            self.waking = true;
            cx.defer(move |cx| {
                view.update(cx, |view, cx| {
                    view.advanced.waking = false;
                    view.survey_notes(cx);
                })
                .ok();
            });
        }
    }

    /// Otra bóveda: lo de la anterior ya no vale, pero la lista de bóvedas sí.
    pub(super) fn reset(&mut self) {
        self.rows = None;
        self.trash = None;
        self.previews = RefCell::default();
        self.shown = Vec::new();
        self.items = Vec::new();
        self.list.0.reset(0);
        self.dirs = Vec::new();
        self.open_dirs.clear();
        self.unfolded.clear();
        // Quien mira todas las ramas sigue viéndolas al abrir una hoja de otra.
        if self.place != Place::Everywhere {
            self.place = Place::All;
        }
        self.filter = Filter::default();
        self.counts.set(None);
        self.new_menu = None;
        self.look = None;
        self.epoch += 1;
        self.scanning = false;
    }

    /// Lo que se está enseñando: el índice de la rama o el de todas.
    fn listed(&self) -> Option<&[Row]> {
        match self.place {
            Place::Everywhere => self.wide.as_deref(),
            _ => self.rows.as_deref(),
        }
    }

    /// La rama de una hoja: la registrada más profunda que la contiene.
    fn vault_of(&self, path: &Path) -> Option<&Vault> {
        self.vaults
            .as_deref()?
            .iter()
            .filter(|v| path.starts_with(&v.path))
            .max_by_key(|v| v.path.as_os_str().len())
    }

    pub(super) fn refilter(&mut self, graph: Option<&Graph>, root: &Path) {
        self.shifts = self.shifts.wrapping_add(1);
        let mut shown = self
            .listed()
            .map(|rows| select(rows, &self.place, &self.filter, graph, root))
            .unwrap_or_default();
        if !self.query.is_empty() {
            let rows = self.listed().unwrap_or_default();
            shown.retain(|&at| {
                let path = &rows[at as usize].path;
                let title = graph.and_then(|graph| {
                    let id = crate::links::id(root, path)?;
                    graph.names.title(&id).cloned()
                });
                let place = path.strip_prefix(root).unwrap_or(path).with_extension("");
                let text = format!("{} {}", place.display(), title.unwrap_or_default());
                shelf::matches(&text, &self.query)
            });
        }
        self.shown = shown;
        self.arrange(graph, root);
    }

    /// El grafo cambió: con un filtro puesto, la lista se rehace por si una nota cambió de
    /// estado o de etiquetas.
    pub(super) fn follow(&mut self, graph: Option<&Graph>, root: &Path, rev: u64) {
        if self.seen != rev {
            self.seen = rev;
            if self.filter.any() {
                self.refilter(graph, root);
            }
        }
    }

    /// Cuántas notas hay en cada estado.
    fn status_counts(&self, graph: Option<&Graph>, rev: u64) -> [usize; 4] {
        match (self.counts.get(), graph) {
            (Some((at, counts)), _) if at == rev => counts,
            (_, Some(graph)) => {
                let counts = graph.status_counts();
                self.counts.set(Some((rev, counts)));
                counts
            }
            _ => [0; 4],
        }
    }

    /// Una hoja o una carpeta cambió de sitio, o se borró: la lista lo enseña ya, sin volver a
    /// recorrer la rama.
    pub(super) fn moved(
        &mut self,
        old: &Path,
        new: Option<&Path>,
        graph: Option<&Graph>,
        root: &Path,
    ) {
        for rows in [&mut self.rows, &mut self.wide].into_iter().flatten() {
            match new {
                Some(new) => rows.iter_mut().for_each(|row| {
                    if let Some(path) = folders::repath(&row.path, old, new) {
                        row.path = path.into();
                    }
                }),
                None => rows.retain(|row| !row.path.starts_with(old)),
            }
        }
        let dirs = std::mem::take(&mut self.dirs).into_iter().map(|d| d.path);
        let dirs = match new {
            Some(new) => dirs
                .map(|dir| folders::repath(&dir, old, new).unwrap_or(dir))
                .collect(),
            None => dirs.filter(|dir| !dir.starts_with(old)).collect(),
        };
        self.recount(Some(dirs), root);
        for open in [&mut self.open_dirs, &mut self.unfolded] {
            let inside: Vec<_> = open.extract_if(|dir| dir.starts_with(old)).collect();
            open.extend((inside.iter()).filter_map(|dir| folders::repath(dir, old, new?)));
        }
        if let Place::Folder(dir) = &mut self.place
            && dir.starts_with(old)
        {
            self.place = match new.and_then(|new| folders::repath(dir, old, new)) {
                Some(dir) => Place::Folder(dir),
                None => Place::All,
            };
        }
        let shifts = self.shifts;
        self.refilter(graph, root);
        // Quitar una fila no es cambiar de sitio: la lista no vuelve a entrar animada.
        self.shifts = shifts;
    }

    /// Una nota se acaba de guardar: sube la primera sin volver a recorrer la bóveda.
    pub(super) fn touched(&mut self, root: &Path, path: &Path, graph: Option<&Graph>) {
        let Some(rows) = self.rows.as_mut() else {
            return;
        };
        if path.extension().is_none_or(|x| x != "md") || !path.starts_with(root) {
            return;
        }
        let known = rows.iter().position(|r| &*r.path == path);
        let fresh = known.is_none();
        let row = match known {
            Some(i) => rows.remove(i),
            None => Row {
                path: path.into(),
                modified: 0,
                kind: if path
                    .strip_prefix(root)
                    .is_ok_and(|rest| !rest.starts_with(crate::journal::TEMPLATES_DIR[0]))
                {
                    Kind::Note
                } else {
                    Kind::Template
                },
            },
        };
        let row = Row {
            modified: now(),
            ..row
        };
        if let Some(wide) = self.wide.as_mut().filter(|_| row.kind == Kind::Note) {
            wide.retain(|r| *r.path != *path);
            wide.insert(
                0,
                Row {
                    path: path.into(),
                    ..row
                },
            );
        }
        rows.insert(0, row);
        if fresh {
            self.recount(None, root);
        }
        self.refilter(graph, root);
    }
}

impl Workspace {
    /// Pone al día el índice de notas y la lista de bóvedas, si la vista avanzada está puesta.
    pub(super) fn survey_notes(&mut self, cx: &mut Context<Self>) {
        if !theme::advanced(cx) {
            return;
        }
        let state = &mut self.advanced;
        if state.scanning {
            state.again = true;
            return;
        }
        state.scanning = true;
        if state.search.is_none() {
            let field = cx.new(|cx| {
                let mut field = input::new(cx);
                field.placeholder = "Buscar una hoja".into();
                field.bare = true;
                field
            });
            cx.observe(&field, |v, _, cx| v.search_list(cx)).detach();
            state.search = Some(field);
        }
        let epoch = state.epoch;
        let root = self.vault.path.clone();
        let everywhere = state.place == Place::Everywhere;
        let job = cx.background_executor().spawn(async move {
            let vaults = storage::registry().and_then(|file| storage::load(&file));
            let wide = everywhere.then(|| {
                let mut roots = vec![root.clone()];
                roots.extend(vaults.iter().flatten().map(|v| v.path.clone()));
                survey_all(&roots)
            });
            let mut dirs = Vec::new();
            let rows = survey_with(&root, &mut dirs);
            let by_date = storage::setting(shelf::BY_DATE).and_then(|v| v.as_bool());
            (rows, dirs, by_date, wide, vaults)
        });
        cx.spawn(async move |this, cx| {
            let (rows, mut dirs, by_date, wide, vaults) = job.await;
            this.update(cx, |view, cx| {
                let state = &mut view.advanced;
                if state.epoch != epoch {
                    return;
                }
                state.scanning = false;
                let gone = &view.explorer.leaving;
                let stays = |row: &Row| !gone.iter().any(|p| row.path.starts_with(p));
                dirs.retain(|dir| !gone.iter().any(|p| dir.starts_with(p)));
                let (mut rows, mut wide) = (rows, wide);
                rows.retain(stays);
                if let Some(wide) = &mut wide {
                    wide.retain(stays);
                }
                // La preferencia manda al empezar; después, lo que se pulse en la lista.
                if state.rows.is_none() {
                    state.by_date = by_date.unwrap_or(false);
                }
                state.rows = Some(rows);
                state.recount(Some(dirs), &view.vault.path);
                // Si entretanto se pidió o se dejó de ver todas las ramas, manda lo de ahora.
                state.wide = wide.filter(|_| state.place == Place::Everywhere);
                state.again |= state.place == Place::Everywhere && state.wide.is_none();
                if let Ok(vaults) = vaults {
                    state.vaults = Some(vaults);
                }
                state.refilter(view.links.graph().map(|g| &**g), &view.vault.path);
                if std::mem::take(&mut state.again) {
                    view.survey_notes(cx);
                }
                view.read_trash(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Mueve una hoja soltada desde la lista a una carpeta de la rama.
    pub(super) fn move_listed(
        &mut self,
        path: &Path,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = path.file_name() else {
            return;
        };
        if !note_drag::moves(path, folder)
            || !path.starts_with(&self.vault.path)
            || !folder.starts_with(&self.vault.path)
            || self.explorer.busy
        {
            return;
        }
        self.explorer.error = None;
        let dest = folder.join(name);
        self.navigate(
            Navigation::Change(path.to_owned(), Some(dest), false),
            window,
            cx,
        );
    }

    /// Las filas de la lista de la vista avanzada, en el orden en que se ven, y si cada una es
    /// una carpeta.
    pub(super) fn listed_rows(&self) -> Vec<(PathBuf, bool)> {
        let state = &self.advanced;
        let rows = state.listed().unwrap_or_default();
        state
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Head { dir, .. } => Some((dir.clone(), true)),
                Item::Note { at, .. } => Some((rows.get(*at as usize)?.path.to_path_buf(), false)),
                Item::Loose(_) => None,
            })
            .collect()
    }

    /// Quita los filtros de estado y etiqueta sin repintar.
    pub(super) fn show_filter(&mut self, filter: Filter) {
        self.advanced.filter = filter;
        let graph = self.links.graph().map(|g| &**g);
        self.advanced.refilter(graph, &self.vault.path);
    }

    pub(super) fn show_place(&mut self, place: Place, cx: &mut Context<Self>) {
        let state = &mut self.advanced;
        if state.place != place {
            let everywhere = place == Place::Everywhere;
            state.place = place;
            // El índice de todas las ramas solo ocupa memoria mientras se mira. Los estados
            // y las etiquetas solo se conocen de la rama abierta.
            state.wide = None;
            if everywhere {
                state.filter = Filter::default();
            }
            state.refilter(self.links.graph().map(|g| &**g), &self.vault.path);
            state.to_top();
            if everywhere {
                self.survey_notes(cx);
            }
        }
        cx.notify();
    }

    /// Abre una hoja de la lista. Si es de otra rama, cambia a ella primero.
    pub(super) fn open_listed(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let other = (!path.starts_with(&self.vault.path)
            || self.advanced.place == Place::Everywhere)
            .then(|| self.advanced.vault_of(&path))
            .flatten()
            .filter(|v| v.path != self.vault.path)
            .map(|v| v.path.clone());
        match other {
            Some(root) => {
                self.switch(root, w, cx);
                // Si no se puede cambiar ahora, `switch` ya dijo por qué.
                if self.explorer.busy {
                    self.advanced.after = Some(path);
                }
            }
            None => self.navigate(Navigation::Open(path), w, cx),
        }
    }

    /// Si esta hoja de la lista es de la rama abierta: solo esas se mueven o se borran.
    pub(super) fn listed_here(&self, path: &Path) -> bool {
        path.starts_with(&self.vault.path)
    }

    /// Cambia el filtro de la lista. Pulsar el que ya está puesto lo quita.
    fn filter_notes(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let state = &mut self.advanced;
        if state.filter != filter {
            if state.place == Place::Everywhere && filter.any() {
                state.place = Place::All;
                state.wide = None;
            }
            state.filter = filter;
            state.refilter(self.links.graph().map(|g| &**g), &self.vault.path);
            state.to_top();
        }
        cx.notify();
    }

    fn toggle_status_filter(&mut self, status: Status, cx: &mut Context<Self>) {
        let mut filter = self.advanced.filter.clone();
        filter.status = (filter.status != Some(status)).then_some(status);
        self.filter_notes(filter, cx);
    }

    /// Las etiquetas de la barra filtran la lista en la vista avanzada.
    pub(super) fn toggle_tag_filter(&mut self, tag: &str, cx: &mut Context<Self>) {
        let mut filter = self.advanced.filter.clone();
        filter.tag = (filter.tag.as_deref() != Some(tag)).then(|| tag.to_owned());
        self.filter_notes(filter, cx);
    }

    pub(super) fn tag_filtered(&self, tag: &str) -> bool {
        self.advanced.filter.tag.as_deref() == Some(tag)
    }

    /// Cambia el estado de la nota de una pestaña. Va al texto del editor, que lo guarda como
    /// cualquier otro cambio y se puede deshacer.
    fn set_note_status(
        &mut self,
        tab: usize,
        status: Option<Status>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.advanced.status_menu = None;
        let editor = self
            .panes
            .tabs()
            .find(|t| t.id == tab)
            .and_then(|t| t.editor.clone());
        if let Some(editor) = editor {
            editor.update(cx, |editor, cx| {
                if let Ok(text) = crate::status::set(&editor.content, status) {
                    editor.rewrite(text, w, cx);
                }
            });
        }
        cx.notify();
    }

    /// El estado de la nota bajo su título, en la vista avanzada: un botón que abre los cuatro.
    pub(super) fn status_pill(&self, tab: usize, text: &str, cx: &Context<Self>) -> Option<Div> {
        if !theme::advanced(cx) {
            return None;
        }
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let status = crate::status::of(text);
        let open = self.advanced.status_menu == Some(tab);
        let pill = div()
            .id("note-status")
            .role(Role::Button)
            .aria_label(match status {
                Some(status) => format!("Estado: {}. Cambiarlo", status.label()),
                None => "Poner estado".to_owned(),
            })
            .aria_expanded(open)
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(28.))
            .pl(px(8.))
            .pr(px(6.))
            .rounded(t.round(6.))
            .cursor_pointer()
            .text_size(px(13.))
            .hover(|s| s.bg(t.hover))
            .map(|d| match status {
                Some(status) => d
                    .border_1()
                    .border_color(t.line)
                    .child(ui::icon(status.icon(), 15., status.color(dark)))
                    .child(status.label()),
                None => d
                    .text_color(t.muted)
                    .child(ui::icon("status-active", 15., t.faint))
                    .child("Poner estado"),
            })
            .child(ui::icon("chevron-down", 12., t.faint))
            .on_click(cx.listener(move |v, _, _, cx| {
                let menu = &mut v.advanced.status_menu;
                *menu = if *menu == Some(tab) { None } else { Some(tab) };
                cx.notify();
            }));
        let menu = open.then(|| {
            let mut card = ui::menu(t)
                .id("status-menu")
                .role(Role::Menu)
                .aria_label("Estado de la hoja")
                .w(px(200.))
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                    v.advanced.status_menu = None;
                    cx.notify();
                }));
            for each in Status::ALL {
                card = card.child(
                    ui::tinted_menu_item(
                        each.icon(),
                        each.icon(),
                        each.color(dark),
                        each.label(),
                        t,
                    )
                    .aria_toggled((status == Some(each)).into())
                    .when(status == Some(each), |d| {
                        d.child(ui::icon("check", 13., t.accent_text))
                    })
                    .on_click(
                        cx.listener(move |v, _, w, cx| v.set_note_status(tab, Some(each), w, cx)),
                    ),
                );
            }
            if status.is_some() {
                card = card.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
                    ui::menu_item("status-none", "close", "Quitar el estado", t).on_click(
                        cx.listener(move |v, _, w, cx| v.set_note_status(tab, None, w, cx)),
                    ),
                );
            }
            // Encima de las propiedades y de los paneles de la cabecera (icono, portada), que
            // van en la capa 2.
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .offset(point(px(0.), px(32.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(card),
            )
            .priority(MENU_LAYER)
        });
        Some(
            div()
                .relative()
                .flex()
                .ml(px(-8.))
                .mb(px(8.))
                .child(pill)
                .children(menu),
        )
    }

    /// Los estados, con cuántas hojas hay en cada uno.
    fn status_rows(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let graph = self.links.graph().map(|g| &**g);
        let counts = self.advanced.status_counts(graph, self.links.rev());
        Status::ALL
            .into_iter()
            .map(|status| {
                let on = self.advanced.filter.status == Some(status);
                let count = counts[status as usize];
                let color = status.color(dark);
                div()
                    .id(SharedString::from(status.icon()))
                    .role(Role::Button)
                    .aria_label(format!("{}, {count} hojas", status.label()))
                    .aria_selected(on)
                    .flex_none()
                    .h(px(30.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .child(motion::glow("status-on", color.opacity(0.16), 6., on))
                    .child(motion::hover(t.hover, 6.))
                    .child(ui::icon(status.icon(), 15., color))
                    .child(div().flex_1().min_w_0().truncate().child(status.label()))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(if on { color } else { t.faint })
                            .child(count.to_string()),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle_status_filter(status, cx)))
                    .into_any_element()
            })
            .collect()
    }

    /// Cabecera de la barra lateral avanzada: la búsqueda y las memorias, sin selector de
    /// bóveda, porque están todas debajo.
    pub(super) fn advanced_header(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let fold = ui::icon_button(
            "hide-sidebar",
            "sidebar",
            "Ocultar la barra lateral",
            Some(ui::keys("\\")),
            t,
        )
        .on_click(cx.listener(|v, _, w, cx| v.run(palette::Command::Sidebar, w, cx)));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                ui::drag_region(div())
                    .h(px(ui::BAR))
                    .flex()
                    .items_center()
                    .justify_end()
                    .px(px(8.))
                    .child(fold),
            )
            .child(self.search_button(cx))
            .child(self.memory_row(cx))
            .pb(px(8.))
    }

    /// El cuerpo de la barra lateral avanzada: los accesos de arriba y, debajo, cada sección
    /// en su tarjeta de color.
    pub(super) fn advanced_nav(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        let state = &self.advanced;
        let count_of = |fits: fn(Kind) -> bool| {
            state
                .rows
                .as_deref()
                .map(|rows| rows.iter().filter(|r| fits(r.kind)).count())
        };
        let count = |n: Option<usize>| n.map(|n| n.to_string()).unwrap_or_default();
        let vaults = state.vaults.as_deref().unwrap_or_default();
        let branches =
            vaults.len() + usize::from(!vaults.iter().any(|v| v.path == self.vault.path));
        let branch_head = Head::count(branches).action(
            ui::icon_button("add-vault", "plus", "Añadir o crear una rama", None, t)
                .on_click(cx.listener(|v, _, w, cx| v.manage(w, cx))),
        );
        div()
            .id("advanced-nav")
            .track_scroll(&state.nav)
            .role(Role::Group)
            .aria_label("Ramas y carpetas")
            .overflow_y_scroll()
            .min_h_0()
            .flex_1()
            .px(px(8.))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(
                self.nav_item(
                    "all-notes",
                    "note",
                    "Todas las hojas",
                    count(count_of(Kind::listed)),
                    0.,
                    cx,
                )
                .when(state.place == Place::All, |d| d.bg(t.accent_soft))
                .on_click(cx.listener(|v, _, _, cx| v.show_place(Place::All, cx)))
                // Soltar aquí una hoja la lleva a la raíz de la rama.
                .drag_over::<note_drag::ListDrag>(move |s, _, _, _| {
                    s.bg(t.accent_soft).text_color(t.accent_text)
                })
                .on_drop(cx.listener(|v, drag: &note_drag::ListDrag, w, cx| {
                    let root = v.vault.path.clone();
                    v.move_listed(&drag.0, &root, w, cx)
                })),
            )
            .children((branches > 1).then(|| {
                self.nav_item(
                    "every-note",
                    "vault",
                    "Hojas de todas las ramas",
                    count(state.wide.as_deref().map(<[Row]>::len)),
                    0.,
                    cx,
                )
                .when(state.place == Place::Everywhere, |d| d.bg(t.accent_soft))
                .on_click(cx.listener(|v, _, _, cx| v.show_place(Place::Everywhere, cx)))
            }))
            .child(
                self.nav_item(
                    "templates",
                    "copy",
                    "Plantillas",
                    count(count_of(|kind| kind == Kind::Template)),
                    0.,
                    cx,
                )
                .when(state.place == Place::Templates, |d| d.bg(t.accent_soft))
                .on_click(cx.listener(|v, _, _, cx| v.show_place(Place::Templates, cx))),
            )
            .child(self.section_card(Section::Branches, branch_head, || self.branch_rows(cx), cx))
            .child(self.section_card(Section::Status, Head::bare(), || self.status_rows(cx), cx))
            .children(self.bookmark_rows(cx).map(|rows| {
                let head = Head::count(rows.len());
                self.section_card(Section::Bookmarks, head, || rows, cx)
            }))
            .children(self.tag_tree().filter(|tree| !tree.is_empty()).map(|tree| {
                self.section_card(
                    Section::Tags,
                    Head::count(tree.len()),
                    || {
                        let mut rows = Vec::new();
                        self.tag_rows(&tree, 0, &mut rows, cx);
                        rows.into_iter()
                            .map(IntoElement::into_any_element)
                            .collect()
                    },
                    cx,
                )
            }))
            .child(self.canvas_card(cx))
            .child(self.agents_card(cx))
            .children(self.plugin_sections(cx))
    }

    /// Las ramas registradas y, bajo la abierta, sus carpetas.
    fn branch_rows(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = theme::of(cx);
        let state = &self.advanced;
        let hue = t.muted;
        let mut rows = Vec::new();
        let vaults = state.vaults.as_deref().unwrap_or_default();
        let active_known = vaults.iter().any(|v| v.path == self.vault.path);
        let current = (!active_known).then_some(&self.vault);
        for (i, vault) in vaults.iter().chain(current).enumerate() {
            let active = vault.path == self.vault.path;
            let path = vault.path.clone();
            let menu_path = vault.path.clone();
            let menu_key = vault.path.clone();
            // La fila y su botón «…» son hermanos: un botón dentro de otro no se puede pulsar
            // por separado con un lector de pantalla.
            let mut main = div()
                .id(("vault", i))
                .role(Role::Button)
                .aria_label(vault.name())
                .aria_selected(active)
                .flex_1()
                .min_w_0()
                .h_full()
                .pl(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .child(match vault.icon.clone() {
                    Some(icon) => div()
                        .w(px(16.))
                        .flex()
                        .justify_center()
                        .text_size(px(14.))
                        .child(icon)
                        .into_any_element(),
                    None => ui::icon("vault", 16., hue).into_any_element(),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(active, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(vault.name()),
                );
            main = if active {
                // Soltar aquí una carpeta la saca de la suya.
                let root = self.vault.path.clone();
                self.takes_drops(main, &root, cx)
                    .on_click(cx.listener(|v, _, _, cx| v.show_place(Place::All, cx)))
            } else {
                main.on_click(cx.listener(move |v, _, w, cx| v.switch(path.clone(), w, cx)))
            };
            rows.push(
                // Con id propio, para que el resplandor de cada rama guarde su propio estado.
                div()
                    .id(("vault-row", i))
                    .flex_none()
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .rounded(t.round(6.))
                    .child(motion::glow("branch-on", t.accent_soft, 6., active))
                    .child(motion::hover(t.hover, 6.))
                    .child(main)
                    .child(
                        ui::icon_button(("vault-more", i), "more", "Nombre e icono", None, t)
                            .on_click(
                                cx.listener(move |v, _, w, cx| {
                                    v.open_look(menu_key.clone(), w, cx)
                                }),
                            ),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, _, w, cx| {
                            cx.stop_propagation();
                            v.open_look(menu_path.clone(), w, cx);
                        }),
                    )
                    .into_any_element(),
            );
            if active {
                // Las carpetas de la rama abierta, con sus subcarpetas, para acotar la lista.
                rows.extend(self.folder_rows(cx));
            }
        }
        rows
    }

    /// Los canvas de la rama, los más recientes primero; «Ver todos» los pone en la lista.
    fn canvas_card(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let hue = t.muted;
        let boards: Vec<&Row> = self
            .advanced
            .rows
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter(|r| r.kind == Kind::Canvas)
            .collect();
        let head = Head::count(boards.len()).action(
            ui::icon_button("new-board", "plus", "Nuevo canvas", None, t).on_click(cx.listener(
                |v, _, w, cx| {
                    let dir = v.new_note_dir();
                    v.new_canvas(dir, w, cx)
                },
            )),
        );
        self.section_card(
            Section::Canvas,
            head,
            || {
                let now = now();
                let mut rows: Vec<AnyElement> = Vec::new();
                if self.advanced.rows.is_none() {
                    rows.push(self.section_note("Leyendo…", cx));
                } else if boards.is_empty() {
                    rows.push(self.section_note("Aún no hay canvas. Crea uno con el +.", cx));
                }
                for (i, board) in boards.iter().take(6).enumerate() {
                    let path = board.path.to_path_buf();
                    let active = self.panes.items[&self.panes.active].tab().shown() == Some(&*path);
                    rows.push(
                        div()
                            .id(("board", i))
                            .role(Role::Button)
                            .aria_label(format!("Canvas {}", note_drag::name(&path)))
                            .flex_none()
                            .h(px(30.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded(t.round(6.))
                            .cursor_pointer()
                            .child(motion::glow("board-on", t.accent_soft, 6., active))
                            .child(motion::hover(t.hover, 6.))
                            .child(ui::icon("canvas", 15., hue))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(note_drag::name(&path)),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.5))
                                    .text_color(t.faint)
                                    .child(ago(now, board.modified)),
                            )
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.navigate(Navigation::Open(path.clone()), w, cx)
                            }))
                            .into_any_element(),
                    );
                }
                if boards.len() > 6 || self.advanced.place == Place::Canvases {
                    let on = self.advanced.place == Place::Canvases;
                    rows.push(
                        self.nav_item(
                            "all-boards",
                            "list",
                            format!("Ver todos ({})", boards.len()),
                            String::new(),
                            0.,
                            cx,
                        )
                        .when(on, |d| d.bg(t.accent_soft))
                        .on_click(cx.listener(|v, _, _, cx| v.show_place(Place::Canvases, cx)))
                        .into_any_element(),
                    );
                }
                rows
            },
            cx,
        )
    }

    /// Una línea de aviso dentro de una sección («Leyendo…», «Aún no hay…»).
    pub(super) fn section_note(&self, text: &'static str, cx: &Context<Self>) -> AnyElement {
        let t = theme::of(cx);
        div()
            .px(px(8.))
            .py(px(5.))
            .text_size(px(12.))
            .line_height(px(17.))
            .text_color(t.faint)
            .child(text)
            .into_any_element()
    }

    fn nav_item(
        &self,
        id: impl Into<ElementId>,
        icon: &'static str,
        name: impl Into<SharedString>,
        count: String,
        indent: f32,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t = theme::of(cx);
        let name = name.into();
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name.clone())
            .flex_none()
            .h(px(30.))
            .pl(px(8. + indent))
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(t.round(6.))
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .child(ui::icon(icon, 15., t.muted))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(div().text_size(px(12.)).text_color(t.faint).child(count))
    }

    /// La columna con la lista de notas.
    pub(super) fn note_list(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let state = &self.advanced;
        let title: SharedString = match &state.place {
            Place::All => "Todas las hojas".into(),
            Place::Everywhere => "Todas las ramas".into(),
            Place::Templates => "Plantillas".into(),
            Place::Canvases => "Canvas".into(),
            Place::Folder(dir) => label(dir).into(),
        };
        let new = div()
            .flex()
            .flex_none()
            .h(px(28.))
            .rounded(t.round(7.))
            .border_1()
            .border_color(t.line_strong)
            .child(
                div()
                    .id("list-new")
                    .role(Role::Button)
                    .aria_label("Nueva hoja")
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .child(ui::icon("plus", 13., t.text))
                    .child("Nueva")
                    .on_click(cx.listener(|v, _, w, cx| {
                        let dir = v.new_note_dir();
                        v.start_create(v.panes.active, dir, false, w, cx)
                    })),
            )
            .child(
                div()
                    .id("list-template")
                    .role(Role::Button)
                    .aria_label("Nueva hoja desde plantilla")
                    .aria_expanded(self.advanced.new_menu.is_some())
                    .tooltip(ui::hint("Nueva hoja desde plantilla", None))
                    .flex()
                    .items_center()
                    .px(px(5.))
                    .border_l_1()
                    .border_color(t.line_strong)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .child(ui::icon("chevron-down", 13., t.muted))
                    .on_click(cx.listener(|v, _, _, cx| v.toggle_new_menu(cx))),
            )
            .children(self.new_menu(cx));
        let head = div()
            .flex_none()
            .h(px(ui::BAR + 4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(14.))
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .when(state.listed().is_some(), |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .text_color(t.faint)
                        .child(state.shown.len().to_string()),
                )
            })
            .child(div().flex_1())
            .child(new);
        let chips = state
            .filter
            .any()
            .then(|| motion::enter(("chips", state.shifts), self.filter_chips(cx)));
        let count = state.shown.len();
        let body = if state.listed().is_none() {
            div()
                .flex_1()
                .p(px(16.))
                .text_color(t.muted)
                .child(motion::pulse(
                    "list-loading",
                    div().child("Leyendo las hojas…"),
                ))
                .into_any_element()
        } else if count == 0 {
            div()
                .flex_1()
                .p(px(16.))
                .text_color(t.muted)
                .line_height(px(20.))
                .child(match state.place {
                    _ if !state.query.is_empty() => "Ninguna hoja con ese nombre aquí.",
                    _ if state.filter.any() => "Ninguna hoja cumple el filtro.",
                    Place::Canvases => "Aún no hay canvas. Crea uno con el + de la sección Canvas.",
                    Place::Templates => {
                        "Aún no hay plantillas. Crea una desde la flecha de \
                         «Nueva»: «Nueva plantilla…»."
                    }
                    _ => "Aquí no hay hojas todavía.",
                })
                .into_any_element()
        } else {
            gpui::list(
                state.list.0.clone(),
                cx.processor(|view, i: usize, _, cx| {
                    let row = match view.advanced.items.get(i).cloned() {
                        Some(Item::Head {
                            dir,
                            depth,
                            count,
                            open,
                        }) => Some(view.group_head(i, &dir, depth, count, open, cx)),
                        Some(Item::Loose(count)) => Some(view.loose_head(count, cx)),
                        Some(Item::Note { at, depth }) => view.list_row(i, at, depth, now(), cx),
                        None => None,
                    };
                    view.ask_previews(cx);
                    row.unwrap_or_else(|| div().id(("none", i)))
                        .into_any_element()
                }),
            )
            .size_full()
            .into_any_element()
        };
        // Cada cambio de sitio o de filtro estrena la lista con una entrada breve.
        let body = motion::rise(
            ("list-body", state.shifts),
            190,
            8.,
            div().flex_1().min_h_0().flex().flex_col().child(body),
        );
        div()
            .flex_none()
            .w(px(LIST))
            .h_full()
            .flex()
            .flex_col()
            .bg(t.canvas)
            .border_r_1()
            .border_color(t.line)
            .child(head)
            .children(self.list_tools(cx))
            .children(chips)
            .child(body)
    }

    /// Dónde va una nota nueva desde la lista: a la carpeta que se está viendo, o a la raíz.
    pub(super) fn new_note_dir(&self) -> PathBuf {
        match &self.advanced.place {
            Place::Folder(dir) => dir.clone(),
            _ => self.vault.path.clone(),
        }
    }

    /// Abre o cierra el menú de «Nueva». Las plantillas se leen al abrirlo (una carpeta
    /// pequeña) y se sueltan al cerrarlo.
    fn toggle_new_menu(&mut self, cx: &mut Context<Self>) {
        let menu = &mut self.advanced.new_menu;
        *menu = match menu {
            Some(_) => None,
            None => Some(crate::journal::templates(
                &self.vault.path,
                &crate::journal::Kit::current(),
            )),
        };
        cx.notify();
    }

    /// El menú de «Nueva ▾»: una nota vacía, una desde cada plantilla, o una plantilla nueva.
    fn new_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let templates = self.advanced.new_menu.as_ref()?;
        let t = theme::of(cx);
        let close = |v: &mut Self| v.advanced.new_menu = None;
        let mut card = ui::menu(t)
            .id("new-menu")
            .role(Role::Menu)
            .aria_label("Nueva hoja")
            .w(px(240.))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(move |v, _, _, cx| {
                close(v);
                cx.notify();
            }))
            .child(
                ui::menu_item("new-empty", "note", "Hoja vacía", t).on_click(cx.listener(
                    move |v, _, w, cx| {
                        close(v);
                        let dir = v.new_note_dir();
                        v.start_create(v.panes.active, dir, false, w, cx);
                    },
                )),
            )
            .child(div().h(px(1.)).my(px(4.)).bg(t.line))
            .child(
                div()
                    .px(px(9.))
                    .py(px(4.))
                    .text_size(px(11.5))
                    .text_color(t.faint)
                    .child("Desde una plantilla"),
            );
        if templates.is_empty() {
            card = card.child(
                div()
                    .px(px(9.))
                    .pb(px(6.))
                    .text_size(px(12.5))
                    .text_color(t.muted)
                    .child("Aún no hay ninguna."),
            );
        }
        for (i, template) in templates.iter().enumerate() {
            let path = template.path.clone();
            card = card.child(
                ui::menu_item(("new-from", i), "copy", template.name.clone(), t).on_click(
                    cx.listener(move |v, _, w, cx| {
                        close(v);
                        let dir = v.new_note_dir();
                        v.create_from(dir, path.clone(), w, cx);
                    }),
                ),
            );
        }
        card = card
            .child(div().h(px(1.)).my(px(4.)).bg(t.line))
            .child(
                ui::menu_item("new-template", "note-plus", "Nueva plantilla…", t).on_click(
                    cx.listener(move |v, _, w, cx| {
                        close(v);
                        v.run(palette::Command::NewTemplate, w, cx);
                    }),
                ),
            )
            .child(
                ui::menu_item("see-templates", "folder", "Ver las plantillas", t).on_click(
                    cx.listener(move |v, _, _, cx| {
                        close(v);
                        v.show_place(Place::Templates, cx);
                    }),
                ),
            );
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(30.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(card),
            )
            .priority(MENU_LAYER),
        )
    }

    /// Los filtros puestos, encima de la lista, cada uno con su aspa para quitarlo.
    fn filter_chips(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let filter = &self.advanced.filter;
        let chip = |id: &'static str, label: String, icon: Option<(&'static str, Hsla)>| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(format!("Quitar el filtro {label}"))
                .tooltip(ui::hint("Quitar el filtro", None))
                .flex()
                .items_center()
                .gap(px(5.))
                .h(px(24.))
                .pl(px(8.))
                .pr(px(6.))
                .rounded(t.round(12.))
                .bg(t.hover)
                .text_size(px(12.))
                .cursor_pointer()
                .hover(|s| s.bg(t.line_strong))
                .children(icon.map(|(name, color)| ui::icon(name, 13., color)))
                .child(div().max_w(px(150.)).truncate().child(label))
                .child(ui::icon("close", 11., t.muted))
        };
        let mut row = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .px(px(14.))
            .py(px(8.))
            .border_b_1()
            .border_color(t.line);
        if let Some(status) = filter.status {
            row = row.child(
                chip(
                    "chip-status",
                    status.label().to_owned(),
                    Some((status.icon(), status.color(theme::dark(cx)))),
                )
                .on_click(cx.listener(move |v, _, _, cx| v.toggle_status_filter(status, cx))),
            );
        }
        if let Some(tag) = filter.tag.clone() {
            row = row.child(
                chip("chip-tag", format!("#{tag}"), None)
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle_tag_filter(&tag, cx))),
            );
        }
        row
    }

    fn list_row(
        &self,
        i: usize,
        at: u32,
        depth: usize,
        now: u64,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let state = &self.advanced;
        let row = state.listed()?.get(at as usize)?;
        let path = row.path.to_path_buf();
        let active = self.panes.items[&self.panes.active].tab().shown() == Some(&*row.path);
        let here = self.listed_here(&row.path);
        let folder = if state.place == Place::Everywhere {
            state.vault_of(&row.path).map_or_else(String::new, |vault| {
                let mut parts = crumbs(&vault.path, &row.path);
                parts.insert(0, vault.name());
                parts.join(" / ")
            })
        } else if state.grouped() {
            // Ya está debajo de la cabecera de su carpeta.
            String::new()
        } else {
            crumbs(&self.vault.path, &row.path).join(" / ")
        };
        let menu_path = path.clone();
        let open = path.clone();
        let board = row.kind == Kind::Canvas;
        let known = self
            .links
            .graph()
            .zip(crate::links::id(&self.vault.path, &path));
        let status = known.as_ref().and_then(|(graph, id)| graph.status_of(id));
        let emoji = known
            .as_ref()
            .and_then(|(graph, id)| graph.names.icon(id).cloned());
        let (done, total) = known
            .as_ref()
            .map_or((0, 0), |(graph, id)| graph.tasks_of(id));
        // Dos etiquetas como mucho; el resto, en «+N».
        let (tags, more) = known.as_ref().map_or((Vec::new(), 0), |(graph, id)| {
            let all = graph.tags_of(id);
            let shown: Vec<SharedString> =
                all.iter().take(2).map(|t| format!("#{t}").into()).collect();
            (shown, all.len().saturating_sub(2))
        });
        let table = row.kind == Kind::Base;
        let preview = if board {
            Some(SharedString::from("Canvas"))
        } else if table {
            Some(SharedString::from("Base"))
        } else {
            self.preview_of(row)
        };
        let name = if board || table {
            note_drag::name(&path)
        } else {
            self.shown_name(&path)
        };
        let canvas_hue = t.accent_text;
        // El distintivo: el emoji de la hoja, o el icono de su estado, o una hoja sin más.
        let badge =
            div()
                .flex_none()
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.round(8.))
                .map(|d| match (&emoji, status, board) {
                    (_, _, true) => d
                        .bg(canvas_hue.opacity(0.14))
                        .child(ui::icon("canvas", 15., canvas_hue)),
                    (Some(emoji), _, _) => d.bg(t.hover).text_size(px(16.)).child(emoji.clone()),
                    _ if table => d
                        .bg(canvas_hue.opacity(0.14))
                        .child(ui::icon("table", 15., canvas_hue)),
                    (None, Some(status), _) => d
                        .bg(status.color(dark).opacity(0.14))
                        .child(ui::icon(status.icon(), 15., status.color(dark))),
                    (None, None, _) => d.bg(t.hover).child(ui::icon("note", 15., t.faint)),
                });
        let chip = |text: SharedString| {
            div()
                .flex_none()
                .max_w(px(96.))
                .truncate()
                .px(px(6.))
                .h(px(18.))
                .flex()
                .items_center()
                .rounded(t.round(9.))
                .bg(t.hover)
                .text_color(t.muted)
                .child(text)
        };
        let tasks = (total > 0).then(|| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(ring(("ring", i), done, total, cx))
                .child(format!("{done}/{total}"))
        });
        let status_label = status.map(|status| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(4.))
                .text_color(status.color(dark))
                .child(div().size(px(6.)).rounded_full().bg(status.color(dark)))
                .child(status.label())
        });
        Some(
            div()
                .id(("note-row", i))
                .role(Role::Button)
                .aria_label(name.clone())
                .aria_selected(active)
                .relative()
                .w_full()
                .h(px(ROW))
                .pl(px(12. + 14. * depth as f32))
                .pr(px(12.))
                .flex()
                .items_center()
                .gap(px(10.))
                .border_b_1()
                .border_color(t.line)
                .cursor_pointer()
                .when(active, |d| d.bg(t.accent_soft))
                .when(!active, |d| d.child(motion::hover(t.hover, 0.)))
                // La fila elegida con el teclado lleva un borde, como un botón enfocado.
                .when(
                    self.keys.lit == super::keyboard::Region::List
                        && self.keys.cursor.as_deref() == Some(&*row.path),
                    |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset(px(3.))
                                .rounded(t.round(8.))
                                .border_2()
                                .border_color(t.text),
                        )
                    },
                )
                .when(active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(10.))
                            .bottom(px(10.))
                            .w(px(3.))
                            .rounded_r(px(2.))
                            .bg(t.accent),
                    )
                })
                .children(self.flash(&row.path, None, cx))
                .child(div().self_start().pt(px(11.)).child(badge))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(name),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .text_size(px(11.5))
                                        .text_color(t.faint)
                                        .child(ago(now, row.modified)),
                                ),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.5))
                                .text_color(t.muted)
                                .child(preview.unwrap_or_else(|| " ".into())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(11.))
                                .text_color(t.faint)
                                .whitespace_nowrap()
                                .children(status_label)
                                .children(tasks)
                                .children(tags.into_iter().map(chip))
                                .when(more > 0, |d| d.child(format!("+{more}")))
                                .when(!folder.is_empty() && state.place != Place::Templates, |d| {
                                    d.child(
                                        div()
                                            .ml_auto()
                                            .pl(px(4.))
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.))
                                            .child(ui::icon("folder", 11., t.faint))
                                            .child(div().min_w_0().truncate().child(folder)),
                                    )
                                }),
                        ),
                )
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |v, _, w, cx| v.open_listed(open.clone(), w, cx)))
                // Arrastrada fuera de la ventana, la hoja llega a otra app: a un agente, por
                // ejemplo, que recibe su archivo.
                .on_drag(note_drag::ListDrag(path.clone()), |drag, offset, _, cx| {
                    let name = note_drag::name(&drag.0);
                    let icon = match canvases::is_canvas(&drag.0) {
                        true => "canvas",
                        false => "note",
                    };
                    cx.new(|_| note_drag::Leaving::new(name, offset, icon))
                })
                .external_drag_payload(|drag: &note_drag::ListDrag, _, _| {
                    note_drag::outbound(std::slice::from_ref(&drag.0))
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                        if here {
                            v.show_context(menu_path.clone(), false, e.position, w, cx);
                        }
                        cx.stop_propagation();
                    }),
                ),
        )
    }

    /// El principio de una hoja, si ya se leyó. Si no, se apunta para leerlo en segundo plano.
    fn preview_of(&self, row: &Row) -> Option<SharedString> {
        let previews = self.advanced.previews.borrow();
        match previews.get(&row.path) {
            Some((at, text)) if *at == row.modified => Some(text.clone()),
            stale => {
                let old = stale.map(|(_, text)| text.clone());
                drop(previews);
                self.advanced.missing.borrow_mut().push(row.path.clone());
                old
            }
        }
    }

    /// Pide de una vez, al acabar el cuadro, los principios que falten.
    fn ask_previews(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.advanced;
        if state.reading || state.asked || state.missing.borrow().is_empty() {
            return;
        }
        state.asked = true;
        let view = cx.weak_entity();
        cx.defer(move |cx| {
            view.update(cx, |view, cx| {
                view.advanced.asked = false;
                view.read_previews(cx);
            })
            .ok();
        });
    }

    /// Lee el principio de las hojas que la lista pidió y no tenía.
    fn read_previews(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.advanced;
        if state.reading {
            return;
        }
        let wanted: Vec<Box<Path>> = std::mem::take(&mut *state.missing.borrow_mut());
        if wanted.is_empty() {
            return;
        }
        state.reading = true;
        let epoch = state.epoch;
        let modified: HashMap<Box<Path>, u64> = state
            .listed()
            .unwrap_or_default()
            .iter()
            .filter(|r| wanted.contains(&r.path))
            .map(|r| (r.path.clone(), r.modified))
            .collect();
        let job = cx.background_executor().spawn(async move {
            wanted
                .into_iter()
                .map(|path| {
                    let text: SharedString = read_start(&path)
                        .map(|t| excerpt(&t))
                        .unwrap_or_default()
                        .into();
                    let at = modified.get(&path).copied().unwrap_or(0);
                    (path, (at, text))
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let found = job.await;
            this.update(cx, |view, cx| {
                let state = &mut view.advanced;
                state.reading = false;
                if state.epoch != epoch {
                    return;
                }
                let mut previews = state.previews.borrow_mut();
                // Solo las de la pantalla y unas pocas más: el resto se vuelve a leer si hace
                // falta.
                if previews.len() + found.len() > MAX_PREVIEWS {
                    previews.clear();
                }
                previews.extend(found);
                drop(previews);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_look(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let vault = self
            .advanced
            .vaults
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find(|v| v.path == path)
            .cloned()
            .unwrap_or_else(|| self.vault.clone());
        let name = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = label(&path).into();
            field.content = vault.title.clone().unwrap_or_default().into();
            field
        });
        let search = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = "Busca un emoji o pega uno".into();
            field
        });
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        w.focus(&name.read(cx).focus_handle(cx), cx);
        self.advanced.look = Some(Look {
            path,
            name,
            search,
            icon: vault.icon,
            error: None,
            saving: false,
        });
        cx.notify();
    }

    fn close_look(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.advanced.look.take().is_some() {
            w.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn save_look(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(look) = self.advanced.look.as_mut() else {
            return;
        };
        if look.saving {
            return;
        }
        look.saving = true;
        let (path, icon) = (look.path.clone(), look.icon.clone());
        let title = look.name.read(cx).content.to_string();
        let job = cx.background_executor().spawn(async move {
            storage::registry()
                .and_then(|file| storage::set_look(&file, &path, Some(&title), icon.as_deref()))
        });
        cx.spawn_in(w, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |v, w, cx| {
                match result {
                    Ok(vaults) => {
                        v.advanced.vaults = Some(vaults);
                        v.close_look(w, cx);
                    }
                    Err(e) => {
                        if let Some(look) = v.advanced.look.as_mut() {
                            look.saving = false;
                            look.error = Some(e.to_string());
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn look_key(
        &mut self,
        key: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.advanced.look.is_none() {
            return false;
        }
        match key.key.as_str() {
            "escape" => self.close_look(w, cx),
            "enter" => self.save_look(w, cx),
            _ => return false,
        }
        true
    }

    pub(super) fn look_dialog(&self, look: &Look, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let hover = t.hover;
        let query = look.search.read(cx).content.trim().to_owned();
        let found: Vec<&'static str> = if query.is_empty() {
            crate::emoji::GROUPS
                .iter()
                .flat_map(|g| g.items().map(|(e, _)| e))
                .take(36)
                .collect()
        } else {
            crate::emoji::search(&query).into_iter().take(36).collect()
        };
        let pasted = (!query.is_empty() && crate::emoji::valid(&query)).then(|| query.clone());
        let cell = |emoji: SharedString, on: bool| {
            let own = emoji.to_string();
            div()
                .id(emoji.clone())
                .role(Role::Button)
                .aria_label(emoji.clone())
                .aria_selected(on)
                .size(px(36.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.round(6.))
                .cursor_pointer()
                .text_size(px(20.))
                .when(on, |d| d.bg(t.accent_soft))
                .hover(move |s| s.bg(hover))
                .child(emoji)
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(look) = v.advanced.look.as_mut() {
                        look.icon = Some(own.clone());
                    }
                    cx.notify();
                }))
        };
        let current = look.icon.as_deref();
        let grid = div()
            .flex()
            .flex_wrap()
            .children(pasted.map(|e| cell(e.clone().into(), current == Some(&e))))
            .children(
                found
                    .into_iter()
                    .map(|e| cell(e.into(), current == Some(e))),
            );
        let free = !look.saving;
        let card = div()
            .child(ui::heading("Nombre e icono de la rama"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_none()
                            .size(px(40.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(t.round(8.))
                            .bg(t.hover)
                            .text_size(px(22.))
                            .child(match current {
                                Some(icon) => div().child(icon.to_owned()).into_any_element(),
                                None => ui::icon("vault", 20., t.accent_text).into_any_element(),
                            }),
                    )
                    .child(div().flex_1().min_w_0().child(look.name.clone())),
            )
            .child(div().text_size(px(12.)).text_color(t.muted).child(format!(
                "La carpeta sigue siendo «{}». Vacío vuelve a ese nombre.",
                label(&look.path)
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().child(look.search.clone()))
                    .when(current.is_some(), |d| {
                        d.child(
                            ui::icon_button("look-no-icon", "trash", "Quitar el icono", None, t)
                                .on_click(cx.listener(|v, _, _, cx| {
                                    if let Some(look) = v.advanced.look.as_mut() {
                                        look.icon = None;
                                    }
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .id("look-emojis")
                    .max_h(px(160.))
                    .overflow_y_scroll()
                    .child(grid),
            )
            .children(look.error.clone().map(|e| ui::problem(e, t)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        ui::button("look-cancel", "Cancelar", ui::Kind::Plain, free, t)
                            .on_click(cx.listener(|v, _, w, cx| v.close_look(w, cx))),
                    )
                    .child(
                        ui::button("look-save", "Guardar", ui::Kind::Primary, free, t)
                            .on_click(cx.listener(|v, _, w, cx| v.save_look(w, cx))),
                    ),
            );
        ui::modal("vault-look", "Nombre e icono de la rama", card, t)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Advanced, Filter, Graph, Path, Place, Row, Status, UNIX_EPOCH, ago, fs, io, select, survey,
        survey_all,
    };

    #[test]
    fn ago_reads_like_a_person() {
        let day = 86_400;
        let now = 1_000 * day;
        assert_eq!(ago(now, now - 10), "ahora");
        assert_eq!(ago(now, now - 300), "hace 5 min");
        assert_eq!(ago(now, now - 2 * 3600), "hace 2 h");
        assert_eq!(ago(now, now - day - 10), "ayer");
        assert_eq!(ago(now, now - 4 * day), "hace 4 días");
        assert_eq!(ago(now, now - 21 * day), "hace 3 semanas");
        assert_eq!(ago(now, now - 90 * day), "hace 3 meses");
        assert_eq!(ago(now, now - 400 * day), "hace 1 año");
        assert_eq!(ago(now, now - 800 * day), "hace 2 años");
        assert_eq!(ago(now, 0), "");
        // Un reloj atrasado no da fechas en el futuro.
        assert_eq!(ago(now, now + 50), "ahora");
    }

    #[test]
    fn the_list_has_every_note_newest_first_and_templates_apart() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir_all(root.join("Proyectos/Web"))?;
        fs::create_dir_all(root.join(".yggdrasil/templates"))?;
        fs::create_dir_all(root.join(".obsidian"))?;
        let at = |secs| UNIX_EPOCH + std::time::Duration::from_secs(secs);
        for (name, secs) in [
            ("Vieja.md", 100),
            ("Proyectos/Web/Nueva.md", 300),
            ("Proyectos/Plan.md", 200),
            (".yggdrasil/templates/Reunión.md", 50),
            (".obsidian/oculta.md", 400),
            ("foto.png", 500),
            ("Proyectos/Tareas.base", 10),
        ] {
            let file = fs::File::create(root.join(name))?;
            file.set_modified(at(secs))?;
        }
        let rows = survey(root);
        let names: Vec<_> = rows
            .iter()
            .map(|r| r.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "Nueva.md",
                "Plan.md",
                "Vieja.md",
                "Reunión.md",
                "Tareas.base"
            ]
        );
        assert_eq!(rows[0].modified, 300);
        let none = Filter::default();
        let pick = |place: &Place| select(&rows, place, &none, None, root);
        assert_eq!(pick(&Place::All), [0, 1, 2, 4]);
        assert_eq!(pick(&Place::Templates), [3]);
        assert_eq!(pick(&Place::Folder(root.join("Proyectos"))), [0, 1, 4]);
        // Todas las ramas juntas: sin plantillas, y una rama dentro de otra no repite.
        let other = tempfile::tempdir()?;
        fs::File::create(other.path().join("Otra.md"))?.set_modified(at(250))?;
        let all = survey_all(&[
            root.to_owned(),
            root.join("Proyectos"),
            other.path().to_owned(),
            root.join("No existe"),
        ]);
        let names: Vec<_> = all
            .iter()
            .map(|r| r.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["Nueva.md", "Otra.md", "Plan.md", "Vieja.md"]);
        Ok(())
    }

    #[test]
    fn the_list_filters_by_status_and_tag_together() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        for (name, text) in [
            ("a.md", "---\nestado: activa\ntags: [viaje/japón]\n---\n"),
            ("b.md", "---\nestado: activa\n---\n#casa\n"),
            ("c.md", "---\nstatus: done\n---\n#viaje\n"),
            ("d.md", "Sin estado.\n- [x] uno\n- [ ] dos\n"),
        ] {
            fs::write(root.join(name), text)?;
        }
        let rows = survey(root);
        let graph = Graph::scan(root, None);
        let names = |filter: Filter| -> Vec<String> {
            let mut all: Vec<_> = select(&rows, &Place::All, &filter, Some(&graph), root)
                .into_iter()
                .map(|i| {
                    rows[i as usize]
                        .path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into()
                })
                .collect();
            all.sort();
            all
        };
        let active = Some(Status::Active);
        let viaje = Some("viaje".to_owned());
        assert_eq!(
            names(Filter {
                status: active,
                tag: None
            }),
            ["a.md", "b.md"]
        );
        assert_eq!(
            names(Filter {
                status: None,
                tag: viaje.clone()
            }),
            ["a.md", "c.md"]
        );
        assert_eq!(
            names(Filter {
                status: active,
                tag: viaje
            }),
            ["a.md"]
        );
        assert_eq!(graph.status_counts(), [2, 0, 1, 0]);
        assert_eq!(graph.tasks_of("d"), (1, 2));
        assert_eq!(graph.tasks_of("a"), (0, 0));
        // Sin grafo todavía, un filtro no deja pasar ninguna nota.
        let early = Filter {
            status: active,
            tag: None,
        };
        assert!(select(&rows, &Place::All, &early, None, root).is_empty());
        Ok(())
    }

    #[test]
    fn a_saved_note_goes_first_without_a_new_survey() {
        let root = Path::new("/b");
        let row = |p: &str, m| Row {
            path: Path::new(p).into(),
            modified: m,
            kind: super::Kind::Note,
        };
        let mut state = Advanced {
            rows: Some(vec![row("/b/a.md", 30), row("/b/b.md", 20)]),
            ..Default::default()
        };
        state.touched(root, Path::new("/b/b.md"), None);
        state.touched(root, Path::new("/b/c.md"), None);
        state.touched(root, Path::new("/b/.yggdrasil/templates/t.md"), None);
        state.touched(root, Path::new("/fuera/d.md"), None);
        state.touched(root, Path::new("/b/foto.png"), None);
        let rows = state.rows.as_deref().unwrap();
        let names: Vec<_> = rows.iter().map(|r| r.path.to_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "/b/.yggdrasil/templates/t.md",
                "/b/c.md",
                "/b/b.md",
                "/b/a.md"
            ]
        );
        assert!(rows[0].kind == super::Kind::Template && rows[1].kind == super::Kind::Note);
        assert_eq!(state.shown, [1, 2, 3]);
    }

    #[test]
    fn the_excerpt_reads_like_the_start_of_the_note() {
        use super::excerpt;
        let text = "---\nestado: activa\ntags: [a]\n---\n# Viaje a Japón\n\nLlevar **pasaporte** y [[Lista]].\n- [ ] Comprar yenes\n1. Reservar\n```rs\ncódigo\n```\n";
        assert_eq!(
            excerpt(text),
            "Llevar pasaporte y Lista. · Comprar yenes · Reservar"
        );
        // Sin cierre de propiedades, todo es texto.
        assert_eq!(excerpt("---\nhola"), "hola");
        assert_eq!(excerpt(""), "");
        assert_eq!(excerpt("---\na: 1\n---\n"), "");
        assert_eq!(excerpt("\r\n# Solo\r\n"), "");
        assert_eq!(excerpt("## Dos\r\nñandú 🌳 café\r\n"), "ñandú 🌳 café");
        assert_eq!(
            excerpt("# Compra\nPan.\n#casa #mercado\n"),
            "Pan. · #casa #mercado"
        );
        // Largo: se corta con puntos suspensivos, sin partir letras.
        let long = "é".repeat(500);
        let cut = excerpt(&long);
        assert!(cut.ends_with('…') && cut.chars().count() == 161, "{cut}");
        // Líneas raras no lo rompen.
        for odd in [
            "#", "- ", "1.", "```", "> ", "|a|b|", "***", "[[", "]]", "---\n---",
        ] {
            excerpt(odd);
        }
    }
}
