//! Paleta: abre notas por nombre o contenido y ejecuta cualquier acción desde el teclado.
use super::panes::Direction;
use super::*;

/// Límites de la lectura previa: una bóveda enorme no debe llenar la memoria.
const MAX_NOTES: usize = 20_000;
const MAX_NOTE_BYTES: u64 = 256 * 1024;
const MAX_TOTAL_BYTES: u64 = 48 * 1024 * 1024;
const MAX_HITS: usize = 40;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Command {
    NewNote,
    NewFolder,
    NewBase,
    NewTab,
    Map,
    Schema,
    SplitRight,
    SplitDown,
    Sidebar,
    Theme,
    Vaults,
    Settings,
    Memory,
    Sketch,
    Export(crate::export::Format),
    Today,
    Unique,
    FromTemplate,
    NewTemplate,
    SaveAsTemplate,
    EditTemplate,
    DeleteTemplate,
    NewType,
    FromType,
    EditType,
    TypeBase,
    RenameType,
    DeleteType,
    ExportCanvas,
    SyncCanvas,
    ImportFolder,
    ImportFile,
    Record,
    Highlights,
    Ask,
    Capture,
    NoteCard,
    FileCard,
    Random,
    CustomTitle,
    Focus,
    Outline,
    Bookmark,
    Merge,
    UndoMerge,
    Extract,
    BlockRef,
    Present,
    Lock,
    Properties,
    Journal,
    Timeline,
    SaveSpace,
    Spaces,
    DeleteSpace,
    Manual,
}

const COMMANDS: [(Command, &str, &str, &str); 58] = [
    (Command::NewNote, "note-plus", "Nueva hoja", "N"),
    (Command::Today, "calendar", "Hoja de hoy", "Mayús+D"),
    (Command::Journal, "calendar", "Diario continuo", "Mayús+J"),
    (Command::Timeline, "clock", "Historial de la hoja", ""),
    (Command::Manual, "book", "Manual de usuario", ""),
    (Command::Unique, "stamp", "Nueva hoja única", ""),
    (
        Command::FromTemplate,
        "note-plus",
        "Nueva hoja desde plantilla",
        "",
    ),
    (Command::NewTemplate, "note-plus", "Nueva plantilla", ""),
    (
        Command::SaveAsTemplate,
        "copy",
        "Convertir la hoja en plantilla",
        "",
    ),
    (Command::EditTemplate, "pencil", "Editar una plantilla", ""),
    (Command::DeleteTemplate, "trash", "Borrar una plantilla", ""),
    (Command::FromType, "hash", "Nueva hoja de un tipo", ""),
    (Command::NewType, "hash", "Nuevo tipo", ""),
    (Command::EditType, "pencil", "Editar un tipo", ""),
    (Command::TypeBase, "table", "Abrir la Base de un tipo", ""),
    (Command::RenameType, "pencil", "Renombrar un tipo", ""),
    (Command::DeleteType, "trash", "Borrar un tipo", ""),
    (
        Command::ExportCanvas,
        "export",
        "Exportar tablero a JSON Canvas (Obsidian)",
        "",
    ),
    (
        Command::SyncCanvas,
        "restart",
        "Sincronizar tablero con Obsidian (.canvas), o dejar de hacerlo",
        "",
    ),
    (
        Command::ImportFolder,
        "folder",
        "Importar una carpeta (Obsidian, Bear, Notion, Markdown), o parar",
        "",
    ),
    (
        Command::ImportFile,
        "restore",
        "Importar un archivo (.zip, .bear2bk, .enex), o parar",
        "",
    ),
    (
        Command::Record,
        "mic",
        "Grabar audio en la hoja, o parar",
        "",
    ),
    (
        Command::Highlights,
        "pencil",
        "Pasar los subrayados de un PDF a una hoja",
        "",
    ),
    (Command::Ask, "spark", "Preguntar a la rama o resumirla", ""),
    (Command::Capture, "pencil", "Captura rápida", ""),
    (Command::NoteCard, "note", "Añadir hoja al tablero", ""),
    (
        Command::FileCard,
        "image",
        "Añadir PDF o imagen al tablero",
        "",
    ),
    (Command::Random, "shuffle", "Abrir una hoja al azar", ""),
    (
        Command::CustomTitle,
        "pencil",
        "Poner un título propio a la hoja",
        "",
    ),
    (
        Command::NewFolder,
        "folder-plus",
        "Nueva carpeta",
        "Mayús+N",
    ),
    (Command::NewTab, "plus", "Nueva pestaña", "T"),
    (Command::Map, "graph", "Mapa de hojas", "G"),
    (Command::Schema, "table", "Diagrama SQL", "Mayús+G"),
    (Command::NewBase, "table", "Nueva Base", ""),
    (
        Command::SplitRight,
        "split-right",
        "Dividir a la derecha",
        "",
    ),
    (Command::SplitDown, "split-down", "Dividir abajo", ""),
    (
        Command::Sidebar,
        "sidebar",
        "Mostrar u ocultar la barra lateral",
        "\\",
    ),
    (
        Command::Theme,
        "sun",
        "Cambiar entre tema claro y oscuro",
        "",
    ),
    (Command::Memory, "tree", "Consultar memorias", "Mayús+F"),
    (Command::Outline, "outline", "Esquema de la hoja", "Mayús+O"),
    (
        Command::Bookmark,
        "bookmark",
        "Añadir a marcadores",
        "Mayús+B",
    ),
    (Command::Focus, "focus", "Modo foco", "Mayús+M"),
    (Command::Present, "monitor", "Presentar la hoja", ""),
    (Command::Merge, "note", "Fusionar con otra hoja…", ""),
    (
        Command::UndoMerge,
        "clock",
        "Deshacer la última fusión de hojas",
        "",
    ),
    (
        Command::Extract,
        "note-plus",
        "Extraer la selección a otra hoja",
        "Mayús+E",
    ),
    (
        Command::BlockRef,
        "link",
        "Copiar referencia del bloque",
        "",
    ),
    (Command::Sketch, "pencil", "Insertar dibujo", ""),
    (
        Command::Export(crate::export::Format::Pdf),
        "export",
        "Exportar la hoja a PDF",
        "",
    ),
    (
        Command::Export(crate::export::Format::Word),
        "export",
        "Exportar la hoja a Word",
        "",
    ),
    (
        Command::Export(crate::export::Format::Html),
        "export",
        "Exportar la hoja a HTML",
        "",
    ),
    (Command::Lock, "key", "Bloquear ahora", ""),
    (Command::Properties, "list", "Propiedades de la rama", ""),
    (
        Command::Spaces,
        "split-right",
        "Cambiar de espacio de trabajo",
        "",
    ),
    (
        Command::SaveSpace,
        "split-right",
        "Guardar espacio de trabajo…",
        "",
    ),
    (
        Command::DeleteSpace,
        "trash",
        "Borrar un espacio de trabajo",
        "",
    ),
    (Command::Vaults, "vault", "Administrar ramas", ""),
    (Command::Settings, "settings", "Configuración", ","),
];

struct Doc {
    path: PathBuf,
    name: String,
    folder: String,
    /// El nombre del archivo, sin tildes ni mayúsculas.
    folded: Vec<char>,
    /// El título propio, si lo tiene, igual: también se busca por él.
    folded_title: Option<Vec<char>>,
    text: String,
    folded_text: String,
    modified: Option<std::time::SystemTime>,
}

enum Hit {
    Note(usize, Option<String>),
    Command(usize),
    Create(String),
    /// Una plantilla con la que crear una nota.
    Template(usize),
    /// Orden de un plugin: plugin, id, etiqueta y atajo.
    Plugin(String, String, String, Option<String>),
    /// Una propiedad de la bóveda (índice en la lista de la elección).
    Property(usize),
    /// Renombrar la propiedad elegida a este nombre.
    Rename(String),
    /// Un espacio de trabajo guardado (índice en la lista de la elección).
    Space(usize),
    /// Guardar la disposición de ahora con este nombre.
    SaveSpace(String),
    /// Crear una plantilla vacía con este nombre.
    NewTemplate(String),
    /// Crear un tipo con este nombre.
    NewType(String),
}

/// Para qué se elige una plantilla en la paleta.
#[derive(Clone)]
pub(super) enum TemplateUse {
    /// Crear una nota con ella en esta carpeta.
    Create(PathBuf),
    /// Abrirla para cambiarla.
    Edit,
    /// Enviarla a la papelera.
    Delete,
    /// Crear una nota de un tipo en esta carpeta.
    TypeNote(PathBuf),
    /// Abrir un tipo para cambiarlo.
    TypeEdit,
    /// Abrir la Base de un tipo.
    TypeBase,
    /// Cambiar el nombre de un tipo.
    TypeRename,
    /// Enviar un tipo a la papelera.
    TypeDelete,
}

impl TemplateUse {
    /// Si se elige entre los tipos y no entre las plantillas.
    fn types(&self) -> bool {
        matches!(
            self,
            Self::TypeNote(_)
                | Self::TypeEdit
                | Self::TypeBase
                | Self::TypeRename
                | Self::TypeDelete
        )
    }
}

pub(super) struct Palette {
    pub field: Entity<input::TextInput>,
    previous: Option<FocusHandle>,
    docs: Option<Vec<Doc>>,
    hits: Vec<Hit>,
    selected: usize,
    scroll: ScrollHandle,
    /// Eligiendo plantilla: para qué y las plantillas que hay.
    templates: Option<(TemplateUse, Vec<crate::journal::Template>)>,
    /// Eligiendo con qué fusionar una nota, o el nombre de la que saldrá de una selección.
    pub(super) pick: Option<super::reshaping::Pick>,
    _edits: Subscription,
}

/// Minúsculas sin tildes, carácter a carácter: los índices siguen coincidiendo.
pub(crate) fn fold(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        _ => c,
    }
}

/// Puntúa una subsecuencia. Premia letras seguidas y comienzos de palabra.
pub(crate) fn score(query: &[char], target: &[char]) -> Option<i32> {
    let mut total = 0;
    let mut at = 0;
    let mut last = None;
    for &c in query.iter().filter(|c| !c.is_whitespace()) {
        let found = at + target[at..].iter().position(|t| *t == c)?;
        let starts_word = found == 0 || !target[found - 1].is_alphanumeric();
        total += if last.is_some_and(|l: usize| l + 1 == found) {
            12
        } else if starts_word {
            10
        } else {
            1
        };
        total -= (found - at).min(6) as i32;
        last = Some(found);
        at = found + 1;
    }
    Some(total - (target.len() / 8) as i32)
}

/// Fragmento de una línea alrededor de la primera coincidencia.
fn snippet(doc: &Doc, query: &str) -> Option<String> {
    let byte = doc.folded_text.find(query)?;
    let at = doc.folded_text[..byte].chars().count();
    let chars: Vec<char> = doc
        .text
        .chars()
        .skip(at.saturating_sub(40))
        .take(40.min(at) + 100)
        .collect();
    let hit = at.min(40);
    let start = chars[..hit]
        .iter()
        .rposition(|c| *c == '\n')
        .map_or(0, |i| i + 1);
    let end = chars[hit..]
        .iter()
        .position(|c| *c == '\n')
        .map_or(chars.len(), |i| hit + i);
    let cut = start == 0 && at > 40;
    let line: String = chars[start..end].iter().collect();
    // Las marcas de título, lista, tarea o cita no dicen nada en el resultado.
    let line = line
        .trim()
        .trim_start_matches(['#', '>', '-', '*', '+', ' ']);
    let line = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .find_map(|mark| line.strip_prefix(mark))
        .unwrap_or(line);
    Some(format!("{}{line}", if cut { "…" } else { "" }))
}

fn scan(root: &Path) -> Vec<Doc> {
    let mut docs = Vec::new();
    let mut pending = vec![root.to_owned()];
    let mut budget = MAX_TOTAL_BYTES;
    while let Some(dir) = pending.pop() {
        // Una carpeta ilegible no impide buscar en las demás.
        for entry in list(&dir).unwrap_or_default() {
            if entry.folder {
                pending.push(entry.path);
                continue;
            }
            if docs.len() == MAX_NOTES {
                return docs;
            }
            let meta = fs::metadata(&entry.path).ok();
            let size = meta.as_ref().map_or(u64::MAX, fs::Metadata::len);
            // Esperar a la nube dejaría la búsqueda en blanco: esas notas salen por nombre.
            let here = meta.as_ref().is_some_and(|meta| !storage::remote(meta));
            // Un SQL sale por su nombre (con la extensión, para buscar «.sql»): no se lee.
            let sql = crate::sql::is_sql(&entry.path) || crate::bases::is_base(&entry.path);
            let text =
                if here && !sql && !is_canvas(&entry.path) && size <= MAX_NOTE_BYTES.min(budget) {
                    budget -= size;
                    fs::read_to_string(&entry.path).unwrap_or_default()
                } else {
                    String::new()
                };
            let name = if sql {
                entry.path.file_name()
            } else {
                entry.path.file_stem()
            };
            let name = name.unwrap_or_default().to_string_lossy().into_owned();
            let title = crate::workspace::header::title_of(&text).map(|t| t.to_string());
            docs.push(Doc {
                folder: crumbs(root, &entry.path).join(" / "),
                folded: name.chars().map(fold).collect(),
                folded_title: title.as_ref().map(|t| t.chars().map(fold).collect()),
                folded_text: text.chars().map(fold).collect(),
                modified: meta.and_then(|m| m.modified().ok()),
                path: entry.path,
                name: title.unwrap_or(name),
                text,
            });
        }
    }
    docs.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.path.cmp(&b.path))
    });
    docs
}

fn search(docs: &[Doc], query: &str) -> Vec<Hit> {
    let query = query.trim();
    if query.is_empty() {
        return (0..docs.len().min(6))
            .map(|i| Hit::Note(i, None))
            .chain((0..COMMANDS.len()).map(Hit::Command))
            .collect();
    }
    // «#etiqueta» busca las notas que la llevan, subetiquetas incluidas.
    if let Some(tag) = query
        .strip_prefix('#')
        .filter(|tag| crate::tags::valid(tag))
    {
        return docs
            .iter()
            .enumerate()
            .filter(|(_, doc)| {
                crate::tags::all(&doc.text)
                    .iter()
                    .any(|t| crate::tags::within(t, tag))
            })
            .take(MAX_HITS)
            .map(|(i, _)| Hit::Note(i, Some(format!("#{tag}"))))
            .collect();
    }
    let folded: Vec<char> = query.chars().map(fold).collect();
    let needle: String = folded.iter().collect();
    let mut named: Vec<_> = docs
        .iter()
        .enumerate()
        .filter_map(|(i, doc)| {
            let by_title = doc.folded_title.as_ref().and_then(|t| score(&folded, t));
            Some((score(&folded, &doc.folded).max(by_title)?, i))
        })
        .collect();
    named.sort_by_key(|(points, i)| (std::cmp::Reverse(*points), *i));
    let mut hits: Vec<_> = named
        .iter()
        .take(MAX_HITS / 2)
        .map(|(_, i)| Hit::Note(*i, None))
        .collect();
    for (i, (_, _, label, _)) in COMMANDS.iter().enumerate() {
        let label: String = label.chars().map(fold).collect();
        // Las órdenes piden el comienzo de una palabra: no deben tapar a las notas.
        if label.split(' ').any(|word| word.starts_with(&needle)) || label.starts_with(&needle) {
            hits.push(Hit::Command(i));
        }
    }
    if folded.len() >= 3 {
        for (i, doc) in docs.iter().enumerate() {
            if hits.len() >= MAX_HITS {
                break;
            }
            if named.iter().take(MAX_HITS / 2).any(|(_, n)| *n == i) {
                continue;
            }
            if let Some(line) = snippet(doc, &needle) {
                hits.push(Hit::Note(i, Some(line)));
            }
        }
    }
    if controls::note_name(query).is_ok() && !docs.iter().any(|doc| doc.folded == folded) {
        hits.push(Hit::Create(query.to_owned()));
    }
    hits
}

impl Workspace {
    pub(super) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_palette_with("", window, cx);
    }

    /// Abre la paleta con `query` ya escrito (y seleccionado, para teclear encima).
    pub(crate) fn open_palette_with(
        &mut self,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette.is_some() && query.is_empty() {
            self.close_palette(window, cx);
            return;
        }
        if self.blocked() {
            return;
        }
        self.menu = None;
        self.explorer.dismiss();
        if self.palette.is_some() {
            self.close_palette(window, cx);
        }
        let field = cx.new(|cx| {
            let mut field = input::with_name(cx, query.to_string());
            field.placeholder = "Busca una hoja, un texto o una acción".into();
            field.bare = true;
            field
        });
        let edits = cx.subscribe(&field, |view, _, _: &input::Edited, cx| {
            view.refresh_palette(cx)
        });
        let previous = window.focused(cx);
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.palette = Some(Palette {
            field,
            previous,
            docs: None,
            hits: search(&[], query),
            selected: 0,
            scroll: ScrollHandle::new(),
            templates: None,
            pick: None,
            _edits: edits,
        });
        cx.notify();
        let root = self.vault.path.clone();
        let job = cx.background_executor().spawn(async move { scan(&root) });
        cx.spawn(async move |this, cx| {
            let docs = job.await;
            this.update(cx, |view, cx| {
                if let Some(palette) = &mut view.palette {
                    palette.docs = Some(docs);
                    view.refresh_palette(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// La paleta en modo plantilla: elegir una y la nota nace en `dir` con su texto.
    pub(super) fn choose_template(
        &mut self,
        dir: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_template(TemplateUse::Create(dir), window, cx);
    }

    /// La paleta con las plantillas de la bóveda, para crear con una, abrirla o borrarla.
    pub(super) fn pick_template(
        &mut self,
        purpose: TemplateUse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.blocked() {
            return;
        }
        if self.palette.is_some() {
            self.close_palette(window, cx);
        }
        self.menu = None;
        self.explorer.dismiss();
        // Un tipo se elige igual que una plantilla: un nombre y su archivo.
        let templates = if purpose.types() {
            self.types
                .iter()
                .map(|t| crate::journal::Template {
                    name: t.name.clone(),
                    path: t.path.clone(),
                })
                .collect()
        } else {
            crate::journal::templates(&self.vault.path, &crate::journal::Kit::current())
        };
        let field = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = match purpose {
                TemplateUse::Create(_) => "Elige una plantilla",
                TemplateUse::Edit => "Plantilla que abrir para cambiarla",
                TemplateUse::Delete => "Plantilla que enviar a la papelera",
                TemplateUse::TypeNote(_) => "Elige el tipo de la hoja",
                TemplateUse::TypeEdit => "Tipo que abrir para cambiarlo",
                TemplateUse::TypeBase => "Tipo cuya Base abrir",
                TemplateUse::TypeRename => "Tipo al que cambiar el nombre",
                TemplateUse::TypeDelete => "Tipo que enviar a la papelera",
            }
            .into();
            field.bare = true;
            field
        });
        let edits = cx.subscribe(&field, |view, _, _: &input::Edited, cx| {
            view.refresh_palette(cx)
        });
        let previous = window.focused(cx);
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.palette = Some(Palette {
            field,
            previous,
            docs: None,
            hits: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            templates: Some((purpose, templates)),
            pick: None,
            _edits: edits,
        });
        self.refresh_palette(cx);
    }

    pub(super) fn refresh_palette(&mut self, cx: &mut Context<Self>) {
        if let Some(palette) = &mut self.palette
            && let Some((_, templates)) = &palette.templates
        {
            let query: Vec<char> = palette
                .field
                .read(cx)
                .content
                .trim()
                .chars()
                .map(fold)
                .collect();
            let mut found: Vec<_> = templates
                .iter()
                .enumerate()
                .filter_map(|(i, t)| {
                    let name: Vec<char> = t.name.chars().map(fold).collect();
                    Some((score(&query, &name)?, i))
                })
                .collect();
            found.sort_by_key(|(points, i)| (std::cmp::Reverse(*points), *i));
            palette.hits = found.into_iter().map(|(_, i)| Hit::Template(i)).collect();
            palette.selected = 0;
            palette.scroll.scroll_to_item(0);
            cx.notify();
            return;
        }
        let has_sql = self.palette.is_some() && self.vault_has_sql(cx);
        if let Some(palette) = &mut self.palette {
            let query = palette.field.read(cx).content.clone();
            palette.hits = search(palette.docs.as_deref().unwrap_or_default(), &query);
            // El diagrama solo se ofrece en bóvedas con archivos SQL.
            if !has_sql {
                let schema = COMMANDS.iter().position(|c| c.0 == Command::Schema);
                palette
                    .hits
                    .retain(|hit| !matches!(hit, Hit::Command(i) if Some(*i) == schema));
            }
            // Las órdenes de los plugins, con el mismo criterio que las propias.
            let needle: String = query.trim().chars().map(fold).collect();
            let commands = cx
                .try_global::<crate::plugins::registry::Registry>()
                .map(|r| r.commands())
                .unwrap_or_default();
            for (plugin, command) in commands {
                let label: String = command.label.chars().map(fold).collect();
                if needle.is_empty()
                    || label.starts_with(&needle)
                    || label.split(' ').any(|word| word.starts_with(&needle))
                {
                    palette
                        .hits
                        .push(Hit::Plugin(plugin, command.id, command.label, command.keys));
                }
            }
            // Hasta leer la bóveda no se sabe si la nota ya existe.
            if palette.docs.is_none() {
                palette.hits.retain(|hit| !matches!(hit, Hit::Create(_)));
            }
            // Eligiendo para fusionar, solo otras notas; para extraer, solo el nombre escrito.
            match &palette.pick {
                Some(super::reshaping::Pick::Properties(keys)) => {
                    let needle: String = query.trim().chars().map(fold).collect();
                    palette.hits = keys
                        .iter()
                        .enumerate()
                        .filter(|(_, k)| {
                            k.key
                                .chars()
                                .map(fold)
                                .collect::<String>()
                                .contains(&needle)
                        })
                        .map(|(i, _)| Hit::Property(i))
                        .collect();
                }
                Some(super::reshaping::Pick::Spaces(list, _)) => {
                    let needle: String = query.trim().chars().map(fold).collect();
                    palette.hits = list
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| {
                            s.name
                                .chars()
                                .map(fold)
                                .collect::<String>()
                                .contains(&needle)
                        })
                        .map(|(i, _)| Hit::Space(i))
                        .collect();
                }
                Some(super::reshaping::Pick::SaveSpace) => {
                    let name = query.trim();
                    palette.hits = (!name.is_empty())
                        .then(|| Hit::SaveSpace(name.to_owned()))
                        .into_iter()
                        .collect();
                }
                Some(super::reshaping::Pick::NewTemplate) => {
                    let name = query.trim();
                    palette.hits = (!name.is_empty())
                        .then(|| Hit::NewTemplate(name.to_owned()))
                        .into_iter()
                        .collect();
                }
                Some(super::reshaping::Pick::NewType) => {
                    let name = query.trim().trim_start_matches('#');
                    palette.hits = (!name.is_empty())
                        .then(|| Hit::NewType(name.to_owned()))
                        .into_iter()
                        .collect();
                }
                Some(super::reshaping::Pick::RenameProperty(key)) => {
                    let name = query.trim();
                    palette.hits = (!name.is_empty() && name != key)
                        .then(|| Hit::Rename(name.to_owned()))
                        .into_iter()
                        .collect();
                }
                Some(super::reshaping::Pick::RenameType(old)) => {
                    let name = query.trim().trim_start_matches('#');
                    palette.hits = (!name.is_empty() && name != old)
                        .then(|| Hit::Rename(name.to_owned()))
                        .into_iter()
                        .collect();
                }
                Some(super::reshaping::Pick::Card(board)) => {
                    let docs = palette.docs.as_deref().unwrap_or_default();
                    palette.hits.retain(
                        |hit| matches!(hit, Hit::Note(doc, _) if docs[*doc].path != *board),
                    );
                }
                Some(super::reshaping::Pick::Merge(gone)) => {
                    let docs = palette.docs.as_deref().unwrap_or_default();
                    palette.hits.retain(|hit| {
                        matches!(hit, Hit::Note(doc, _)
                            if docs[*doc].path != *gone
                                && docs[*doc].path.extension().is_some_and(|e| e == "md"))
                    });
                }
                Some(super::reshaping::Pick::Extract(source, _)) => {
                    // Una nota nueva con ese nombre o, si ya hay notas que se llaman así,
                    // cualquiera de ellas: el trozo se añade al final.
                    let name = query.trim();
                    let docs = palette.docs.as_deref().unwrap_or_default();
                    let folded: Vec<char> = name.chars().map(fold).collect();
                    let mut named: Vec<_> = docs
                        .iter()
                        .enumerate()
                        .filter(|(_, doc)| {
                            doc.path != *source && doc.path.extension().is_some_and(|e| e == "md")
                        })
                        .filter_map(|(i, doc)| Some((score(&folded, &doc.folded)?, i)))
                        .collect();
                    named.sort_by_key(|(points, i)| (std::cmp::Reverse(*points), *i));
                    let dir = source.parent();
                    let taken = docs.iter().any(|doc| {
                        doc.path.parent() == dir
                            && doc.name.chars().map(fold).eq(name.chars().map(fold))
                    });
                    palette.hits = (!name.is_empty() && !taken)
                        .then(|| Hit::Create(name.to_owned()))
                        .into_iter()
                        .chain(
                            named
                                .into_iter()
                                .take(if name.is_empty() { 0 } else { 8 })
                                .map(|(_, i)| Hit::Note(i, None)),
                        )
                        .collect();
                }
                None => {}
            }
            palette.selected = 0;
            palette.scroll.scroll_to_item(0);
            cx.notify();
        }
    }

    pub(super) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(palette) = self.palette.take() {
            window.focus(palette.previous.as_ref().unwrap_or(&self.focus), cx);
            cx.notify();
        }
    }

    pub(super) fn palette_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(palette) = &mut self.palette else {
            return false;
        };
        let command = key.modifiers.secondary(cx);
        let count = palette.hits.len();
        match key.key.as_str() {
            "escape" => self.close_palette(window, cx),
            "k" | "p" if command => self.close_palette(window, cx),
            "enter" => {
                let index = palette.selected;
                self.run_hit(index, command, window, cx)
            }
            "up" | "down" if count > 0 => {
                let step = if key.key == "up" { count - 1 } else { 1 };
                palette.selected = (palette.selected + step) % count;
                palette.scroll.scroll_to_item(palette.selected);
                cx.notify();
            }
            // El resto de atajos espera a que la paleta se cierre.
            _ => return command || key.key == "tab",
        }
        true
    }

    fn run_hit(&mut self, index: usize, tab: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(palette) = &self.palette else { return };
        match palette.hits.get(index) {
            Some(Hit::Note(doc, _)) => {
                let path = palette.docs.as_ref().unwrap()[*doc].path.clone();
                match &palette.pick {
                    Some(super::reshaping::Pick::Merge(gone)) => {
                        let gone = gone.clone();
                        self.close_palette(window, cx);
                        self.merge_notes(gone, path, window, cx);
                        return;
                    }
                    Some(super::reshaping::Pick::Extract(source, range)) => {
                        let (source, range) = (source.clone(), range.clone());
                        self.close_palette(window, cx);
                        self.extract_into(source, range, path, window, cx);
                        return;
                    }
                    Some(super::reshaping::Pick::Card(_)) => {
                        self.close_palette(window, cx);
                        self.add_note_card(&path, cx);
                        return;
                    }
                    _ => {}
                }
                self.close_palette(window, cx);
                if tab {
                    self.open_in_tab(path, window, cx);
                } else {
                    self.navigate(Navigation::Open(path), window, cx);
                }
            }
            Some(Hit::Command(command)) => {
                let command = COMMANDS[*command].0;
                self.close_palette(window, cx);
                self.run(command, window, cx);
            }
            Some(Hit::Template(i)) => {
                let Some((purpose, templates)) = &palette.templates else {
                    return;
                };
                let (purpose, template) = (purpose.clone(), templates[*i].path.clone());
                let name = templates[*i].name.clone();
                self.close_palette(window, cx);
                match purpose {
                    TemplateUse::Create(dir) => self.create_from(dir, template, window, cx),
                    TemplateUse::Edit => self.open_in_tab(template, window, cx),
                    TemplateUse::Delete | TemplateUse::TypeDelete => {
                        self.ask_trash(vec![template], window, cx)
                    }
                    TemplateUse::TypeNote(dir) => self.create_from(dir, template, window, cx),
                    TemplateUse::TypeEdit => self.open_in_tab(template, window, cx),
                    TemplateUse::TypeBase => self.open_type_base(template, window, cx),
                    TemplateUse::TypeRename => {
                        self.open_pick(super::reshaping::Pick::RenameType(name), window, cx)
                    }
                }
            }
            Some(Hit::NewType(name)) => {
                let name = name.clone();
                self.close_palette(window, cx);
                self.new_type(name, window, cx);
            }
            Some(Hit::NewTemplate(name)) => {
                let name = name.clone();
                self.close_palette(window, cx);
                self.new_template(name, window, cx);
            }
            Some(Hit::Create(name)) => {
                let name = name.clone();
                if let Some(super::reshaping::Pick::Extract(source, range)) = &palette.pick {
                    let (source, range) = (source.clone(), range.clone());
                    self.close_palette(window, cx);
                    self.extract_to(source, range, name, window, cx);
                    return;
                }
                self.close_palette(window, cx);
                self.create_named(name, window, cx);
            }
            Some(Hit::Plugin(plugin, id, _, _)) => {
                let (plugin, id) = (plugin.clone(), id.clone());
                self.close_palette(window, cx);
                let context = self.plugin_context();
                self.run_plugin_command(plugin, id, context, window, cx);
            }
            Some(Hit::Property(i)) => {
                if let Some(super::reshaping::Pick::Properties(keys)) = &palette.pick
                    && let Some(key) = keys.get(*i)
                {
                    let key = key.key.clone();
                    self.open_pick(super::reshaping::Pick::RenameProperty(key), window, cx);
                }
            }
            Some(Hit::Space(i)) => {
                if let Some(super::reshaping::Pick::Spaces(list, delete)) = &palette.pick
                    && let Some(space) = list.get(*i)
                {
                    let (space, delete) = (space.clone(), *delete);
                    self.close_palette(window, cx);
                    if delete {
                        self.remove_space(space.name, cx);
                    } else {
                        self.navigate(Navigation::Space(Box::new(space.shape)), window, cx);
                    }
                }
            }
            Some(Hit::SaveSpace(name)) => {
                let name = name.clone();
                self.close_palette(window, cx);
                self.save_space(name, cx);
            }
            Some(Hit::Rename(to)) => {
                if let Some(super::reshaping::Pick::RenameType(from)) = &palette.pick {
                    let (from, to) = (from.clone(), to.clone());
                    self.close_palette(window, cx);
                    self.rename_type(from, to, window, cx);
                    return;
                }
                if let Some(super::reshaping::Pick::RenameProperty(from)) = &palette.pick {
                    let (from, to) = (from.clone(), to.clone());
                    self.close_palette(window, cx);
                    self.rename_property(from, to, window, cx);
                }
            }
            None => {}
        }
    }

    pub(super) fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.panes.active;
        let root = self.vault.path.clone();
        match command {
            Command::NewNote => {
                let dir = self.focus_dir(cx);
                self.start_create(pane, dir, false, window, cx)
            }
            Command::NewFolder => {
                let dir = self.focus_dir(cx);
                self.start_create(pane, dir, true, window, cx)
            }
            Command::NewBase => self.new_base(self.focus_dir(cx), window, cx),
            Command::NewTab => {
                self.panes.add(pane);
                window.focus(&self.focus, cx);
            }
            Command::Map => self.open_map(pane, window, cx),
            Command::Schema => {
                let folder = self
                    .panes
                    .current()
                    .path()
                    .filter(|p| crate::sql::is_sql(p));
                let folder = folder.map(|path| {
                    match path.parent().and_then(|dir| dir.strip_prefix(&root).ok()) {
                        Some(dir) if !dir.as_os_str().is_empty() => {
                            crate::sql::vault::Folder::Path(dir.to_owned())
                        }
                        _ => crate::sql::vault::Folder::Root,
                    }
                });
                self.open_tables(pane, folder.unwrap_or_default(), window, cx);
            }
            Command::SplitRight => self.split(pane, Direction::Right),
            Command::SplitDown => self.split(pane, Direction::Down),
            Command::Sidebar => {
                self.collapsed = !self.collapsed;
                let (to, time) = if self.collapsed { (0., 190) } else { (1., 260) };
                self.motion.side.go(to, time);
                storage::remember(cx, "collapsed", self.collapsed.into());
            }
            Command::Theme => theme::toggle(cx),
            Command::Memory => self.open_lookup(window, cx),
            Command::Sketch => {
                if let Some(editor) = self.panes.current().editor.clone() {
                    editor.update(cx, |editor, cx| editor.add_sketch(window, cx));
                }
            }
            Command::Vaults => self.manage(window, cx),
            Command::Settings => crate::settings::open(cx),
            Command::Export(format) => self.export_current(format, cx),
            Command::Today => self.open_today(window, cx),
            Command::Unique => self.new_unique(window, cx),
            Command::FromTemplate => self.choose_template(self.focus_dir(cx), window, cx),
            Command::NewTemplate => self.open_pick(super::reshaping::Pick::NewTemplate, window, cx),
            Command::SaveAsTemplate => match self.panes.current().path().map(Path::to_owned) {
                Some(path) => self.save_as_template(path, window, cx),
                None => self.announce("Abre la hoja que quieras convertir en plantilla.", cx),
            },
            Command::EditTemplate => self.pick_template(TemplateUse::Edit, window, cx),
            Command::DeleteTemplate => self.pick_template(TemplateUse::Delete, window, cx),
            Command::NewType => self.open_pick(super::reshaping::Pick::NewType, window, cx),
            Command::FromType => self.pick_template(TemplateUse::TypeNote(root), window, cx),
            Command::EditType => self.pick_template(TemplateUse::TypeEdit, window, cx),
            Command::TypeBase => self.pick_template(TemplateUse::TypeBase, window, cx),
            Command::RenameType => self.pick_template(TemplateUse::TypeRename, window, cx),
            Command::DeleteType => self.pick_template(TemplateUse::TypeDelete, window, cx),
            Command::ExportCanvas => self.export_canvas(cx),
            Command::SyncCanvas => self.sync_canvas(cx),
            Command::ImportFolder => self.import(true, window, cx),
            Command::ImportFile => self.import(false, window, cx),
            Command::Record => self.toggle_recording(window, cx),
            Command::Highlights => self.gather_highlights(window, cx),
            Command::Ask => self.open_ask(window, cx),
            Command::Capture => crate::capture::open(false, cx),
            Command::NoteCard => self.start_note_card(window, cx),
            Command::FileCard => self.start_file_card(cx),
            Command::Random => self.open_random(window, cx),
            Command::CustomTitle => self.start_custom_title(window, cx),
            Command::Focus => self.toggle_focus(window, cx),
            Command::Outline => self.toggle_outline(cx),
            Command::Bookmark => self.bookmark_current(cx),
            Command::Merge => self.start_merge(window, cx),
            Command::UndoMerge => self.undo_merge(window, cx),
            Command::Extract => self.start_extract(window, cx),
            Command::BlockRef => self.copy_block_ref(window, cx),
            Command::Present => self.start_slides(window, cx),
            Command::Properties => self.start_properties(window, cx),
            Command::Journal => self.open_journal(pane, window, cx),
            Command::Timeline => self.open_timeline(cx),
            Command::Manual => crate::manual::open(cx),
            Command::SaveSpace => self.open_pick(super::reshaping::Pick::SaveSpace, window, cx),
            Command::Spaces | Command::DeleteSpace => {
                let list = self.saved_spaces();
                if list.is_empty() {
                    self.announce(
                        "Aún no hay espacios guardados: usa «Guardar espacio de trabajo…».",
                        cx,
                    );
                } else {
                    let delete = matches!(command, Command::DeleteSpace);
                    let pick = super::reshaping::Pick::Spaces(std::rc::Rc::new(list), delete);
                    self.open_pick(pick, window, cx);
                }
            }
            Command::Lock => {
                let set = storage::data()
                    .ok()
                    .and_then(|d| crate::lock::load(&d))
                    .is_some();
                if set {
                    crate::lockscreen::lock_now(cx);
                } else {
                    self.announce(
                        "Aún no hay contraseña: ponla en Configuración › Ramas y rendimiento.",
                        cx,
                    );
                }
            }
        }
        cx.notify();
    }

    pub(super) fn palette_view(&self, palette: &Palette, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let query = palette.field.read(cx).content.trim().to_owned();
        let mut list = div()
            .id("hits")
            .role(Role::Group)
            .aria_label("Resultados")
            .max_h(px(380.))
            .overflow_y_scroll()
            .track_scroll(&palette.scroll)
            .p(px(6.))
            .flex()
            .flex_col();
        for (index, hit) in palette.hits.iter().enumerate() {
            let on = index == palette.selected;
            let (icon, title, detail, keys) = match hit {
                Hit::Note(doc, line) => {
                    let doc = &palette.docs.as_ref().unwrap()[*doc];
                    (
                        "note",
                        doc.name.clone(),
                        line.clone().unwrap_or_else(|| doc.folder.clone()),
                        None,
                    )
                }
                Hit::Command(i) => {
                    let (_, icon, label, key) = COMMANDS[*i];
                    (
                        icon,
                        label.to_owned(),
                        String::new(),
                        (!key.is_empty()).then(|| ui::keys(key)),
                    )
                }
                Hit::Template(i) => (
                    "note-plus",
                    palette
                        .templates
                        .as_ref()
                        .map(|(_, all)| all[*i].name.clone())
                        .unwrap_or_default(),
                    "Plantilla".to_owned(),
                    None,
                ),
                Hit::Create(name) => (
                    "note-plus",
                    format!("Crear la hoja «{name}»"),
                    String::new(),
                    None,
                ),
                Hit::Plugin(plugin, _, label, keys) => {
                    ("spark", label.clone(), plugin.clone(), keys.clone())
                }
                Hit::Property(i) => match &palette.pick {
                    Some(super::reshaping::Pick::Properties(keys)) => {
                        let k = &keys[*i];
                        let mixed = if k.kinds.len() > 1 {
                            " · tipos mezclados"
                        } else {
                            ""
                        };
                        (
                            k.kind.icon(),
                            k.key.clone(),
                            format!(
                                "{} {} · {}{mixed}",
                                k.notes,
                                if k.notes == 1 { "hoja" } else { "hojas" },
                                k.kind.name()
                            ),
                            None,
                        )
                    }
                    _ => ("list", String::new(), String::new(), None),
                },
                Hit::Space(i) => match &palette.pick {
                    Some(super::reshaping::Pick::Spaces(list, delete)) => {
                        let space = &list[*i];
                        (
                            if *delete { "trash" } else { "split-right" },
                            space.name.clone(),
                            crate::spaces::summary(&space.shape),
                            None,
                        )
                    }
                    _ => ("split-right", String::new(), String::new(), None),
                },
                Hit::SaveSpace(name) => (
                    "split-right",
                    format!("Guardar como «{name}»"),
                    String::new(),
                    None,
                ),
                Hit::NewTemplate(name) => (
                    "note-plus",
                    format!("Crear la plantilla «{name}»"),
                    String::new(),
                    None,
                ),
                Hit::NewType(name) => (
                    "hash",
                    format!("Crear el tipo #{name}"),
                    String::new(),
                    None,
                ),
                Hit::Rename(name) => (
                    "pencil",
                    format!("Renombrar a «{name}» en todas las hojas"),
                    String::new(),
                    None,
                ),
            };
            let hover = t.hover;
            list = list.child(
                div()
                    .id(("hit", index))
                    .role(Role::Button)
                    .aria_label(title.clone())
                    .aria_selected(on)
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .h(px(38.))
                    .px(px(10.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(t.accent_soft))
                    .when(!on, |d| d.child(motion::hover(hover, 6.)))
                    .child(ui::icon(
                        icon,
                        17.,
                        if on { t.accent_text } else { t.muted },
                    ))
                    .child(div().flex_none().max_w(px(330.)).truncate().child(title))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(t.muted)
                            .child(detail),
                    )
                    .children(keys.map(|k| ui::kbd(k, t)))
                    .when(on && matches!(hit, Hit::Note(..)), |d| {
                        d.child(ui::icon("enter", 15., t.muted))
                    })
                    .on_click(cx.listener(move |v, event: &ClickEvent, w, cx| {
                        let tab = event.modifiers().secondary(cx);
                        v.run_hit(index, tab, w, cx)
                    })),
            );
        }
        let card = ui::menu(t)
            .p_0()
            .w(px(600.))
            .max_w_full()
            .rounded(t.round(12.))
            .overflow_hidden()
            .on_mouse_down_out(cx.listener(|v, _, w, cx| v.close_palette(w, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .px(px(16.))
                    .h(px(50.))
                    .border_b_1()
                    .border_color(t.line)
                    .text_size(px(15.5))
                    .child(ui::icon("search", 18., t.muted))
                    .child(div().flex_1().min_w_0().child(palette.field.clone())),
            )
            .map(|d| {
                if palette.hits.is_empty() {
                    let text = if let Some((purpose, all)) = &palette.templates {
                        if purpose.types() && all.is_empty() {
                            "No hay tipos. Crea uno con «Nuevo tipo»: una etiqueta como #persona con sus campos.".to_owned()
                        } else if purpose.types() {
                            format!("Ningún tipo se llama «{query}».")
                        } else if all.is_empty() {
                            "No hay plantillas. Crea una con «Nueva plantilla» o convierte una hoja con «Convertir la hoja en plantilla».".to_owned()
                        } else {
                            format!("Ninguna plantilla se llama «{query}».")
                        }
                    } else if palette.docs.is_none() {
                        "Leyendo las hojas…".to_owned()
                    } else if query.trim().is_empty() {
                        "Escribe un nombre.".to_owned()
                    } else {
                        format!("Nada coincide con «{query}».")
                    };
                    d.child(div().p(px(16.)).text_color(t.muted).child(text))
                } else {
                    d.child(list)
                }
            })
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .px(px(16.))
                    .py(px(8.))
                    .border_t_1()
                    .border_color(t.line)
                    .text_xs()
                    .text_color(t.muted)
                    .child("↑↓ elegir")
                    .child("Intro abrir")
                    .child(format!("{} en pestaña nueva", ui::keys("Intro"))),
            );
        ui::layer(
            div()
                .bg(t.scrim.opacity(0.6))
                .flex()
                .justify_center()
                .items_start()
                .pt(px(88.))
                .px_4()
                .child(motion::enter("palette", card)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Hit, fold, fs, io, scan, score, search};

    fn points(query: &str, target: &str) -> Option<i32> {
        let f = |s: &str| s.chars().map(fold).collect::<Vec<_>>();
        score(&f(query), &f(target))
    }

    #[test]
    fn fuzzy_ignores_accents_and_prefers_word_starts() {
        assert!(points("arbol", "Árbol").is_some());
        assert!(points("ph", "Plan del huerto") > points("ph", "Alphabeto"));
        assert!(points("huerto", "Plan del huerto") > points("huerto", "hacer un resumen todo"));
        assert!(points("xyz", "Plan").is_none());
    }

    #[test]
    fn search_finds_names_content_and_offers_creation() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let sub = dir.path().join("Diario");
        fs::create_dir(&sub)?;
        fs::create_dir(dir.path().join(".git"))?;
        fs::write(dir.path().join(".git/Oculta.md"), "camión")?;
        fs::write(
            sub.join("Lunes.md"),
            "# Lunes\n\nVi un Camión rojo en la calle.\nfin",
        )?;
        fs::write(dir.path().join("Camión.md"), "")?;
        let docs = scan(dir.path());
        assert_eq!(docs.len(), 2);
        let hits = search(&docs, "camion");
        assert!(matches!(&hits[0], Hit::Note(i, None) if docs[*i].name == "Camión"));
        assert!(matches!(&hits[1], Hit::Note(i, Some(line))
            if docs[*i].folder == "Diario" && line == "Vi un Camión rojo en la calle."));
        assert_eq!(hits.len(), 2);
        assert!(matches!(search(&docs, "martes").last(), Some(Hit::Create(n)) if n == "martes"));
        assert!(search(&docs, "a/b").is_empty());
        Ok(())
    }
}
