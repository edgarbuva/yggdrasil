//! Enlaces entre notas. `[[Nota]]` nombra una nota de la misma bóveda; aquí se decide cuál, quién
//! enlaza con quién y cómo se reescribe un enlace cuando su nota cambia de sitio. En memoria solo
//! quedan nombres, iconos y destinos: nunca el texto.
use crate::workspace::{
    header,
    palette::{self, fold},
};
use gpui::SharedString;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag};
use std::{
    collections::HashMap,
    fs,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};
use yggdrasil::storage;

/// Límites de la lectura: una bóveda enorme no debe bloquear ni llenar la memoria.
const MAX_NOTES: usize = 50_000;
const MAX_NOTE_BYTES: u64 = 4 * 1024 * 1024;

/// Ruta de una nota desde la bóveda, con «/» y sin la extensión.
pub type Id = Arc<str>;

pub fn id(root: &Path, path: &Path) -> Option<Id> {
    let local = path.strip_prefix(root).ok()?;
    let parts: Option<Vec<_>> = local.iter().map(|part| part.to_str()).collect();
    Some(parts?.join("/").strip_suffix(".md")?.into())
}

pub fn path(root: &Path, id: &str) -> PathBuf {
    let mut path = root.to_owned();
    path.extend(format!("{id}.md").split('/'));
    path
}

pub fn name(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

pub fn folder(id: &str) -> &str {
    id.rsplit_once('/').map_or("", |(folder, _)| folder)
}

// ------------------------------------------------------------------ Enlaces de un texto

/// Un enlace: entero, lo que nombra (con su título) y lo que se lee.
#[derive(Debug, PartialEq)]
pub struct Found {
    pub outer: Range<usize>,
    pub target: Range<usize>,
    pub label: Range<usize>,
}

/// Partes de un `[[…]]` completo, o `None` si no lo es.
pub fn parts(raw: &str) -> Option<(Range<usize>, Range<usize>)> {
    let start = if raw.starts_with("![[") { 3 } else { 2 };
    raw.strip_prefix('!').unwrap_or(raw).strip_prefix("[[")?;
    let end = raw.strip_suffix("]]")?.len();
    let inside = raw.get(start..end)?;
    let (target, label) = match inside.split_once('|') {
        Some((target, _)) => (target, start + target.len() + 1),
        None => (inside, start),
    };
    // En una tabla la barra se escribe «\|».
    let target = target.strip_suffix('\\').unwrap_or(target);
    (!target.trim().is_empty() && !inside.contains('\n') && label < end)
        .then(|| (start..start + target.len(), label..end))
}

pub fn find(text: &str) -> Vec<Found> {
    if !text.contains("[[") {
        return Vec::new();
    }
    let options = Options::ENABLE_WIKILINKS | Options::ENABLE_TABLES;
    Parser::new_ext(text, options)
        .into_offset_iter()
        .filter_map(|(event, span)| {
            let Event::Start(
                Tag::Link {
                    link_type: LinkType::WikiLink { .. },
                    ..
                }
                | Tag::Image {
                    link_type: LinkType::WikiLink { .. },
                    ..
                },
            ) = event
            else {
                return None;
            };
            let at = |range: Range<usize>| span.start + range.start..span.start + range.end;
            let (target, label) = parts(&text[span.clone()])?;
            Some(Found {
                target: at(target),
                label: at(label),
                outer: span,
            })
        })
        .collect()
}

/// Línea en la que está un enlace, sin los símbolos de Markdown.
pub fn excerpt(text: &str, link: &Found) -> String {
    const AROUND: usize = 90;
    let start = text[..link.outer.start].rfind('\n').map_or(0, |i| i + 1);
    let end = text[link.outer.end..]
        .find('\n')
        .map_or(text.len(), |i| link.outer.end + i);
    let options =
        Options::ENABLE_WIKILINKS | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let plain: String = Parser::new_ext(text[start..end].trim(), options)
        .filter_map(|event| match event {
            Event::Text(text) | Event::Code(text) => Some(text.to_string()),
            _ => None,
        })
        .collect();
    let plain = plain.trim();
    let at = plain
        .find(&text[link.label.clone()])
        .map_or(0, |i| plain[..i].chars().count());
    let total = plain.chars().count();
    let from = if total > AROUND * 2 {
        at.saturating_sub(AROUND)
    } else {
        0
    };
    let cut: String = plain.chars().skip(from).take(AROUND * 2).collect();
    let (head, tail) = (from > 0, from + AROUND * 2 < total);
    format!(
        "{}{}{}",
        if head { "…" } else { "" },
        cut.trim(),
        if tail { "…" } else { "" }
    )
}

// ------------------------------------------------------------------ Nombres

/// Las notas de una bóveda, por su nombre en minúsculas.
#[derive(Default, Clone, PartialEq)]
pub struct Names {
    all: HashMap<Box<str>, Vec<Id>>,
    icons: HashMap<Id, SharedString>,
    /// Títulos propios (`title`), solo de las notas que lo tienen.
    titles: HashMap<Id, SharedString>,
}

impl Names {
    /// Los nombres de unas notas, sin leerlas: bastan para resolver enlaces.
    pub fn of_paths(root: &Path, paths: &[PathBuf]) -> Self {
        let mut names = Self::default();
        for path in paths {
            if let Some(id) = id(root, path) {
                names.insert(&id, None, None);
            }
        }
        names
    }

    fn insert(&mut self, id: &Id, icon: Option<SharedString>, title: Option<SharedString>) {
        let same = self.all.entry(name(id).to_lowercase().into()).or_default();
        if let Err(at) = same.binary_search(id) {
            same.insert(at, id.clone());
        }
        match icon {
            Some(icon) => self.icons.insert(id.clone(), icon),
            None => self.icons.remove(id),
        };
        match title {
            Some(title) => self.titles.insert(id.clone(), title),
            None => self.titles.remove(id),
        };
    }

    fn remove(&mut self, id: &str) {
        let key = name(id).to_lowercase();
        if let Some(same) = self.all.get_mut(key.as_str()) {
            same.retain(|other| &**other != id);
            if same.is_empty() {
                self.all.remove(key.as_str());
            }
        }
        self.icons.remove(id);
        self.titles.remove(id);
    }

    pub fn icon(&self, id: &str) -> Option<&SharedString> {
        self.icons.get(id)
    }

    /// El título propio de la nota (`title`), si lo tiene.
    pub fn title(&self, id: &str) -> Option<&SharedString> {
        self.titles.get(id)
    }

    /// Nota con ese nombre o esa ruta. Entre varias gana la de la misma carpeta y, si no hay,
    /// la menos profunda.
    fn lookup(&self, wanted: &str, from: &str) -> Option<Id> {
        let wanted = wanted.trim().replace('\\', "/");
        // «/Nota» parte de la raíz de la bóveda.
        let whole = wanted.starts_with('/');
        let wanted = wanted.trim_start_matches('/');
        let wanted = wanted.strip_suffix(".md").unwrap_or(wanted);
        let low = wanted.to_lowercase();
        let long = whole || low.contains('/');
        let ends = |id: &str, wanted: &str| {
            id.strip_suffix(wanted)
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('/'))
        };
        self.all
            .get(name(&low))?
            .iter()
            .filter(|id| match whole {
                true => id.to_lowercase() == low,
                false => !long || ends(&id.to_lowercase(), &low),
            })
            .min_by_key(|id| {
                (
                    if long {
                        id.to_lowercase() != low
                    } else {
                        folder(id) != folder(from)
                    },
                    id.matches('/').count(),
                    !ends(id, wanted),
                    (*id).clone(),
                )
            })
            .cloned()
    }

    /// Separa la nota del título al que apunta: `Nota#Título`.
    pub fn split<'a>(&self, target: &'a str, from: &str) -> (&'a str, Option<&'a str>) {
        match target.split_once('#') {
            // Una nota puede llamarse «C#».
            Some((name, title)) if self.lookup(target, from).is_none() => {
                (name, Some(title.trim()))
            }
            _ => (target, None),
        }
    }

    pub fn resolve(&self, target: &str, from: &str) -> Option<Id> {
        match self.split(target, from) {
            ("", Some(_)) => Some(from.into()),
            (name, _) => self.lookup(name, from),
        }
    }

    /// El texto más corto que, escrito en `from`, lleva a `id`.
    pub fn shortest(&self, id: &str, from: &str) -> Option<String> {
        if id.contains(['[', ']', '|', '\n']) {
            return None;
        }
        let mut starts: Vec<_> = id.match_indices('/').map(|(i, _)| i + 1).collect();
        starts.insert(0, 0);
        starts
            .iter()
            .rev()
            .map(|start| id[*start..].to_owned())
            .chain([format!("/{id}")])
            .find(|text| self.resolve(text, from).as_deref() == Some(id))
    }

    /// Notas que se parecen a lo escrito, las mejores primero.
    pub fn search(&self, query: &str, from: &str, limit: usize) -> Vec<Id> {
        let folded = |text: &str| text.chars().map(fold).collect::<Vec<_>>();
        let query = folded(query.trim());
        let long = query.contains(&'/');
        let mut hits: Vec<_> = self
            .all
            .values()
            .flatten()
            .filter(|id| &***id != from)
            .filter_map(|id| {
                let text = folded(if long { id } else { name(id) });
                let points = palette::score(&query, &text)?;
                let far = folder(id) != folder(from);
                let points = if query.is_empty() { 0 } else { points };
                Some(((std::cmp::Reverse(points), far, text), id))
            })
            .collect();
        hits.sort();
        hits.into_iter()
            .take(limit)
            .map(|(_, id)| id.clone())
            .collect()
    }
}

// ------------------------------------------------------------------ Grafo

type Stamp = (SystemTime, u64);

#[derive(Clone, PartialEq)]
struct Note {
    /// Cómo estaba el archivo al leerlo. Sin ella se vuelve a leer en la próxima vuelta.
    stamp: Option<Stamp>,
    links: Arc<[Box<str>]>,
    /// Etiquetas de la nota, del texto y de la propiedad `tags`.
    tags: Arc<[Box<str>]>,
    /// Claves de sus propiedades con su tipo, sin los valores: bastan para contar.
    props: Arc<[(Box<str>, crate::properties::Kind)]>,
    /// Activa, en espera, completada o descartada; ninguno si no lo dice.
    status: Option<crate::status::Status>,
    /// Casillas marcadas y casillas en total.
    tasks: (u16, u16),
}

fn props_of(text: &str) -> Arc<[(Box<str>, crate::properties::Kind)]> {
    crate::properties::keys_of(text)
        .into_iter()
        .map(|(key, kind)| (key.into_boxed_str(), kind))
        .collect()
}

fn tags_of(text: &str) -> Arc<[Box<str>]> {
    crate::tags::all(text)
        .into_iter()
        .map(String::into_boxed_str)
        .collect()
}

/// Qué nota enlaza con cuál. Los destinos se guardan tal como se escribieron: crear, borrar o
/// mover una nota puede cambiar a dónde llevan.
#[derive(Default, Clone, PartialEq)]
pub struct Graph {
    pub names: Arc<Names>,
    notes: HashMap<Id, Note>,
}

fn targets(text: &str) -> Arc<[Box<str>]> {
    let mut all: Vec<Box<str>> = find(text)
        .into_iter()
        .map(|link| text[link.target].into())
        .collect();
    all.sort_unstable();
    all.dedup();
    all.into()
}

impl Graph {
    /// Lee la bóveda. De `old` aprovecha las notas que no han cambiado.
    pub fn scan(root: &Path, old: Option<&Self>) -> Self {
        let (mut names, mut notes) = (Names::default(), HashMap::new());
        let mut pending = vec![root.to_owned()];
        while let Some(dir) = pending.pop() {
            // Una carpeta ilegible no impide leer las demás.
            for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
                if item.file_name().as_encoded_bytes().starts_with(b".") {
                    continue;
                }
                let Ok(kind) = item.file_type() else { continue };
                let path = item.path();
                if kind.is_dir() {
                    pending.push(path);
                    continue;
                }
                let Some(id) = id(root, &path).filter(|_| kind.is_file()) else {
                    continue;
                };
                if notes.len() == MAX_NOTES {
                    break;
                }
                let meta = item.metadata().ok();
                // Las que solo están en la nube no se descargan por mirarlas.
                let near = meta
                    .as_ref()
                    .is_some_and(|meta| !storage::remote(meta) && meta.len() <= MAX_NOTE_BYTES);
                let stamp = meta
                    .filter(|_| near)
                    .and_then(|meta| Some((meta.modified().ok()?, meta.len())));
                let known = old
                    .and_then(|old| Some((old, old.notes.get(&id)?)))
                    .filter(|(_, note)| stamp.is_some() && note.stamp == stamp);
                if let Some((old, note)) = known {
                    names.insert(
                        &id,
                        old.names.icon(&id).cloned(),
                        old.names.title(&id).cloned(),
                    );
                    notes.insert(id, note.clone());
                    continue;
                }
                let text = if near {
                    fs::read_to_string(&path).unwrap_or_default()
                } else {
                    String::new()
                };
                names.insert(&id, header::icon_of(&text), header::title_of(&text));
                let links = targets(&text);
                let tags = tags_of(&text);
                let props = props_of(&text);
                let status = crate::status::of(&text);
                let tasks = crate::status::tasks(&text);
                notes.insert(
                    id,
                    Note {
                        stamp,
                        links,
                        tags,
                        props,
                        status,
                        tasks,
                    },
                );
            }
        }
        let names = match old {
            Some(old) if *old.names == names => old.names.clone(),
            _ => Arc::new(names),
        };
        Self { names, notes }
    }

    /// Apunta lo que dice ahora una nota. Devuelve si pudo cambiar algo que se vea.
    pub fn learn(&mut self, id: &Id, text: &str) -> bool {
        let (icon, links, tags) = (header::icon_of(text), targets(text), tags_of(text));
        let (props, title) = (props_of(text), header::title_of(text));
        let status = crate::status::of(text);
        let tasks = crate::status::tasks(text);
        let known = self.notes.get(id);
        let renamed = known.is_none()
            || self.names.icon(id) != icon.as_ref()
            || self.names.title(id) != title.as_ref();
        if renamed {
            Arc::make_mut(&mut self.names).insert(id, icon, title);
        }
        // Con enlaces puede haber cambiado la línea que se enseña en otra nota.
        let linked = !links.is_empty();
        let changed = known.is_none_or(|note| note.links != links || note.tags != tags);
        let reshaped = known
            .is_none_or(|note| note.props != props || note.status != status || note.tasks != tasks);
        if changed || reshaped {
            self.notes.insert(
                id.clone(),
                Note {
                    stamp: None,
                    links,
                    tags,
                    props,
                    status,
                    tasks,
                },
            );
        }
        renamed || changed || linked || reshaped
    }

    pub fn forget(&mut self, id: &str) {
        if self.notes.remove(id).is_some() {
            Arc::make_mut(&mut self.names).remove(id);
        }
    }

    /// Olvida las notas de una carpeta.
    pub fn forget_folder(&mut self, folder: &str) {
        let inside: Vec<Id> = (self.notes.keys())
            .filter(|id| inner(id, folder).is_some())
            .cloned()
            .collect();
        for id in inside {
            self.forget(&id);
        }
    }

    /// Cuántas notas hay en una carpeta y sus subcarpetas.
    pub fn count_in(&self, folder: &str) -> usize {
        (self.notes.keys())
            .filter(|id| inner(id, folder).is_some())
            .count()
    }

    /// Árbol de las etiquetas de la bóveda, con cuántas notas lleva cada rama.
    pub fn tag_tree(&self) -> Vec<crate::tags::Node> {
        crate::tags::tree(self.notes.values().map(|note| &*note.tags))
    }

    /// Las claves de propiedades de la bóveda, por orden alfabético, sin leer el disco.
    pub fn properties(&self) -> Vec<crate::properties::Key> {
        crate::properties::tally(
            self.notes
                .values()
                .map(|note| note.props.iter().map(|(key, kind)| (&**key, *kind))),
        )
    }

    /// Notas que tienen la propiedad `key`, por nombre.
    pub fn with_property(&self, key: &str) -> Vec<Id> {
        let mut all: Vec<_> = self
            .notes
            .iter()
            .filter(|(_, note)| note.props.iter().any(|(k, _)| &**k == key))
            .map(|(id, _)| id.clone())
            .collect();
        all.sort_by_cached_key(|id| (name(id).to_lowercase(), id.clone()));
        all
    }

    /// Notas con la etiqueta `tag` o una de sus subetiquetas, por nombre.
    pub fn tagged(&self, tag: &str) -> Vec<Id> {
        let mut all: Vec<_> = self
            .notes
            .iter()
            .filter(|(_, note)| note.tags.iter().any(|t| crate::tags::within(t, tag)))
            .map(|(id, _)| id.clone())
            .collect();
        all.sort_by_cached_key(|id| (name(id).to_lowercase(), id.clone()));
        all
    }

    /// El estado de una nota, si lo dice.
    pub fn status_of(&self, id: &str) -> Option<crate::status::Status> {
        self.notes.get(id)?.status
    }

    /// Casillas marcadas y en total de una nota.
    pub fn tasks_of(&self, id: &str) -> (u16, u16) {
        self.notes.get(id).map_or((0, 0), |note| note.tasks)
    }

    /// Cuántas notas hay en cada estado, en el orden de `Status::ALL`.
    pub fn status_counts(&self) -> [usize; 4] {
        let mut counts = [0; 4];
        for status in self.notes.values().filter_map(|note| note.status) {
            counts[status as usize] += 1;
        }
        counts
    }

    /// Etiquetas de una nota.
    pub fn tags_of(&self, id: &str) -> &[Box<str>] {
        self.notes.get(id).map_or(&[], |note| &note.tags)
    }

    /// Todas las notas, sin orden.
    pub fn ids(&self) -> impl Iterator<Item = &Id> {
        self.notes.keys()
    }

    /// Cada enlace que lleva a una nota que existe, una vez por pareja y sin contar los de una
    /// nota consigo misma.
    pub fn edges(&self) -> Vec<(Id, Id)> {
        let mut all = vec![];
        for (from, note) in &self.notes {
            for target in note.links.iter() {
                if let Some(to) = self.names.resolve(target, from)
                    && to != *from
                {
                    all.push((from.clone(), to));
                }
            }
        }
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Notas que enlazan con `id`, sin contar la propia.
    pub fn sources(&self, id: &str) -> Vec<Id> {
        let mut all: Vec<_> = self
            .notes
            .iter()
            .filter(|(from, _)| &***from != id)
            .filter(|(from, note)| {
                note.links
                    .iter()
                    .any(|target| self.names.resolve(target, from).as_deref() == Some(id))
            })
            .map(|(from, _)| from.clone())
            .collect();
        all.sort_by_cached_key(|id| (name(id).to_lowercase(), id.clone()));
        all
    }
}

// ------------------------------------------------------------------ Cambios de nombre

/// Lo que queda de `id` dentro de una carpeta.
fn inner<'a>(id: &'a str, folder: &str) -> Option<&'a str> {
    id.strip_prefix(folder)?.strip_prefix('/')
}

/// Una carpeta dentro del destino de un enlace: los espacios y paréntesis lo cortarían.
fn escaped(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    for c in part.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '%' => out.push_str("%25"),
            c => out.push(c),
        }
    }
    out
}

fn swap(at: &str, from: &Id, to: &Id, folder: bool) -> Option<Id> {
    match folder {
        false => (*at == **from).then(|| to.clone()),
        true => inner(at, from).map(|rest| format!("{to}/{rest}").into()),
    }
}

/// Una nota que acaba de cambiar de nombre o de carpeta, y los nombres antes y después.
pub struct Move {
    pub old: Id,
    pub new: Id,
    /// `old` y `new` son carpetas: cambia de sitio todo lo que hay dentro.
    folder: bool,
    pub before: Names,
    pub after: Arc<Names>,
}

impl Move {
    /// `after` ya contiene el nombre nuevo.
    pub fn new(old: Id, new: Id, after: Arc<Names>) -> Self {
        let mut before = (*after).clone();
        let icon = before.icon(&new).cloned();
        let title = before.title(&new).cloned();
        before.remove(&new);
        before.insert(&old, icon, title);
        Self {
            old,
            new,
            folder: false,
            before,
            after,
        }
    }

    /// Una carpeta entera. `after` ya contiene las rutas nuevas.
    pub fn folder(old: Id, new: Id, after: Arc<Names>) -> Self {
        let mut before = (*after).clone();
        let inside: Vec<Id> = (after.all.values().flatten())
            .filter(|id| inner(id, &new).is_some())
            .cloned()
            .collect();
        for id in inside {
            let (icon, title) = (before.icon(&id).cloned(), before.title(&id).cloned());
            before.remove(&id);
            if let Some(rest) = inner(&id, &new) {
                before.insert(&format!("{old}/{rest}").into(), icon, title);
            }
        }
        Self {
            old,
            new,
            folder: true,
            before,
            after,
        }
    }

    /// Dónde estaba antes una nota que ahora está en `at`.
    fn was(&self, at: &str) -> Option<Id> {
        swap(at, &self.new, &self.old, self.folder)
    }

    /// Dónde está ahora una nota que antes estaba en `at`.
    fn now(&self, at: &str) -> Option<Id> {
        swap(at, &self.old, &self.new, self.folder)
    }

    /// Nombre nuevo para un enlace de la nota `at` que de otro modo llevaría a otro sitio.
    fn renamed<'a>(&self, target: &'a str, at: &str) -> Option<(&'a str, String)> {
        let was = self.was(at);
        let from = was.as_deref().unwrap_or(at);
        let goal = self.before.resolve(target, from)?;
        let goal = self.now(&goal).unwrap_or(goal);
        if self.after.resolve(target, at).as_ref() == Some(&goal) {
            return None;
        }
        let (name, _) = self.before.split(target, from);
        Some((name, self.after.shortest(&goal, at)?))
    }

    /// Notas cerradas o abiertas en las que hay algo que cambiar.
    pub fn affected(&self, graph: &Graph) -> Vec<Id> {
        graph
            .notes
            .iter()
            .filter(|(at, note)| {
                self.climbed(at).is_some()
                    || note.links.iter().any(|t| self.renamed(t, at).is_some())
            })
            .map(|(at, _)| at.clone())
            .collect()
    }

    /// Si la nota `at` cambió de carpeta: la de antes y la de ahora. Sus imágenes y audios se
    /// escriben contando desde la carpeta de la nota.
    fn climbed(&self, at: &str) -> Option<(Id, String)> {
        let was = self.was(at)?;
        (folder(&was) != folder(at)).then(|| (was, folder(at).to_owned()))
    }

    /// La ruta relativa `dest` de la nota `at`, contada desde su carpeta nueva.
    fn shifted(&self, dest: &str, at: &str) -> Option<String> {
        let (was, now) = self.climbed(at)?;
        if dest.is_empty() || dest.starts_with(['/', '\\', '#']) || dest.contains(':') {
            return None;
        }
        let parts = |path: &str| -> Vec<String> {
            (path.split('/').filter(|p| !p.is_empty()))
                .map(escaped)
                .collect()
        };
        let mut target = parts(folder(&was));
        // Lo que no sale de la carpeta que se mueve viaja con ella y se queda como está.
        let fixed = if self.folder {
            parts(&self.old).len()
        } else {
            0
        };
        let mut lowest = if self.folder { target.len() } else { 0 };
        for part in dest.split('/') {
            match part {
                "." | "" => {}
                ".." => {
                    target.pop()?;
                    lowest = lowest.min(target.len());
                }
                part => target.push(part.to_owned()),
            }
        }
        if self.folder && lowest >= fixed {
            return None;
        }
        let now = parts(&now);
        let common = now.iter().zip(&target).take_while(|(a, b)| a == b).count();
        let mut path = "../".repeat(now.len() - common);
        path.push_str(&target[common..].join("/"));
        (path != dest).then_some(path)
    }

    /// Texto de la nota `at` con sus enlaces al día, y cuántos cambiaron.
    pub fn rewrite(&self, text: &str, at: &str) -> Option<(String, usize)> {
        let named = self.rewrite_names(text, at);
        let moved = self.rewrite_paths(named.as_ref().map_or(text, |(text, _)| text), at);
        match (named, moved) {
            (Some((_, a)), Some((text, b))) => Some((text, a + b)),
            (named, moved) => moved.or(named),
        }
    }

    fn rewrite_paths(&self, text: &str, at: &str) -> Option<(String, usize)> {
        self.climbed(at)?;
        let (mut out, mut last, mut count) = (String::new(), 0, 0);
        for (event, span) in Parser::new_ext(text, Options::ENABLE_TABLES).into_offset_iter() {
            let Event::Start(
                Tag::Link {
                    link_type: LinkType::Inline,
                    dest_url,
                    ..
                }
                | Tag::Image {
                    link_type: LinkType::Inline,
                    dest_url,
                    ..
                },
            ) = event
            else {
                continue;
            };
            let Some(path) = self.shifted(&dest_url, at) else {
                continue;
            };
            // Con caracteres escapados no se encuentra tal cual, y entonces no se toca.
            let found = text[span.clone()]
                .rfind(&*dest_url)
                .map(|i| span.start + i)
                .filter(|start| *start >= last);
            let Some(start) = found else { continue };
            out.push_str(&text[last..start]);
            out.push_str(&path);
            last = start + dest_url.len();
            count += 1;
        }
        out.push_str(&text[last..]);
        (count > 0).then_some((out, count))
    }

    fn rewrite_names(&self, text: &str, at: &str) -> Option<(String, usize)> {
        let (mut out, mut last, mut count) = (String::new(), 0, 0);
        for link in find(text) {
            let start = link.target.start;
            if start < last {
                continue;
            }
            if let Some((old, new)) = self.renamed(&text[link.target], at) {
                out.push_str(&text[last..start]);
                out.push_str(&new);
                last = start + old.len();
                count += 1;
            }
        }
        out.push_str(&text[last..]);
        (count > 0).then_some((out, count))
    }
}

// ------------------------------------------------------------- Fusionar y extraer

/// Texto que cambia de nota, o nota que se funde en otra: los enlaces siguen llevando al
/// mismo sitio. Con `gone`, lo que llevaba a ella pasa a `into`.
pub struct Relocate {
    gone: Option<Id>,
    into: Id,
    before: Arc<Names>,
    after: Names,
}

impl Relocate {
    /// `gone` se añade al final de `into` y desaparece.
    pub fn merge(gone: Id, into: Id, before: Arc<Names>) -> Self {
        let mut after = (*before).clone();
        after.remove(&gone);
        Self {
            gone: Some(gone),
            into,
            before,
            after,
        }
    }

    /// Nace la nota `new` con un trozo de otra.
    pub fn extract(new: Id, before: Arc<Names>) -> Self {
        let mut after = (*before).clone();
        after.insert(&new, None, None);
        Self {
            gone: None,
            into: new,
            before,
            after,
        }
    }

    /// Cómo se enlaza desde la nota `at` a la que recibe el texto.
    pub fn link_to(&self, at: &str) -> String {
        self.after
            .shortest(&self.into, at)
            .unwrap_or_else(|| self.into.to_string())
    }

    /// Notas que enlazan con la que desaparece, sin contarla a ella ni a la que la recibe.
    pub fn affected(&self, graph: &Graph) -> Vec<Id> {
        let Some(gone) = &self.gone else {
            return Vec::new();
        };
        graph
            .sources(gone)
            .into_iter()
            .filter(|id| id != gone && *id != self.into)
            .collect()
    }

    fn moved<'a>(&self, target: &'a str, from: &str, at: &str) -> Option<(&'a str, String)> {
        let (name, _) = self.before.split(target, from);
        // `[[#Título]]` sigue llevando a la misma nota, que ahora es otra.
        if name.is_empty() {
            return None;
        }
        let goal = self.before.resolve(target, from)?;
        let goal = if self.gone.as_ref() == Some(&goal) {
            self.into.clone()
        } else {
            goal
        };
        if self.after.resolve(target, at).as_ref() == Some(&goal) {
            return None;
        }
        Some((name, self.after.shortest(&goal, at)?))
    }

    /// `text`, que estaba en `from` y pasa a `at` (o se queda, si son la misma), con sus
    /// enlaces al día, y cuántos cambiaron.
    pub fn rewrite(&self, text: &str, from: &str, at: &str) -> Option<(String, usize)> {
        let (mut out, mut last, mut count) = (String::new(), 0, 0);
        for link in find(text) {
            let start = link.target.start;
            if start < last {
                continue;
            }
            if let Some((old, new)) = self.moved(&text[link.target], from, at) {
                out.push_str(&text[last..start]);
                out.push_str(&new);
                last = start + old.len();
                count += 1;
            }
        }
        out.push_str(&text[last..]);
        (count > 0).then_some((out, count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(ids: &[&str]) -> Names {
        let mut names = Names::default();
        for id in ids {
            names.insert(&Id::from(*id), None, None);
        }
        names
    }

    fn found(text: &str) -> Vec<(&str, &str)> {
        find(text)
            .into_iter()
            .map(|link| (&text[link.target], &text[link.label]))
            .collect()
    }

    /// Las propiedades de la bóveda salen del índice, igual que leyendo el disco, y siguen a
    /// lo que cambia en una nota sin volver a leer las demás.
    #[test]
    fn property_keys_come_from_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Libros")).unwrap();
        std::fs::write(
            root.join("a.md"),
            "---\npaginas: 300\nestado: leído\n---\nx",
        )
        .unwrap();
        std::fs::write(root.join("Libros/b.md"), "---\npaginas: mucho\n---\n").unwrap();
        std::fs::write(root.join("c.md"), "sin propiedades").unwrap();
        let mut graph = Graph::scan(root, None);
        assert_eq!(graph.properties(), crate::properties::summary(root));
        let paginas = &graph.properties()[1];
        assert_eq!((paginas.key.as_str(), paginas.notes), ("paginas", 2));
        assert_eq!(graph.with_property("estado"), [Id::from("a")]);
        graph.learn(&Id::from("c"), "---\nestado: pendiente\n---\n");
        assert_eq!(graph.properties()[0].notes, 2);
        assert_eq!(graph.with_property("estado").len(), 2);
        // Una vuelta nueva aprovecha lo leído y no cambia el resultado.
        let again = Graph::scan(root, Some(&graph));
        assert_eq!(again.properties(), crate::properties::summary(root));
    }

    /// El título propio (`title`) sale del índice y sigue a lo que cambia en la nota.
    #[test]
    fn custom_titles_come_from_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("plan-q3.md"),
            "---\ntitle: \"Plan del tercer trimestre\"\n---\nx",
        )
        .unwrap();
        std::fs::write(root.join("Otra.md"), "sin título").unwrap();
        let mut graph = Graph::scan(root, None);
        let title = |g: &Graph, id: &str| g.names.title(id).map(|t| t.to_string());
        assert_eq!(
            title(&graph, "plan-q3").as_deref(),
            Some("Plan del tercer trimestre")
        );
        assert_eq!(title(&graph, "Otra"), None);
        assert!(graph.learn(&Id::from("Otra"), "---\ntitle:   Mi otra nota  \n---\n"));
        assert_eq!(title(&graph, "Otra").as_deref(), Some("Mi otra nota"));
        graph.learn(&Id::from("Otra"), "---\ntitle:\n---\n");
        assert_eq!(title(&graph, "Otra"), None);
        // Los enlaces siguen usando el nombre del archivo.
        assert_eq!(
            graph.names.resolve("plan-q3", "").as_deref(),
            Some("plan-q3")
        );
    }

    #[test]
    fn links_are_read_from_the_text_but_not_from_code() {
        assert_eq!(
            found("ve a [[Plan]], [[Plan|el plan]] y [[a/Plan#Hoy]] ![[Foto]]"),
            [
                ("Plan", "Plan"),
                ("Plan", "el plan"),
                ("a/Plan#Hoy", "a/Plan#Hoy"),
                ("Foto", "Foto")
            ]
        );
        assert!(found("`[[a]]`\n\n```\n[[b]]\n```\n\n[[]] [[ ]] [[c|]] [x](y) \\[[d]]").is_empty());
        assert_eq!(
            found("| a | b |\n|--|--|\n| [[Plan\\|ver]] | x |"),
            [("Plan", "ver")]
        );
    }

    #[test]
    fn the_same_folder_wins_and_then_the_shortest_path() {
        let names = names(&["Plan", "a/Plan", "a/b/Plan", "a/b/Otra", "c/Otra", "C#"]);
        let to = |target, from| names.resolve(target, from).map(|id| id.to_string());
        assert_eq!(to("Plan", "x/Y").unwrap(), "Plan");
        assert_eq!(to("plan", "a/Y").unwrap(), "a/Plan");
        assert_eq!(to("Otra", "Y").unwrap(), "c/Otra");
        assert_eq!(to("b/Otra", "Y").unwrap(), "a/b/Otra");
        assert_eq!(to("a/Plan.md", "a/b/Y").unwrap(), "a/Plan");
        assert_eq!(to("Plan#Hoy", "Y").unwrap(), "Plan");
        assert_eq!(to("#Hoy", "a/Plan").unwrap(), "a/Plan");
        assert_eq!(to("C#", "Y").unwrap(), "C#");
        assert_eq!(to("lan", "Y"), None);
        assert_eq!(to("x/Plan", "Y"), None);
    }

    #[test]
    fn the_picker_adds_the_folder_only_when_needed() {
        let names = names(&["Plan", "a/Plan", "a/Solo", "mal]"]);
        assert_eq!(names.shortest("a/Solo", "Y").unwrap(), "Solo");
        assert_eq!(names.shortest("a/Plan", "Y").unwrap(), "a/Plan");
        assert_eq!(names.shortest("a/Plan", "a/Y").unwrap(), "Plan");
        assert_eq!(names.shortest("Plan", "Y").unwrap(), "Plan");
        // Desde `a`, «Plan» es la de al lado: la de la raíz se nombra desde arriba.
        assert_eq!(names.shortest("Plan", "a/Y").unwrap(), "/Plan");
        assert_eq!(names.shortest("mal]", "Y"), None);
    }

    #[test]
    fn search_ignores_accents_and_prefers_the_start() {
        let names = names(&["Índice", "a/Cocina india", "Viaje", "Yo"]);
        let hits = names.search("ind", "Yo", 8);
        assert_eq!(&*hits[0], "Índice");
        assert_eq!(hits.len(), 2);
        assert_eq!(names.search("", "Yo", 8).len(), 3);
        assert_eq!(&*names.search("a/coc", "Yo", 8)[0], "a/Cocina india");
    }

    #[test]
    fn excerpts_read_like_text() {
        let text = "# Uno\n- [ ] llamar a **Ana** por [[Plan|el plan]]\notra";
        assert_eq!(excerpt(text, &find(text)[0]), "llamar a Ana por el plan");
        let long = format!("{} [[Plan]] {}", "á ".repeat(200), "b ".repeat(200));
        let cut = excerpt(&long, &find(&long)[0]);
        assert!(cut.starts_with('…') && cut.ends_with('…') && cut.contains("Plan"));
    }

    fn vault(notes: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (id, text) in notes {
            let path = path(dir.path(), id);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    #[test]
    fn the_graph_follows_the_vault() {
        let dir = vault(&[
            ("Plan", "---\nicon: 🌱\n---\n[[Plan]]"),
            ("a/Uno", "[[plan]] y [[Nada]]"),
            (".oculta/Dos", "[[Plan]]"),
        ]);
        let mut graph = Graph::scan(dir.path(), None);
        assert_eq!(graph.sources("Plan"), ["a/Uno".into()]);
        assert_eq!(graph.names.icon("Plan").unwrap().as_ref(), "🌱");
        assert!(graph.names.resolve("Dos", "Plan").is_none());

        // Sin cambios en el disco todo se aprovecha, también los nombres.
        let again = Graph::scan(dir.path(), Some(&graph));
        assert!(again == graph && Arc::ptr_eq(&again.names, &graph.names));

        assert!(graph.learn(&"Nada".into(), ""));
        assert_eq!(graph.sources("Nada"), ["a/Uno".into()]);
        assert!(!graph.learn(&"Nada".into(), "otro texto"));
        graph.forget("a/Uno");
        assert!(graph.sources("Plan").is_empty());

        fs::write(dir.path().join("Tres.md"), "[[Plan#Hoy|x]]").unwrap();
        let fresh = Graph::scan(dir.path(), Some(&graph));
        assert_eq!(fresh.sources("Plan"), ["Tres".into(), "a/Uno".into()]);
    }

    fn moved(ids: &[&str], old: &str, new: &str) -> Move {
        Move::new(old.into(), new.into(), Arc::new(names(ids)))
    }

    #[test]
    fn renaming_keeps_titles_and_aliases() {
        let change = moved(&["Meta", "Y"], "Plan", "Meta");
        assert_eq!(
            change.rewrite("[[Plan]] [[plan#Hoy|el plan]] [[Otra]] `[[Plan]]`", "Y"),
            Some((
                "[[Meta]] [[Meta#Hoy|el plan]] [[Otra]] `[[Plan]]`".into(),
                2
            ))
        );
        assert_eq!(change.rewrite("nada", "Y"), None);
    }

    #[test]
    fn moving_only_touches_links_that_would_break() {
        // «Plan» sigue llevando a la misma nota desde fuera.
        let change = moved(&["a/Plan", "Y"], "Plan", "a/Plan");
        assert_eq!(change.rewrite("[[Plan]]", "Y"), None);
        // Con otra «Plan» en la raíz hay que decir la carpeta.
        let change = moved(&["Plan", "b/Plan", "a/Y"], "a/Plan", "b/Plan");
        assert_eq!(
            change.rewrite("[[Plan]]", "a/Y"),
            Some(("[[b/Plan]]".into(), 1))
        );
        // La propia nota pierde a su vecina y la nombra con su carpeta.
        let change = moved(&["b/Nota", "a/Plan", "Plan"], "a/Nota", "b/Nota");
        assert_eq!(
            change.rewrite("[[Plan]]", "b/Nota"),
            Some(("[[a/Plan]]".into(), 1))
        );
    }

    #[test]
    fn images_follow_a_note_to_another_folder() {
        let change = moved(&["a b/Nota"], "Nota", "a b/Nota");
        assert_eq!(
            change.rewrite(
                "![x](adjuntos/x.png) [w](https://a.b) [y](#z) `![](adjuntos/x.png)`",
                "a b/Nota"
            ),
            Some((
                "![x](../adjuntos/x.png) [w](https://a.b) [y](#z) `![](adjuntos/x.png)`".into(),
                1
            ))
        );
        let change = moved(&["Nota"], "a b/c/Nota", "Nota");
        assert_eq!(
            change.rewrite("![](../../adjuntos/x.png) ![](<../y z.png>)", "Nota"),
            Some(("![](adjuntos/x.png) ![](<a%20b/y z.png>)".into(), 2))
        );
        // Renombrar sin cambiar de carpeta no las toca.
        let change = moved(&["a/Otra"], "a/Nota", "a/Otra");
        assert_eq!(change.rewrite("![](../x.png)", "a/Otra"), None);
    }

    #[test]
    fn a_moved_folder_takes_its_notes_and_links() {
        let ids = ["b/a/Plan", "b/a/sub/Y", "Plan", "Z"];
        let change = Move::folder("a".into(), "b/a".into(), Arc::new(names(&ids)));
        // Desde fuera hay que nombrar la carpeta igual que antes, y sigue valiendo.
        assert_eq!(change.rewrite("[[a/Plan]] [[Plan]]", "Z"), None);
        assert_eq!(
            change.rewrite("[[/a/Plan]]", "Z").map(|(text, _)| text),
            Some("[[a/Plan]]".into())
        );
        // Lo que no sale de la carpeta no cambia; lo de fuera se cuenta desde el sitio nuevo.
        assert_eq!(
            change.rewrite("![](../foto.png) ![](../../adjuntos/x.png)", "b/a/sub/Y"),
            Some(("![](../foto.png) ![](../../../adjuntos/x.png)".into(), 1))
        );
    }

    #[test]
    fn a_rename_that_takes_a_name_does_not_steal_its_links() {
        let change = moved(&["Plan", "a/Plan", "Y"], "Viejo", "Plan");
        assert_eq!(
            change.rewrite("[[Plan]] [[Viejo]]", "Y"),
            Some(("[[a/Plan]] [[Plan]]".into(), 2))
        );
    }

    #[test]
    fn merging_sends_links_to_the_note_that_absorbs() {
        let before = Arc::new(names(&["a/Año", "b/Ñu", "Otra"]));
        let change = Relocate::merge("b/Ñu".into(), "a/Año".into(), before);
        assert_eq!(
            change.rewrite("[[Ñu]] [[ñu#Hoy|hoy]] [[Otra]] [[#Arriba]]", "Otra", "Otra"),
            Some(("[[Año]] [[Año#Hoy|hoy]] [[Otra]] [[#Arriba]]".into(), 2))
        );
        // El texto absorbido enlazaba a sí mismo por su nombre: ahora es la otra nota.
        assert_eq!(
            change.rewrite("[[Ñu]] y [[#Arriba]]", "b/Ñu", "a/Año"),
            Some(("[[Año]] y [[#Arriba]]".into(), 1))
        );
        assert_eq!(change.link_to("Otra"), "Año");
    }

    #[test]
    fn extracting_keeps_links_pointing_where_they_did() {
        let before = Arc::new(names(&["a/Plan", "b/Plan", "a/Diario"]));
        let change = Relocate::extract("b/Trozo".into(), before);
        // Desde «a/» el «Plan» más cercano es «a/Plan»; desde «b/» sería otro.
        assert_eq!(
            change.rewrite("ver [[Plan]]", "a/Diario", "b/Trozo"),
            Some(("ver [[a/Plan]]".into(), 1))
        );
        assert_eq!(change.link_to("a/Diario"), "Trozo");
    }
}
