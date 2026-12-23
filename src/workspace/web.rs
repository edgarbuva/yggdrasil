//! Páginas web en una pestaña. La vista web es la de los tableros (`embedded.rs`) y solo vive
//! mientras su pestaña está a la vista: al cambiar a otra se suelta y al volver se carga de
//! nuevo. En Linux los enlaces siguen abriéndose en el navegador.
use super::{panes::Tab, *};

impl Workspace {
    /// Abre un enlace externo de una nota.
    pub(super) fn follow_web(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(any(windows, target_os = "macos"))]
        if is_page(url) && in_app() {
            self.open_web(url.to_owned(), cx);
            window.focus(&self.focus, cx);
            return;
        }
        let _ = window;
        cx.open_url(url);
    }

    /// Abre un archivo de la rama enlazado en una hoja: otra hoja, en la app; un documento, con
    /// su programa. Lo que podría ejecutarse solo se enseña en su carpeta.
    pub(super) fn follow_file(
        &mut self,
        editor: &Entity<input::TextInput>,
        dest: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let note = (self.panes.tabs())
            .find(|tab| tab.editor.as_ref() == Some(editor))
            .and_then(Tab::path)
            .map(Path::to_owned);
        let (dest, anchor) = dest.split_once('#').unwrap_or((dest, ""));
        let page = (anchor.strip_prefix("page=")).map(|n| {
            n.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        });
        let file = note
            .and_then(|note| input::local(note.parent()?, dest))
            .and_then(|path| inside(&self.vault.path, &path));
        let Some(path) = file else {
            return self.announce("Ese archivo ya no está en la rama.", cx);
        };
        if path.extension().is_some_and(|e| e == "md") {
            return self.navigate(Navigation::Open(path), window, cx);
        }
        if document(&path) {
            // El visor del sistema abre por donde quiere: al menos se dice dónde ir.
            if let Some(page) = page.filter(|p| !p.is_empty()) {
                self.announce(format!("Página {page} de «{}».", label(&path)), cx);
            }
            cx.open_with_system(&path);
        } else if let Err(e) = storage::reveal_note(&path) {
            self.explorer.error = Some(format!("No se pudo enseñar el archivo. {e}"));
            cx.notify();
        }
    }
}

/// El archivo de verdad, si está dentro de la rama.
fn inside(root: &Path, path: &Path) -> Option<PathBuf> {
    let real = path.canonicalize().ok().filter(|p| p.is_file())?;
    let local = real.strip_prefix(root.canonicalize().ok()?).ok()?;
    Some(root.join(local))
}

/// Archivos que un programa abre para verlos u oírlos, nunca para ejecutarlos.
fn document(path: &Path) -> bool {
    const KINDS: &[&str] = &[
        "pdf", "txt", "csv", "tsv", "rtf", "docx", "xlsx", "pptx", "odt", "ods", "odp", "epub",
        "pages", "numbers", "key", "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff",
        "heic", "m4a", "mp3", "wav", "aac", "ogg", "opus", "flac", "aiff", "caf", "mp4", "m4v",
        "mov", "mkv", "webm", "avi",
    ];
    path.extension()
        .is_some_and(|e| KINDS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

#[cfg(test)]
mod file_tests {
    use super::{document, inside};
    use std::{fs, path::Path};

    #[test]
    fn only_documents_inside_the_vault_are_opened() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Rama");
        fs::create_dir_all(root.join("adjuntos")).unwrap();
        fs::write(root.join("adjuntos/a.m4a"), "x").unwrap();
        fs::write(dir.path().join("fuera.pdf"), "x").unwrap();
        let found = inside(&root, &root.join("sub/../adjuntos/a.m4a"));
        assert!(found.is_none() || found == Some(root.join("adjuntos/a.m4a")));
        assert_eq!(
            inside(&root, &root.join("adjuntos/a.m4a")),
            Some(root.join("adjuntos/a.m4a"))
        );
        assert_eq!(inside(&root, &root.join("../fuera.pdf")), None);
        assert_eq!(inside(&root, &root.join("adjuntos")), None);
        assert!(document(Path::new("a.M4A")) && document(Path::new("b.pdf")));
        for name in [
            "a.command",
            "a.app",
            "a.exe",
            "a.sh",
            "a.docm",
            "a.html",
            "a",
        ] {
            assert!(!document(Path::new(name)), "{name}");
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
use viewer::is_page;
#[cfg(any(windows, target_os = "macos"))]
pub(super) use viewer::{WebTab, allowed};
#[cfg(any(windows, target_os = "macos"))]
pub(crate) use viewer::{in_app, set_in_app};

#[cfg(any(windows, target_os = "macos"))]
mod viewer {
    use super::*;

    /// Dónde se abren los enlaces externos: en una pestaña o en el navegador del sistema.
    const IN_APP: &str = "web_in_app";

    pub(crate) fn in_app() -> bool {
        storage::setting(IN_APP)
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    pub(crate) fn set_in_app(on: bool, cx: &mut App) {
        storage::remember(cx, IN_APP, on.into());
        cx.refresh_windows();
    }

    /// Solo páginas: un `mailto:` es cosa del programa de correo.
    pub(super) fn is_page(url: &str) -> bool {
        url.starts_with("https://") || url.starts_with("http://")
    }

    pub(in crate::workspace) struct WebTab {
        /// La página que se ve, que cambia al navegar.
        pub url: String,
        pub title: SharedString,
        field: Entity<input::TextInput>,
    }

    /// Lo que se escribe en la barra, como dirección. No busca en ningún sitio: lo que no
    /// parece una dirección no sale de la app.
    fn address(text: &str) -> Option<String> {
        let text = text.trim();
        if text.is_empty() || text.contains(char::is_whitespace) {
            return None;
        }
        if is_page(text) {
            return Some(text.to_owned());
        }
        let host = text.split(['/', '?', '#']).next().unwrap_or_default();
        let (name, port) = host.split_once(':').unwrap_or((host, "0"));
        let plain = !name.is_empty()
            && (name.contains('.') || name == "localhost")
            && port.chars().all(|c| c.is_ascii_digit());
        // En este equipo casi nunca hay certificado.
        let scheme = if name == "localhost" { "http" } else { "https" };
        plain.then(|| format!("{scheme}://{text}"))
    }

    /// A dónde puede ir una página: a otras páginas, nunca a archivos ni a otros programas.
    pub(in crate::workspace) fn allowed(url: &str) -> bool {
        is_page(url) || url.starts_with("about:") || url.starts_with("blob:")
    }

    /// El sitio de una dirección, para la pestaña mientras no llega el título.
    fn site(url: &str) -> SharedString {
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        host.trim_start_matches("www.").to_owned().into()
    }

    impl Workspace {
        pub(in crate::workspace) fn open_web(&mut self, url: String, cx: &mut Context<Self>) {
            let pane = self.panes.active;
            if !self.panes.items[&pane].tab().blank() {
                self.panes.add(pane);
            }
            let field = cx.new(|cx| {
                let mut field = input::with_name(cx, url.clone());
                field.placeholder = "Dirección web".into();
                field.bare = true;
                field
            });
            let title = site(&url);
            self.panes.current().web = Some(WebTab { url, title, field });
            cx.notify();
        }

        /// La página cambió de dirección o de título.
        pub(in crate::workspace) fn web_moved(
            &mut self,
            surface: &std::rc::Rc<embedded::Surface>,
            url: Option<String>,
            title: Option<String>,
            cx: &mut Context<Self>,
        ) {
            let Some(web) = self
                .panes
                .tabs_mut()
                .find(|tab| std::rc::Rc::ptr_eq(&tab.surface, surface))
                .and_then(|tab| tab.web.as_mut())
            else {
                return;
            };
            if let Some(url) = url.filter(|url| is_page(url) && *url != web.url) {
                web.title = site(&url);
                web.field
                    .update(cx, |field, cx| field.set_line(url.clone(), cx));
                web.url = url;
            }
            if let Some(title) = title.filter(|t| !t.trim().is_empty()) {
                web.title = title.trim().to_owned().into();
            }
            cx.notify();
        }

        /// Va a lo escrito en la barra de la pestaña `id`.
        fn go(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
            let Some(tab) = self.panes.tabs_mut().find(|tab| tab.id == id) else {
                return;
            };
            let Some(web) = tab.web.as_mut() else { return };
            let Some(url) = address(&web.field.read(cx).content) else {
                return self.announce("Eso no parece una dirección web.", cx);
            };
            web.title = site(&url);
            web.url = url.clone();
            tab.surface.load(&url);
            window.focus(&self.focus, cx);
            cx.notify();
        }

        pub(in crate::workspace) fn web_view(
            &self,
            tab: &panes::Tab,
            web: &WebTab,
            cx: &Context<Self>,
        ) -> Div {
            let t = theme::of(cx);
            let id = tab.id;
            let button = |name: &'static str, icon, label, step: embedded::Step| {
                let surface = tab.surface.clone();
                ui::icon_button(name, icon, label, None, t).on_click(move |_, _, _| {
                    surface.step(step);
                })
            };
            let outside = web.url.clone();
            let bar = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(2.))
                .h(px(40.))
                .px(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(button("web-back", "back", "Atrás", embedded::Step::Back))
                .child(button(
                    "web-forward",
                    "right",
                    "Adelante",
                    embedded::Step::Forward,
                ))
                .child(button(
                    "web-reload",
                    "restart",
                    "Volver a cargar",
                    embedded::Step::Reload,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .mx(px(6.))
                        .px(px(12.))
                        .py(px(4.))
                        .rounded(t.round(999.))
                        .bg(t.hover)
                        .overflow_hidden()
                        .on_key_down(cx.listener(move |view, e: &KeyDownEvent, window, cx| {
                            if e.keystroke.key == "enter" {
                                cx.stop_propagation();
                                view.go(id, window, cx);
                            }
                        }))
                        .child(web.field.clone()),
                )
                .child(
                    ui::icon_button("web-out", "export", "Abrir en el navegador", None, t)
                        .on_click(move |_, _, cx| cx.open_url(&outside)),
                );
            let page = if tab.surface.failed() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(24.))
                    .text_color(t.muted)
                    .child("No se pudo mostrar la página aquí. Ábrela en el navegador.")
                    .into_any_element()
            } else {
                self.native_page(tab, web.url.clone(), embedded::Content::Web, cx)
            };
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(bar)
                .child(page)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::{address, allowed, site};

        #[test]
        fn only_addresses_are_loaded_and_pages_stay_on_the_web() {
            assert_eq!(address(" ñu.es/a b"), None);
            assert_eq!(address("ñu.es/a").as_deref(), Some("https://ñu.es/a"));
            assert_eq!(
                address("localhost:3000").as_deref(),
                Some("http://localhost:3000")
            );
            assert_eq!(address("http://a.b").as_deref(), Some("http://a.b"));
            for text in [
                "",
                "recetas",
                "file:///c:/x.txt",
                "javascript:alert(1)",
                "C:/x.y",
            ] {
                assert_eq!(address(text), None, "{text}");
            }
            assert!(allowed("https://a.b") && allowed("about:blank"));
            assert!(!allowed("file:///c:/x.txt") && !allowed("ms-settings:"));
            assert_eq!(site("https://www.a.b/c?d"), "a.b");
        }
    }
}
