//! Diagrama de todas las tablas de la bóveda (Ctrl/⌘+Mayús+G). Reutiliza el dibujo
//! de `schema_map.rs`, del que es submódulo: aquí solo están la lectura de la bóveda,
//! los filtros y adónde va cada cambio.
use super::*;
use crate::input::TextInput;
use crate::sql::vault::{self, Dialect, Folder, Merged};
use std::collections::{BTreeMap, BTreeSet};

/// Lo que el diagrama de la bóveda sabe además de lo que dibuja.
pub(super) struct VaultView {
    root: PathBuf,
    /// Texto de cada SQL tal como se leyó (ruta relativa → texto).
    texts: Arc<BTreeMap<PathBuf, String>>,
    all: Arc<Merged>,
    /// Lo que pasa los filtros: lo que se dibuja.
    pub(super) shown: Merged,
    folder: Folder,
    dialects: BTreeSet<Dialect>,
    query: Entity<TextInput>,
    /// El menú de carpetas está abierto.
    choosing: bool,
    /// Posiciones guardadas en el archivo oculto, por `<ruta>#<tabla>`.
    stored: Positions,
    loading: Option<Task<()>>,
}

impl SchemaMap {
    /// Diagrama de la bóveda en `root`, filtrado de entrada a `folder`.
    pub(crate) fn vault(root: PathBuf, folder: Folder, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = "Buscar tabla".into();
            field
        });
        cx.observe(&query, |view, _, cx| view.refilter(cx)).detach();
        let mut map = Self::new(cx);
        map.vault = Some(VaultView {
            root,
            texts: Arc::default(),
            all: Arc::default(),
            shown: Merged::default(),
            folder,
            dialects: BTreeSet::new(),
            query,
            choosing: false,
            stored: Positions::new(),
            loading: None,
        });
        map
    }

    /// Vuelve a leer la bóveda en segundo plano. `overrides` trae el texto de los SQL
    /// abiertos en pestañas, que puede ir por delante del disco.
    pub(crate) fn reload(&mut self, overrides: BTreeMap<PathBuf, String>, cx: &mut Context<Self>) {
        let Some(v) = &mut self.vault else { return };
        let root = v.root.clone();
        // Los plugins que sacan tablas de otros archivos (p. ej. migraciones de Laravel).
        let sources = cx
            .try_global::<crate::plugins::registry::Registry>()
            .map(|r| r.schema_sources())
            .unwrap_or_default();
        let job = cx.background_executor().spawn(async move {
            let mut texts: BTreeMap<PathBuf, String> = vault::scan(&root).into_iter().collect();
            texts.extend(overrides);
            let files: Vec<_> = texts
                .iter()
                .map(|(path, text)| (path.clone(), sql::parse(text)))
                .collect();
            let stored = fs::read_to_string(root.join(vault::POSITIONS))
                .map(|text| vault::read_positions(&text))
                .unwrap_or_default();
            let claimed: Vec<(String, Vec<PathBuf>)> = sources
                .into_iter()
                .map(|(plugin, extensions)| (plugin, vault::find(&root, &extensions)))
                .filter(|(_, found)| !found.is_empty())
                .collect();
            (texts, files, stored, claimed, root)
        });
        v.loading = Some(cx.spawn(async move |this, cx| {
            let (texts, mut files, stored, claimed, root) = job.await;
            for (plugin, found) in claimed {
                let paths = found.iter().map(|p| vault::slashes(p)).collect();
                let Ok(task) = this.update(cx, |_, cx| {
                    cx.try_global::<crate::plugins::registry::Registry>()
                        .map(|r| {
                            let msg =
                                crate::plugins::protocol::ToPlugin::SchemaRead { files: paths };
                            r.send(&plugin, msg, root.clone(), cx)
                        })
                }) else {
                    return;
                };
                // Un plugin que falla no impide ver el resto de tablas.
                if let Some(task) = task
                    && let Ok((value, _)) = task.await
                {
                    files.extend(vault::from_plugin(&value, &found[0]));
                }
            }
            let merged = vault::merge(files);
            this.update(cx, |view, cx| {
                if let Some(v) = &mut view.vault {
                    v.texts = Arc::new(texts);
                    v.all = Arc::new(merged);
                    v.stored = stored;
                    v.loading = None;
                }
                view.known = true;
                view.refilter(cx);
            })
            .ok();
        }));
    }

    /// Aplica los filtros y coloca lo que no tiene posición.
    fn refilter(&mut self, cx: &mut Context<Self>) {
        let Some(v) = &mut self.vault else { return };
        let query = v.query.read(cx).content.to_string();
        v.shown = vault::filter(&v.all, &v.folder, &v.dialects, &query);
        // Las guardadas en el archivo cuentan como conocidas; las de las tablas que
        // el filtro oculta no se olvidan.
        let mut known = v.stored.clone();
        known.extend(std::mem::take(&mut self.positions));
        self.positions = vault::place(&v.shown, &known);
        self.schema = Arc::new(v.shown.schema.clone());
        self.selected = None;
        cx.notify();
    }

    /// Icono del lenguaje y nombre del archivo de la tabla `index`, en la bóveda.
    pub(super) fn source(&self, index: usize) -> Option<(&'static str, String)> {
        let path = self.vault.as_ref()?.shown.files.get(index)?;
        let icon = Dialect::of(path).map_or("table", Dialect::icon);
        let name = path.file_name()?.to_string_lossy().into_owned();
        Some((icon, name))
    }

    /// El esquema unido entero, sin filtros.
    pub(crate) fn merged(&self) -> Option<Arc<Merged>> {
        Some(self.vault.as_ref()?.all.clone())
    }

    /// El texto leído de cada SQL, por ruta relativa.
    pub(crate) fn texts(&self) -> Option<Arc<BTreeMap<PathBuf, String>>> {
        Some(self.vault.as_ref()?.texts.clone())
    }

    pub(super) fn vault_send(&mut self, edit: SchemaEdit, cx: &mut Context<Self>) {
        let Some(v) = &mut self.vault else { return };
        // Una tabla renombrada conserva su sitio: su clave cambia de nombre.
        if let SchemaEdit::RenameTable { from, to } = &edit
            && let Some(i) = v.shown.schema.tables.iter().position(|t| t.name == *from)
        {
            let old = v.shown.key(i);
            let new = format!("{}#{to}", old.rsplit_once('#').map_or("", |(path, _)| path));
            if let Some(at) = self.positions.get(&old).copied() {
                self.positions.insert(new.clone(), at);
                v.stored.insert(new, at);
                let (file, text) = (
                    v.root.join(vault::POSITIONS),
                    vault::write_positions(&v.stored),
                );
                cx.background_executor()
                    .spawn(async move { fs::write(file, text) })
                    .detach();
            }
        }
        cx.emit(SchemaEvent::FileEdit(edit));
    }

    /// Guarda la posición de la tabla `index` en el archivo oculto. No toca los SQL.
    pub(super) fn place(&mut self, index: usize, cx: &mut Context<Self>) {
        let key = self.key(index);
        let (x, y) = self.position(index);
        let Some(v) = &mut self.vault else { return };
        v.stored.insert(key, (x.round(), y.round()));
        let (file, text) = (
            v.root.join(vault::POSITIONS),
            vault::write_positions(&v.stored),
        );
        cx.background_executor()
            .spawn(async move { fs::write(file, text) })
            .detach();
    }

    /// «+ Tabla» en la bóveda: un `nueva_tabla.sql` en la carpeta filtrada o en la raíz.
    pub(super) fn create_table(&mut self, cx: &mut Context<Self>) {
        let Some(v) = &self.vault else { return };
        let dir = match &v.folder {
            Folder::Path(dir) => v.root.join(dir),
            Folder::All | Folder::Root => v.root.clone(),
        };
        let tables = &v.all.schema.tables;
        let name = free_name(
            |n| {
                tables.iter().any(|t| t.name.eq_ignore_ascii_case(n))
                    || dir.join(format!("{n}.sql")).exists()
            },
            "nueva_tabla",
        );
        let edit = SchemaEdit::AddTable { name: name.clone() };
        let Ok(text) = sql::edit::apply("", &edit) else {
            return;
        };
        let file = dir.join(format!("{name}.sql"));
        let job = cx.background_executor().spawn(async move {
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&file)
                .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))
        });
        cx.spawn(async move |this, cx| {
            if job.await.is_ok() {
                this.update(cx, |view, cx| view.reload(BTreeMap::new(), cx))
                    .ok();
            }
        })
        .detach();
    }

    fn choose_folder(&mut self, folder: Folder, cx: &mut Context<Self>) {
        if let Some(v) = &mut self.vault {
            v.folder = folder;
            v.choosing = false;
        }
        self.fit_pending = true;
        self.refilter(cx);
    }

    fn flip_dialect(&mut self, dialect: Dialect, cx: &mut Context<Self>) {
        if let Some(v) = &mut self.vault
            && !v.dialects.remove(&dialect)
        {
            v.dialects.insert(dialect);
        }
        self.refilter(cx);
    }

    /// Barra de filtros, arriba a la izquierda: carpeta, lenguajes y búsqueda.
    pub(super) fn filters(&self, cx: &Context<Self>) -> Option<Div> {
        let v = self.vault.as_ref()?;
        let t = theme::of(cx);
        let folder = match &v.folder {
            Folder::All => "Todas las carpetas".to_owned(),
            Folder::Root => "Raíz".to_owned(),
            Folder::Path(dir) => dir.display().to_string(),
        };
        let present: BTreeSet<Dialect> =
            v.all.files.iter().filter_map(|p| Dialect::of(p)).collect();
        let chips = present.into_iter().map(|d| {
            let on = v.dialects.contains(&d);
            div()
                .id(SharedString::from(format!("schema-dialect-{}", d.label())))
                .role(Role::Button)
                .aria_label(d.label())
                .aria_selected(on)
                .flex()
                .items_center()
                .gap(px(5.))
                .h(px(28.))
                .px(px(8.))
                .rounded(t.round(6.))
                .cursor_pointer()
                .when(on, |e| e.bg(t.active))
                .child(motion::hover(t.hover, 6.))
                .child(ui::icon(
                    d.icon(),
                    15.,
                    if on { t.accent_text } else { t.muted },
                ))
                .child(d.label())
                .on_click(cx.listener(move |v, _, _, cx| v.flip_dialect(d, cx)))
        });
        let mut options = vec![
            ("Todas las carpetas".to_owned(), Folder::All),
            ("Raíz".to_owned(), Folder::Root),
        ];
        options.extend(
            vault::folders(&v.all)
                .into_iter()
                .map(|dir| (dir.display().to_string(), Folder::Path(dir))),
        );
        let menu = v.choosing.then(|| {
            ui::menu(t)
                .absolute()
                .top(px(38.))
                .left_0()
                .w(px(240.))
                .children(options.into_iter().enumerate().map(|(i, (label, folder))| {
                    let icon = if folder == v.folder {
                        "check"
                    } else {
                        "folder"
                    };
                    ui::menu_item(("schema-folder", i), icon, label, t).on_click(
                        cx.listener(move |v, _, _, cx| v.choose_folder(folder.clone(), cx)),
                    )
                }))
        });
        Some(
            div()
                .absolute()
                .top(px(10.))
                .left(px(12.))
                .flex()
                .items_center()
                .gap(px(4.))
                .p(px(3.))
                .rounded(t.round(8.))
                .bg(t.raised)
                .border_1()
                .border_color(t.line)
                .text_size(px(12.5))
                .text_color(t.text)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .relative()
                        .child(
                            div()
                                .id("schema-folder")
                                .role(Role::Button)
                                .aria_label("Carpeta")
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .h(px(28.))
                                .px(px(8.))
                                .rounded(t.round(6.))
                                .cursor_pointer()
                                .child(motion::hover(t.hover, 6.))
                                .child(ui::icon("folder", 15., t.muted))
                                .child(div().max_w(px(160.)).truncate().child(folder))
                                .child(ui::icon("chevron-down", 13., t.faint))
                                .on_click(cx.listener(|v, _, _, cx| {
                                    if let Some(v) = &mut v.vault {
                                        v.choosing = !v.choosing;
                                    }
                                    cx.notify();
                                })),
                        )
                        .children(menu),
                )
                .children(chips)
                .child(div().w(px(170.)).child(v.query.clone())),
        )
    }
}
