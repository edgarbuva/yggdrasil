//! Cabecera de la nota: imagen o color, icono y título. Se guardan en las propiedades del
//! archivo (`icon` y `cover`), así que otros programas también las ven.
use super::*;
use crate::{
    emoji,
    input::visual::{property, set_property},
};
use panes::Tab;

const COVER: f32 = 188.;
/// Formatos que se pueden dibujar.
const IMAGES: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tif", "tiff",
];
pub(crate) const FOLDER: &str = "adjuntos";

const COLORS: &[(&str, &str, u32)] = &[
    ("color-ambar", "Ámbar", 0xd9962f),
    ("color-barro", "Barro", 0xa8623f),
    ("color-rosa", "Rosa", 0xc07a8e),
    ("color-ciruela", "Ciruela", 0x6f5a8c),
    ("color-cielo", "Cielo", 0x6a9cc0),
    ("color-noche", "Noche", 0x2f3a58),
    ("color-bosque", "Bosque", 0x2f5d4a),
    ("color-piedra", "Piedra", 0x7d857f),
];

const BLENDS: &[(&str, &str, f32, u32, u32)] = &[
    ("degradado-amanecer", "Amanecer", 115., 0xf3c079, 0xc2675f),
    ("degradado-savia", "Savia", 115., 0xe8ac4b, 0x7d4f17),
    ("degradado-campo", "Campo", 115., 0xdccf82, 0x5f8a4c),
    ("degradado-laguna", "Laguna", 115., 0xaed3b3, 0x2a7580),
    ("degradado-aurora", "Aurora", 115., 0x3f7f8f, 0x8f73b5),
    (
        "degradado-crepusculo",
        "Crepúsculo",
        115.,
        0x2b3553,
        0xc4705f,
    ),
    ("degradado-brasa", "Brasa", 115., 0x4d2018, 0xd8682f),
    ("degradado-niebla", "Niebla", 115., 0x93a59f, 0xd5ddd8),
];

#[derive(PartialEq)]
pub(super) enum Panel {
    Icon(Entity<input::TextInput>),
    Cover,
}

/// Selector abierto sobre la cabecera de una pestaña.
pub(super) struct Dress {
    tab: usize,
    panel: Panel,
    error: Option<String>,
}

/// Icono de una nota a partir de su texto.
pub(crate) fn icon_of(text: &str) -> Option<SharedString> {
    property(text, "icon")
        .filter(|icon| emoji::valid(icon))
        .map(Into::into)
}

impl Workspace {
    /// El nombre que se enseña de una nota: su título propio si lo tiene (del índice, sin leer
    /// el disco) y, si no, el nombre del archivo.
    pub(super) fn shown_name(&self, path: &Path) -> String {
        self.links
            .graph()
            .and_then(|graph| {
                let id = crate::links::id(&self.vault.path, path)?;
                graph.names.title(&id).map(ToString::to_string)
            })
            .unwrap_or_else(|| note_drag::name(path))
    }
}

/// Lo más largo que se enseña de un título propio.
const MAX_TITLE: usize = 200;

/// El título propio de una nota (`title`), distinto del nombre del archivo. Vacío es ninguno.
pub(crate) fn title_of(text: &str) -> Option<SharedString> {
    let title = property(text, "title")?;
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let end = title
        .char_indices()
        .nth(MAX_TITLE)
        .map_or(title.len(), |(at, _)| at);
    Some(title[..end].to_owned().into())
}

/// Icono de una nota sin abrirla entera. No descarga las que solo están en la nube.
pub(crate) fn peek(path: &Path) -> Option<SharedString> {
    use std::io::Read;
    // Un SQL no lleva cabecera: no se lee hasta que se abre.
    if crate::sql::is_sql(path) || crate::bases::is_base(path) {
        return None;
    }
    if fs::metadata(path).is_ok_and(|meta| storage::remote(&meta)) {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(4096)
        .read_to_end(&mut bytes)
        .ok()?;
    if !bytes.starts_with(b"---") {
        return None;
    }
    icon_of(&String::from_utf8_lossy(&bytes))
}

/// Icono de una nota o, si no tiene, el de archivo.
pub(crate) fn badge(icon: Option<&SharedString>, side: f32, color: Hsla) -> AnyElement {
    match icon {
        Some(icon) => div()
            .flex_none()
            .w(px(side))
            .h(px(side + 2.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(side * 0.9))
            .line_height(px(side + 2.))
            .child(icon.clone())
            .into_any_element(),
        None => ui::icon("note", side, color).into_any_element(),
    }
}

/// Colores y degradados que admite `cover`.
pub(crate) fn paints() -> impl Iterator<Item = &'static str> {
    let colors = COLORS.iter().map(|(id, ..)| *id);
    colors.chain(BLENDS.iter().map(|(id, ..)| *id))
}

pub(crate) fn paint(name: &str) -> Option<Background> {
    if let Some((.., color)) = COLORS.iter().find(|(id, ..)| *id == name) {
        return Some(rgb(*color).into());
    }
    let (_, _, angle, from, to) = BLENDS.iter().find(|(id, ..)| *id == name)?;
    Some(linear_gradient(
        *angle,
        linear_color_stop(rgb(*from), 0.),
        linear_color_stop(rgb(*to), 1.),
    ))
}

/// Ancho con el que la imagen tapa la cabecera. Va a saltos para no volver a cargarla con
/// cada píxel que cambie la ventana.
fn cover_width((width, height): (u32, u32), window: f32) -> f32 {
    let wide = (window / 512.).ceil() * 512.;
    wide.max(COVER * width as f32 / height.max(1) as f32)
}

pub(crate) fn drawable(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| IMAGES.contains(&ext.to_string_lossy().to_lowercase().as_str()))
}

/// Copia una imagen a la bóveda y devuelve su ruta desde la raíz. Si ya estaba dentro,
/// la usa donde está.
pub(crate) fn adopt(root: &Path, source: &Path) -> io::Result<String> {
    if !drawable(source) {
        return Err(io::Error::other(
            "Elige una imagen PNG, JPG, GIF, WebP, SVG, BMP o TIFF.",
        ));
    }
    copy_in(root, source)
}

/// Guarda una imagen del portapapeles en `adjuntos` y devuelve su ruta desde la raíz. Lo que
/// llega sin comprimir (BMP, TIFF…) pasa a PNG, que ocupa muchísimo menos.
fn keep_image(root: &Path, image: gpui::Image) -> io::Result<String> {
    use gpui::ImageFormat as F;
    let (bytes, ext) = match image.format {
        F::Png => (image.bytes, "png"),
        F::Jpeg => (image.bytes, "jpg"),
        F::Webp => (image.bytes, "webp"),
        F::Gif => (image.bytes, "gif"),
        F::Svg => (image.bytes, "svg"),
        _ => {
            let read = ::image::load_from_memory(&image.bytes).map_err(io::Error::other)?;
            drop(image);
            let mut png = io::Cursor::new(Vec::new());
            read.write_to(&mut png, ::image::ImageFormat::Png)
                .map_err(io::Error::other)?;
            (png.into_inner(), "png")
        }
    };
    let dir = root.join(FOLDER);
    fs::create_dir_all(&dir)?;
    let stem = jiff::Zoned::now()
        .strftime("Imagen %Y-%m-%d %H.%M.%S")
        .to_string();
    for n in 1..1000 {
        let name = match n {
            1 => format!("{stem}.{ext}"),
            n => format!("{stem} {n}.{ext}"),
        };
        let mut file = match fs::File::create_new(dir.join(&name)) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        if let Err(e) = io::Write::write_all(&mut file, &bytes) {
            drop(file);
            // A medias no sirve, y la acaba de crear esta función.
            fs::remove_file(dir.join(&name)).ok();
            return Err(e);
        }
        return Ok(format!("{FOLDER}/{name}"));
    }
    Err(io::Error::other(
        "Ya hay demasiadas imágenes de este segundo.",
    ))
}

/// Copia un archivo a `adjuntos` de la bóveda y devuelve su ruta desde la raíz. Si ya estaba
/// dentro, lo usa donde está; si ya se copió igual, no lo copia otra vez.
pub(crate) fn copy_in(root: &Path, source: &Path) -> io::Result<String> {
    let inside = |path: &Path| {
        path.iter()
            .map(|part| part.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/")
    };
    let (root, source) = (root.canonicalize()?, source.canonicalize()?);
    if let Ok(path) = source.strip_prefix(&root) {
        return Ok(inside(path));
    }
    let dir = root.join(FOLDER);
    fs::create_dir_all(&dir)?;
    let clean = |text: &std::ffi::OsStr| {
        text.to_string_lossy()
            .replace(['<', '>', '\n', '\\', '"', '#', '|', '[', ']', '%'], "-")
    };
    let stem = clean(source.file_stem().unwrap_or_default());
    let ext = clean(source.extension().unwrap_or_default());
    let size = fs::metadata(&source)?.len();
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} {n}.{ext}")
        };
        let dest = dir.join(&name);
        let mut file = match fs::File::create_new(&dest) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                // La misma foto elegida otra vez no ocupa el doble.
                let same = fs::metadata(&dest)
                    .is_ok_and(|meta| meta.len() == size && !storage::remote(&meta))
                    && fs::read(&dest)? == fs::read(&source)?;
                if same {
                    return Ok(format!("{FOLDER}/{name}"));
                }
                continue;
            }
            Err(e) => return Err(e),
        };
        let copied = fs::File::open(&source).and_then(|mut from| io::copy(&mut from, &mut file));
        if let Err(e) = copied {
            // A medias no sirve, y la acaba de crear esta función.
            fs::remove_file(&dest).ok();
            return Err(e);
        }
        return Ok(format!("{FOLDER}/{name}"));
    }
    Err(io::Error::other(
        "Ya hay demasiados archivos con ese nombre en adjuntos.",
    ))
}

impl Workspace {
    fn set_prop(
        &mut self,
        tab: usize,
        key: &str,
        value: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self
            .panes
            .tabs()
            .find(|t| t.id == tab)
            .and_then(|t| t.editor.clone());
        if let Some(editor) = editor {
            editor.update(cx, |editor, cx| {
                let text = set_property(&editor.content, key, value);
                editor.rewrite(text, window, cx);
            });
        }
    }

    /// El árbol muestra el icono que la nota tiene ahora.
    pub(super) fn sync_icon(&mut self, path: &Path, text: &str) {
        let icon = icon_of(text);
        if let Some(entries) = self.visible_entries(path.parent())
            && let Some(entry) = entries.iter_mut().find(|entry| entry.path == path)
        {
            entry.icon = icon;
        }
    }

    fn open_dress(&mut self, tab: usize, icon: bool, w: &mut Window, cx: &mut Context<Self>) {
        let panel = if icon {
            let field = cx.new(|cx| {
                let mut field = input::new(cx);
                field.placeholder = "Busca un emoji o pega uno".into();
                field
            });
            cx.observe(&field, |_, _, cx| cx.notify()).detach();
            w.focus(&field.read(cx).focus_handle(cx), cx);
            Panel::Icon(field)
        } else {
            Panel::Cover
        };
        self.dress = Some(Dress {
            tab,
            panel,
            error: None,
        });
        cx.notify();
    }

    fn close_dress(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(dress) = self.dress.take() {
            let editor = self
                .panes
                .tabs()
                .find(|t| t.id == dress.tab)
                .and_then(|t| t.editor.clone());
            match editor {
                Some(editor) => w.focus(&editor.read(cx).focus_handle(cx), cx),
                None => w.focus(&self.focus, cx),
            }
            cx.notify();
        }
    }

    fn choose_icon(&mut self, icon: Option<&str>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(dress) = &self.dress {
            self.set_prop(dress.tab, "icon", icon, w, cx);
            self.close_dress(w, cx);
        }
    }

    pub(super) fn dress_key(
        &mut self,
        key: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(dress) = &self.dress else {
            return false;
        };
        match (key.key.as_str(), &dress.panel) {
            ("escape", _) => self.close_dress(w, cx),
            ("enter", Panel::Icon(field)) => {
                let query = field.read(cx).content.trim().to_owned();
                if emoji::valid(&query) {
                    self.choose_icon(Some(&query), w, cx);
                } else if !query.is_empty()
                    && let Some(icon) = emoji::search(&query).first()
                {
                    self.choose_icon(Some(icon), w, cx);
                }
            }
            _ => return false,
        }
        true
    }

    /// Elige una imagen del disco, la trae a la bóveda y la entrega.
    fn fetch_image(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<String, String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let pick = picker::image(cx);
        let root = self.vault.path.clone();
        let pool = cx.background_executor().clone();
        cx.spawn_in(w, async move |this, cx| {
            let result = match pick.await {
                Ok(None) => return,
                Ok(Some(source)) => {
                    pool.spawn(async move { adopt(&root, &source).map_err(|e| e.to_string()) })
                        .await
                }
                Err(e) => Err(e),
            };
            this.update_in(cx, |v, w, cx| then(v, result, w, cx)).ok();
        })
        .detach();
    }

    pub(super) fn image_block(
        &mut self,
        editor: Entity<input::TextInput>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fetch_image(w, cx, move |v, result, w, cx| match result {
            Ok(path) => {
                // En el texto, la ruta se cuenta desde la carpeta de la nota.
                let depth = v
                    .panes
                    .tabs()
                    .find(|tab| tab.editor.as_ref() == Some(&editor))
                    .and_then(Tab::path)
                    .map_or(0, |note| crumbs(&v.vault.path, note).len());
                let path = format!("{}{path}", "../".repeat(depth));
                editor.update(cx, |editor, cx| editor.insert_image(&path, w, cx))
            }
            Err(error) => {
                v.explorer.error = Some(error);
                cx.notify();
            }
        });
    }

    /// Guarda en `adjuntos` lo pegado que no es texto y lo pone en el cursor: las imágenes a la
    /// vista y los demás archivos como enlace.
    pub(super) fn paste_media(
        &mut self,
        editor: Entity<input::TextInput>,
        media: &input::PasteMedia,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.vault.path.clone();
        let job = match media {
            input::PasteMedia::Image(image) => {
                let image = image.clone();
                cx.background_executor()
                    .spawn(async move { vec![keep_image(&root, image).map(|path| (path, true))] })
            }
            input::PasteMedia::Files(files) => {
                let files = files.clone();
                cx.background_executor().spawn(async move {
                    files
                        .iter()
                        .map(|file| {
                            if !file.is_file() {
                                let why = format!("«{}» no es un archivo.", label(file));
                                return Err(io::Error::other(why));
                            }
                            copy_in(&root, file).map(|path| (path, drawable(file)))
                        })
                        .collect()
                })
            }
        };
        cx.spawn_in(w, async move |this, cx| {
            let done: Vec<io::Result<(String, bool)>> = job.await;
            this.update_in(cx, |v, w, cx| {
                for item in done {
                    match item {
                        Ok((path, image)) => {
                            let file = v.vault.path.join(&path);
                            let Some(path) = v.path_from(&editor, &file) else {
                                continue;
                            };
                            editor.update(cx, |editor, cx| {
                                if image {
                                    editor.insert_image(&path, w, cx)
                                } else {
                                    editor.insert_file(&path, w, cx)
                                }
                            });
                        }
                        Err(e) => v.explorer.error = Some(format!("No se pudo pegar. {e}")),
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn cover_image(&mut self, tab: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.fetch_image(w, cx, move |v, result, w, cx| match result {
            Ok(path) => {
                v.set_prop(tab, "cover", Some(&path), w, cx);
                v.close_dress(w, cx);
            }
            Err(error) => {
                match &mut v.dress {
                    Some(dress) => dress.error = Some(error),
                    None => v.explorer.error = Some(error),
                }
                cx.notify();
            }
        });
    }

    pub(super) fn header(&self, tab: &Tab, path: &Path, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let id = tab.id;
        let Some(editor) = &tab.editor else {
            return div();
        };
        let text = editor.read(cx).content.clone();
        let icon = icon_of(&text);
        let cover = property(&text, "cover");
        let picture = cover
            .as_deref()
            .filter(|cover| drawable(Path::new(cover)))
            .and_then(|cover| input::local(&self.vault.path, cover));
        let fill = cover.as_deref().and_then(paint);
        let covered = picture.is_some() || fill.is_some();
        let dress = self.dress.as_ref().filter(|dress| dress.tab == id);
        let side = px(input::GUTTER);

        let chip = |key: &'static str, glyph: &'static str, label: &'static str| {
            div()
                .id(key)
                .role(Role::Button)
                .aria_label(label)
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(28.))
                .px(px(8.))
                .rounded(t.round(6.))
                .cursor_pointer()
                .text_size(px(13.))
                .text_color(t.muted)
                .child(motion::hover(t.hover, 6.))
                .child(ui::icon(glyph, 15., t.muted))
                .child(label)
        };
        // Sobre la imagen los botones llevan fondo propio para leerse siempre.
        let pill = |d: Stateful<Div>| d.bg(t.raised).border_1().border_color(t.line).h(px(30.));

        let panel = dress.map(|dress| {
            let right = covered && dress.panel == Panel::Cover;
            let place = div().absolute();
            let below = if right {
                place.right(px(16.)).top(px(COVER - 6.))
            } else {
                place.left(side)
            }
            .child(
                deferred(
                    anchored()
                        .anchor(if right {
                            Anchor::TopRight
                        } else {
                            Anchor::TopLeft
                        })
                        .snap_to_window_with_margin(px(8.))
                        .child(match &dress.panel {
                            Panel::Icon(field) => self
                                .icon_panel(field, icon.is_some(), cx)
                                .into_any_element(),
                            Panel::Cover => self
                                .cover_panel(dress, cover.as_deref(), cx)
                                .into_any_element(),
                        }),
                )
                .with_priority(2),
            );
            (matches!(dress.panel, Panel::Icon(_)), below)
        });
        let (icon_panel, mut cover_panel) = match panel {
            Some((true, panel)) => (Some(panel), None),
            Some((false, panel)) => (None, Some(panel)),
            None => (None, None),
        };

        let group = SharedString::from(format!("header-{id}"));
        let seen = |d: Div, open: bool| {
            d.when(!open, |d| {
                d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.))
            })
        };
        let title = self.shown_name(path);
        let editing = self
            .editing
            .title
            .as_ref()
            .filter(|edit| edit.tab == id && edit.large);

        div()
            .group(group.clone())
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .when(covered, |d| {
                d.child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(COVER))
                        .when_some(fill, |d, fill| d.bg(fill))
                        .when_some(picture, |d, path| {
                            let covers = self.covers.clone();
                            let view = cx.entity_id();
                            d.overflow_hidden().child(
                                img(move |w: &mut Window, cx: &mut App| {
                                    let wide = f32::from(w.viewport_size().width);
                                    let scale = w.scale_factor();
                                    let fit = |extent| cover_width(extent, wide) * scale;
                                    match covers.look(&path, Want::Load, fit, view, cx) {
                                        Look::Ready(_, data) => data.map(Ok),
                                        Look::Waiting => None,
                                        Look::Missing => {
                                            Some(Err(ImageCacheError::Asset("cover".into())))
                                        }
                                    }
                                })
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                                .with_fallback(move || {
                                    div()
                                        .size_full()
                                        .bg(t.code)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(13.5))
                                        .text_color(t.muted)
                                        .child("No se encuentra la imagen de la cabecera")
                                        .into_any_element()
                                }),
                            )
                        })
                        .child(seen(
                            div()
                                .absolute()
                                .right(px(16.))
                                .bottom(px(12.))
                                .flex()
                                .gap(px(6.))
                                .child(pill(chip("cover-change", "cover", "Cambiar")).on_click(
                                    cx.listener(move |v, _, w, cx| v.open_dress(id, false, w, cx)),
                                ))
                                .child(pill(chip("cover-remove", "close", "Quitar")).on_click(
                                    cx.listener(move |v, _, w, cx| {
                                        v.set_prop(id, "cover", None, w, cx)
                                    }),
                                )),
                            dress.is_some(),
                        )),
                )
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .max_w(theme::column(cx))
                    .pl(side)
                    .pr(px(40.))
                    .pt(px(if covered && icon.is_some() {
                        0.
                    } else if covered {
                        14.
                    } else if icon.is_some() {
                        26.
                    } else {
                        18.
                    }))
                    .when_some(icon.clone(), |d, icon| {
                        d.child(
                            div()
                                .id("icon")
                                .role(Role::Button)
                                .aria_label("Cambiar el icono")
                                .when(covered, |d| d.mt(px(-42.)))
                                .ml(px(-6.))
                                .size(px(78.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(t.round(12.))
                                .cursor_pointer()
                                .child(motion::hover(t.hover, 12.))
                                .text_size(px(60.))
                                .line_height(px(78.))
                                .child(icon)
                                .on_click(
                                    cx.listener(move |v, _, w, cx| v.open_dress(id, true, w, cx)),
                                ),
                        )
                    })
                    .when(icon.is_none() || !covered, |d| {
                        d.child(seen(
                            div()
                                .flex()
                                .ml(px(-8.))
                                .h(px(30.))
                                .when(icon.is_none(), |d| {
                                    d.child(chip("add-icon", "smile", "Añadir icono").on_click(
                                        cx.listener(move |v, _, w, cx| {
                                            v.open_dress(id, true, w, cx)
                                        }),
                                    ))
                                })
                                .when(!covered, |d| {
                                    d.child(chip("add-cover", "cover", "Añadir cabecera").on_click(
                                        cx.listener(move |v, _, w, cx| {
                                            v.open_dress(id, false, w, cx)
                                        }),
                                    ))
                                })
                                .child(self.add_prop_chip(id, cx)),
                            dress.is_some(),
                        ))
                    })
                    .when(icon.is_some() && covered, |d| {
                        d.child(seen(
                            div()
                                .flex()
                                .ml(px(-8.))
                                .h(px(30.))
                                .child(self.add_prop_chip(id, cx)),
                            dress.is_some(),
                        ))
                    })
                    .children(icon_panel)
                    .when(!covered, |d| d.children(cover_panel.take()))
                    .child(
                        div()
                            .mt(px(4.))
                            .mb(px(14.))
                            .text_size(px(34.))
                            .line_height(px(44.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .map(|d| match editing {
                                Some(edit) => d
                                    .on_mouse_down_out(
                                        cx.listener(|v, _, w, cx| v.leave_title(w, cx)),
                                    )
                                    .child(edit.field.clone())
                                    .children(edit.error.clone().map(|e| ui::problem(e, t))),
                                None => d.child(
                                    div()
                                        .id("big-title")
                                        .role(Role::Button)
                                        .aria_label("Renombrar la hoja")
                                        .cursor(CursorStyle::IBeam)
                                        .child(title)
                                        .on_click(cx.listener(move |v, _, w, cx| {
                                            v.edit_title(id, true, w, cx)
                                        })),
                                ),
                            }),
                    )
                    .children(self.status_pill(id, &text, cx))
                    .child(self.props_block(id, &text, cx)),
            )
            .children(cover_panel)
    }

    fn card(&self, id: &'static str, cx: &Context<Self>) -> Stateful<Div> {
        ui::menu(theme::of(cx))
            .id(id)
            .p(px(12.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|v, _, w, cx| v.close_dress(w, cx)))
    }

    fn icon_panel(
        &self,
        field: &Entity<input::TextInput>,
        has: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let t = theme::of(cx);
        let hover = t.hover;
        let query = field.read(cx).content.trim().to_owned();
        let cell = |emoji: SharedString| {
            let own = emoji.clone();
            div()
                .id(emoji.clone())
                .role(Role::Button)
                .aria_label(emoji.clone())
                .size(px(36.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.round(6.))
                .cursor_pointer()
                .text_size(px(22.))
                .line_height(px(36.))
                .hover(move |s| s.bg(hover))
                .child(emoji)
                .on_click(cx.listener(move |v, _, w, cx| v.choose_icon(Some(&own), w, cx)))
        };
        let grid = || div().flex().flex_wrap().w(px(36. * 9.));
        let mut list = div()
            .id("emojis")
            .h(px(284.))
            .overflow_y_scroll()
            .flex()
            .flex_col();
        if query.is_empty() {
            for group in emoji::GROUPS {
                list = list
                    .child(
                        div()
                            .flex_none()
                            .pt(px(8.))
                            .pb(px(2.))
                            .text_xs()
                            .text_color(t.muted)
                            .child(group.name),
                    )
                    .child(
                        grid()
                            .flex_none()
                            .children(group.items().map(|(emoji, _)| cell(emoji.into()))),
                    );
            }
        } else if emoji::valid(&query) {
            list = list.child(grid().child(cell(query.into())));
        } else {
            let found = emoji::search(&query);
            list = if found.is_empty() {
                list.child(
                    div()
                        .py(px(14.))
                        .text_color(t.muted)
                        .child("Ninguno con esa palabra. También puedes pegar un emoji."),
                )
            } else {
                list.child(grid().children(found.into_iter().map(|emoji| cell(emoji.into()))))
            };
        }
        motion::enter(
            "icon-panel-in",
            self.card("icon-panel", cx)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .w(px(36. * 9.))
                        .child(div().flex_1().min_w_0().child(field.clone()))
                        .when(has, |d| {
                            d.child(
                                ui::icon_button("icon-remove", "trash", "Quitar el icono", None, t)
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.choose_icon(None, w, cx)),
                                    ),
                            )
                        }),
                )
                .child(list.mt(px(6.))),
        )
    }

    fn cover_panel(
        &self,
        dress: &Dress,
        current: Option<&str>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let t = theme::of(cx);
        let tab = dress.tab;
        let swatch = |name: &'static str, label: &'static str| {
            let on = current == Some(name);
            div()
                .p(px(2.))
                .rounded(t.round(8.))
                .border_2()
                .border_color(if on { t.accent } else { transparent_black() })
                .child(
                    div()
                        .id(name)
                        .role(Role::Button)
                        .aria_label(label)
                        .aria_selected(on)
                        .w(px(70.))
                        .h(px(42.))
                        .rounded(t.round(6.))
                        .cursor_pointer()
                        .bg(paint(name).unwrap())
                        .hover(|s| s.opacity(0.85))
                        .tooltip(ui::hint(label, None))
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.set_prop(tab, "cover", Some(name), w, cx);
                            v.close_dress(w, cx);
                        })),
                )
        };
        let heading = |text: &'static str| {
            div()
                .pt(px(8.))
                .pb(px(4.))
                .text_xs()
                .text_color(t.muted)
                .child(text)
        };
        let row = || div().flex().flex_wrap().w(px(78. * 4.));
        motion::enter(
            "cover-panel-in",
            self.card("cover-panel", cx)
                .child(
                    ui::button("pick-cover", "Elegir una imagen…", ui::Kind::Plain, true, t)
                        .w_full()
                        .on_click(cx.listener(move |v, _, w, cx| v.cover_image(tab, w, cx))),
                )
                .children(
                    dress
                        .error
                        .clone()
                        .map(|e| ui::problem(e, t).w(px(78. * 4.)).pt(px(8.))),
                )
                .child(heading("Degradados"))
                .child(row().children(BLENDS.iter().map(|(name, label, ..)| swatch(name, label))))
                .child(heading("Colores"))
                .child(row().children(COLORS.iter().map(|(name, label, _)| swatch(name, label)))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{BLENDS, COLORS, adopt, fs, icon_of, io, keep_image, paint, peek};

    #[test]
    fn every_cover_has_paint() {
        let names = COLORS.iter().map(|c| c.0).chain(BLENDS.iter().map(|b| b.0));
        assert!(names.clone().all(|name| paint(name).is_some()));
        assert_eq!(names.count(), 16);
        assert!(paint("foto.png").is_none());
    }

    #[test]
    fn icons_come_from_the_properties_only() -> io::Result<()> {
        assert_eq!(icon_of("---\nicon: 🌱\n---\nhola").as_deref(), Some("🌱"));
        assert_eq!(icon_of("---\nicon: LiStar\n---\n"), None);
        assert_eq!(icon_of("icon: 🌱"), None);
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.md");
        fs::write(
            &path,
            "---\ntags: x\nicon: 🌱\n---\n".to_owned() + &"ñ".repeat(9000),
        )?;
        assert_eq!(peek(&path).as_deref(), Some("🌱"));
        Ok(())
    }

    #[test]
    fn pasted_images_are_kept_as_files() -> io::Result<()> {
        let vault = tempfile::tempdir()?;
        let png = |bytes: &[u8]| gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes.to_vec());
        let first = keep_image(vault.path(), png(b"uno"))?;
        let second = keep_image(vault.path(), png(b"dos"))?;
        assert!(first.starts_with("adjuntos/Imagen ") && first.ends_with(".png"));
        assert_ne!(first, second, "no se pisan");
        assert_eq!(fs::read(vault.path().join(&first))?, b"uno");
        // Lo que el editor no sabe pintar se guarda como PNG.
        let mut bmp = io::Cursor::new(Vec::new());
        ::image::DynamicImage::new_rgb8(2, 2)
            .write_to(&mut bmp, ::image::ImageFormat::Bmp)
            .map_err(io::Error::other)?;
        let image = gpui::Image::from_bytes(gpui::ImageFormat::Bmp, bmp.into_inner());
        let third = keep_image(vault.path(), image)?;
        assert!(third.ends_with(".png"));
        assert!(fs::read(vault.path().join(third))?.starts_with(b"\x89PNG"));
        Ok(())
    }

    #[test]
    fn images_are_copied_once_and_never_overwritten() -> io::Result<()> {
        let (vault, out) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let source = out.path().join("foto uno.png");
        fs::write(&source, "a")?;
        let first = adopt(vault.path(), &source)?;
        assert_eq!(first, "adjuntos/foto uno.png");
        assert_eq!(adopt(vault.path(), &source)?, first);
        fs::write(&source, "b")?;
        assert_eq!(adopt(vault.path(), &source)?, "adjuntos/foto uno 2.png");
        assert_eq!(fs::read_to_string(vault.path().join(&first))?, "a");
        // Lo que ya está en la bóveda no se duplica.
        assert_eq!(adopt(vault.path(), &vault.path().join(&first))?, first);
        let text = out.path().join("x.txt");
        fs::write(&text, "")?;
        assert!(adopt(vault.path(), &text).is_err());
        Ok(())
    }
}
