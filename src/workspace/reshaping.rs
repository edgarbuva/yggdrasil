//! Fusionar una nota con otra y sacar la selección a una nota nueva, desde la paleta. El
//! texto lo hace `crate::reshape` y los enlaces `links::Relocate`, igual que el servidor MCP.
use super::*;
use crate::{
    history,
    links::{self, Relocate},
    reshape,
};
use std::ops::Range;

fn is_note(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "md")
}

/// Lo que se está eligiendo en la paleta.
pub(super) enum Pick {
    /// La nota en la que se fundirá esta.
    Merge(PathBuf),
    /// El nombre de la nota nueva para el trozo seleccionado de esta.
    Extract(PathBuf, Range<usize>),
    /// Las propiedades de la bóveda, para elegir una y renombrarla.
    Properties(std::rc::Rc<Vec<crate::properties::Key>>),
    /// El nombre nuevo de esta propiedad en todas las notas.
    RenameProperty(String),
    /// El nombre nuevo de este tipo, y de su etiqueta en todas las hojas.
    RenameType(String),
    /// Los espacios de trabajo guardados: a cuál cambiar o (con `true`) cuál borrar.
    Spaces(std::rc::Rc<Vec<crate::spaces::Space>>, bool),
    /// El nombre con el que guardar la disposición de ahora.
    SaveSpace,
    /// El nombre de una plantilla nueva.
    NewTemplate,
    /// El nombre (la etiqueta) de un tipo nuevo.
    NewType,
    /// La nota que poner como tarjeta en este tablero.
    Card(PathBuf),
}

impl Workspace {
    /// El texto de una nota: el de su editor si está abierta, con lo aún no guardado.
    pub(super) fn note_text(&self, path: &Path, cx: &App) -> io::Result<String> {
        let editor = self
            .panes
            .tabs()
            .filter(|tab| tab.path() == Some(path))
            .find_map(|tab| tab.editor.clone());
        match editor {
            Some(editor) => Ok(editor.read(cx).content.to_string()),
            None => outside::read(path),
        }
    }

    /// Cambia una propiedad de una nota: en su editor si está abierta (con lo aún no
    /// guardado), si no en el disco. `None` la quita.
    pub(super) fn set_note_property(
        &mut self,
        path: &Path,
        key: &str,
        value: Option<&crate::properties::Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let base = self.note_text(path, cx).map_err(|e| e.to_string())?;
        let text = crate::properties::set(&base, key, value)?;
        if text == base {
            return Ok(());
        }
        self.put_text(path, &base, text, window, cx)
            .map_err(|e| e.to_string())
    }

    /// Cambia el texto de una nota: en sus editores si está abierta, si no en el disco.
    pub(super) fn put_text(
        &mut self,
        path: &Path,
        base: &str,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> io::Result<()> {
        let editors: Vec<_> = self
            .panes
            .tabs()
            .filter(|tab| tab.path() == Some(path))
            .filter_map(|tab| tab.editor.clone())
            .collect();
        if editors.is_empty() {
            let registry = storage::registry().ok();
            let saved = outside::save(registry.as_deref(), path, base, &text)?;
            self.learn(path, &saved.text, cx);
            return Ok(());
        }
        let next = SharedString::from(text.clone());
        for editor in editors {
            editor.update(cx, |field, cx| field.absorb(next.clone(), cx));
        }
        self.learn(path, &text, cx);
        self.schedule(path.to_owned(), window, cx);
        Ok(())
    }

    /// Pone el título propio de una nota (`title`), en su editor si está abierta. Vacío lo
    /// quita y vuelve a enseñarse el nombre del archivo, que nunca cambia.
    pub(super) fn set_title(
        &mut self,
        path: &Path,
        title: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let text = self.note_text(path, cx).map_err(|e| e.to_string())?;
        let title = title.trim();
        let new = crate::input::visual::set_property(
            &text,
            "title",
            (!title.is_empty()).then_some(title),
        );
        if new == text {
            return Ok(());
        }
        self.put_text(path, &text, new, window, cx)
            .map_err(|e| e.to_string())
    }

    /// «Poner un título propio»: lo empieza con el nombre del archivo y abre la cabecera para
    /// escribirlo.
    pub(super) fn start_custom_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.panes.current();
        let Some(path) = tab.path().filter(|p| is_note(p)).map(Path::to_owned) else {
            self.announce("Abre la hoja a la que quieras poner un título.", cx);
            return;
        };
        let id = tab.id;
        let has = self
            .note_text(&path, cx)
            .ok()
            .and_then(|text| super::header::title_of(&text))
            .is_some();
        if !has {
            let name = super::note_drag::name(&path);
            if let Err(error) = self.set_title(&path, &name, window, cx) {
                self.announce(error, cx);
                return;
            }
        }
        self.edit_title(id, true, window, cx);
    }

    /// Elegir en la paleta con qué fusionar la nota abierta, o el nombre para la selección.
    pub(super) fn open_pick(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_some() {
            self.close_palette(window, cx);
        }
        self.open_palette_with("", window, cx);
        let placeholder = match &pick {
            Pick::Merge(path) => format!("Fusionar «{}» con…", label(path)),
            Pick::Extract(..) => "Nombre de la hoja nueva, o una que ya exista".to_owned(),
            Pick::Properties(_) => "Propiedades de la rama: elige una para renombrarla".to_owned(),
            Pick::RenameProperty(key) => format!("Nombre nuevo de «{key}» en todas las hojas"),
            Pick::RenameType(name) => format!("Nombre nuevo del tipo y de #{name} en las hojas"),
            Pick::Spaces(_, false) => "Cambiar al espacio de trabajo…".to_owned(),
            Pick::Spaces(_, true) => "Borrar el espacio de trabajo…".to_owned(),
            Pick::SaveSpace => "Nombre del espacio (paneles y pestañas de ahora)".to_owned(),
            Pick::NewTemplate => "Nombre de la plantilla nueva".to_owned(),
            Pick::NewType => "Etiqueta del tipo nuevo, como persona o libro".to_owned(),
            Pick::Card(board) => format!("Hoja que añadir a «{}»", label(board)),
        };
        if let Some(palette) = &mut self.palette {
            palette
                .field
                .update(cx, |field, _| field.placeholder = placeholder.into());
            palette.pick = Some(pick);
        }
        self.refresh_palette(cx);
    }

    /// «Fusionar con…» para la nota abierta.
    pub(super) fn start_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self
            .panes
            .current()
            .path()
            .filter(|p| is_note(p))
            .map(Path::to_owned);
        match path {
            Some(path) => self.open_pick(Pick::Merge(path), window, cx),
            None => self.announce("Abre antes la hoja que quieres fusionar.", cx),
        }
    }

    /// «Copiar referencia del bloque»: el del cursor en la nota abierta.
    pub(super) fn copy_block_ref(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.panes.current().editor.clone() else {
            return self.announce("Abre antes una hoja.", cx);
        };
        let done = editor.update(cx, |e, cx| {
            let at = e.selection().end;
            e.copy_block_ref(at, window, cx)
        });
        match done {
            Ok(reference) => self.announce(format!("Copiado: {reference}"), cx),
            Err(why) => self.announce(why, cx),
        }
    }

    /// «Extraer a otra nota» (⌘⇧E) para lo seleccionado en la nota abierta.
    pub(super) fn start_extract(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.panes.current();
        let path = current.path().filter(|p| is_note(p)).map(Path::to_owned);
        let range = current.editor.as_ref().map(|e| e.read(cx).selection());
        match (path, range) {
            (Some(path), Some(range)) if !range.is_empty() => {
                self.open_pick(Pick::Extract(path, range), window, cx)
            }
            _ => self.announce("Selecciona antes el texto que quieres sacar.", cx),
        }
    }

    /// `gone` se añade al final de `into`, sus enlaces pasan a `into` y va a la papelera.
    pub(super) fn merge_notes(
        &mut self,
        gone: PathBuf,
        into: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.vault.path.clone();
        let fail = |view: &mut Self, why: String, cx: &mut Context<Self>| {
            view.explorer.error = Some(why);
            cx.notify();
        };
        let (Some(gone_id), Some(into_id)) = (links::id(&root, &gone), links::id(&root, &into))
        else {
            return;
        };
        if gone_id == into_id {
            return;
        }
        let Some(graph) = self.links.graph().cloned() else {
            return fail(
                self,
                "Aún se está leyendo la rama: prueba en un momento.".into(),
                cx,
            );
        };
        let texts = self
            .note_text(&gone, cx)
            .and_then(|g| Ok((g, self.note_text(&into, cx)?)));
        let (gone_text, into_text) = match texts {
            Ok(texts) => texts,
            Err(e) => return fail(self, format!("No se pudo leer una de las hojas. {e}"), cx),
        };
        let change = Relocate::merge(gone_id.clone(), into_id.clone(), graph.names.clone());
        let moved = change
            .rewrite(&gone_text, &gone_id, &into_id)
            .map_or(gone_text.clone(), |(t, _)| t);
        let kept = change
            .rewrite(&into_text, &into_id, &into_id)
            .map_or(into_text.clone(), |(t, _)| t);
        let merged = reshape::merged(&kept, &moved, links::name(&gone_id));
        let mut others = Vec::new();
        for id in change.affected(&graph) {
            let path = links::path(&root, &id);
            let Ok(text) = self.note_text(&path, cx) else {
                continue;
            };
            if let Some((next, _)) = change.rewrite(&text, &id, &id) {
                others.push((id, path, text, next));
            }
        }
        // Se apunta cómo estaba todo antes de tocarlo, para poder deshacerlo de una vez.
        let edit = |id: &str, before: &str, after: &str| {
            let mut c =
                history::Change::new(&root, &format!("{id}.md"), history::Action::Edit, "Tú");
            (c.before, c.after) = (Some(before.to_owned()), Some(after.to_owned()));
            c
        };
        let mut changes = vec![edit(&into_id, &into_text, &merged)];
        changes.extend(
            others
                .iter()
                .map(|(id, _, text, next)| edit(id, text, next)),
        );
        let mut delete = history::Change::new(
            &root,
            &format!("{gone_id}.md"),
            history::Action::Delete,
            "Tú",
        );
        delete.before = Some(gone_text);
        changes.push(delete);
        let noted = storage::data().and_then(|d| history::record(&history::own(&d), changes));
        if let Err(e) = noted {
            return fail(
                self,
                format!("No se pudo apuntar cómo estaban las hojas, así que no se fusionan. {e}"),
                cx,
            );
        }
        if let Err(e) = self.put_text(&into, &into_text, merged, window, cx) {
            return fail(self, format!("No se pudo fusionar. {e}"), cx);
        }
        let mut fixed = 0;
        for (_, path, text, next) in others {
            fixed += usize::from(self.put_text(&path, &text, next, window, cx).is_ok());
        }
        self.navigate(Navigation::Change(gone.clone(), None, false), window, cx);
        self.navigate(Navigation::Open(into.clone()), window, cx);
        self.announce(
            match fixed {
                0 => format!(
                    "«{}» está ahora al final de «{}».",
                    label(&gone),
                    label(&into)
                ),
                n => format!(
                    "«{}» está ahora al final de «{}». Enlaces corregidos en {}.",
                    label(&gone),
                    label(&into),
                    super::selection::count(n)
                ),
            },
            cx,
        );
    }

    /// Deshace la última fusión hecha en esta rama: las hojas vuelven a ser dos y sus enlaces,
    /// los de antes. Lo escrito después se conserva; si toca lo mismo, no se cambia nada.
    pub(super) fn undo_merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        let done = storage::data().and_then(|data| {
            let data = history::own(&data);
            let group = history::last_group(&data, &root);
            if group.is_empty() {
                return Err(io::Error::other("No hay ninguna fusión que deshacer."));
            }
            let plan = history::plan(&group, |path| self.note_text(path, cx))?;
            let mut back = None;
            for (path, now, text) in plan {
                match now {
                    Some(now) => self.put_text(&path, &now, text, window, cx)?,
                    None => {
                        outside::restore(&root, &path, &text)?;
                        self.learn(&path, &text, cx);
                        back = Some(path);
                    }
                }
            }
            history::close(&data, group)?;
            Ok(back)
        });
        match done {
            Ok(back) => {
                self.survey_links(cx);
                if let Some(path) = back {
                    let name = label(&path);
                    self.navigate(Navigation::Open(path), window, cx);
                    self.announce(format!("Fusión deshecha: «{name}» vuelve a su sitio."), cx);
                }
            }
            Err(e) => {
                self.explorer.error = Some(format!("No se pudo deshacer la fusión. {e}"));
                cx.notify();
            }
        }
    }

    /// Saca `range` de `source` al final de la nota `into`, que ya existe, y deja un enlace.
    pub(super) fn extract_into(
        &mut self,
        source: PathBuf,
        range: Range<usize>,
        into: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.vault.path.clone();
        let fail = |view: &mut Self, why: String, cx: &mut Context<Self>| {
            view.explorer.error = Some(why);
            cx.notify();
        };
        let (Some(source_id), Some(into_id), Some(graph)) = (
            links::id(&root, &source),
            links::id(&root, &into),
            self.links.graph().cloned(),
        ) else {
            return;
        };
        let texts = self
            .note_text(&source, cx)
            .and_then(|s| Ok((s, self.note_text(&into, cx)?)));
        let (text, into_text) = match texts {
            Ok((text, into_text))
                if range.end <= text.len() && text.is_char_boundary(range.start) =>
            {
                (text, into_text)
            }
            Ok(_) => return fail(self, "La selección ya no está en la hoja.".into(), cx),
            Err(e) => return fail(self, format!("No se pudo leer una de las hojas. {e}"), cx),
        };
        let change = Relocate::extract(into_id.clone(), graph.names.clone());
        let (rest, piece) = reshape::cut(&text, range, &change.link_to(&source_id));
        let piece = change
            .rewrite(&piece, &source_id, &into_id)
            .map_or(piece, |(t, _)| t);
        let breaks = if into_text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut joined = into_text.trim_end_matches(['\r', '\n']).to_owned();
        if !joined.is_empty() {
            joined.push_str(breaks);
            joined.push_str(breaks);
        }
        joined.push_str(&piece.replace("\r\n", "\n").replace('\n', breaks));
        joined.push_str(breaks);
        if let Err(e) = self.put_text(&into, &into_text, joined, window, cx) {
            return fail(self, format!("No se pudo añadir el trozo. {e}"), cx);
        }
        if let Err(e) = self.put_text(&source, &text, rest, window, cx) {
            return fail(self, format!("No se pudo dejar el enlace. {e}"), cx);
        }
        self.announce(
            format!("Lo seleccionado está ahora al final de «{}».", label(&into)),
            cx,
        );
    }

    /// Saca `range` de `source` a una nota nueva `name`, junto a ella, y deja un enlace.
    pub(super) fn extract_to(
        &mut self,
        source: PathBuf,
        range: Range<usize>,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.vault.path.clone();
        let fail = |view: &mut Self, why: String, cx: &mut Context<Self>| {
            view.explorer.error = Some(why);
            cx.notify();
        };
        let file = match controls::note_name(&name) {
            Ok(file) => file,
            Err(e) => return fail(self, e.to_string(), cx),
        };
        let dir = source.parent().unwrap_or(&root).to_owned();
        let to = dir.join(file);
        let (Some(source_id), Some(new_id), Some(graph)) = (
            links::id(&root, &source),
            links::id(&root, &to),
            self.links.graph().cloned(),
        ) else {
            return;
        };
        let text = match self.note_text(&source, cx) {
            Ok(text) if range.end <= text.len() && text.is_char_boundary(range.start) => text,
            _ => return fail(self, "La selección ya no está en la hoja.".into(), cx),
        };
        let change = Relocate::extract(new_id.clone(), graph.names.clone());
        let (rest, piece) = reshape::cut(&text, range, &change.link_to(&source_id));
        let piece = change
            .rewrite(&piece, &source_id, &new_id)
            .map_or(piece, |(t, _)| t);
        let piece = format!("{piece}\n");
        if let Err(e) = controls::write_new(&to, &piece) {
            return fail(
                self,
                match e.kind() {
                    io::ErrorKind::AlreadyExists => format!("Ya hay una hoja «{name}» ahí."),
                    _ => format!("No se pudo crear la hoja. {e}"),
                },
                cx,
            );
        }
        self.learn(&to, &piece, cx);
        if let Err(e) = self.put_text(&source, &text, rest, window, cx) {
            return fail(self, format!("No se pudo dejar el enlace. {e}"), cx);
        }
        self.announce(
            format!("Nueva hoja «{}» con lo seleccionado.", label(&to)),
            cx,
        );
    }
}
