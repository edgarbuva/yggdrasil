//! Captura rápida: una ventanita para apuntar algo en la nota del día o en la bandeja de
//! entrada sin abrir la bóveda. Se abre con un atajo de todo el sistema mientras Yggdrasil
//! está abierto (macOS y Windows, `hotkey`) o con `yggdrasil --captura`, que se puede poner
//! en un atajo del sistema y abre solo la ventanita.
//!
//! *Memoria:* la ventanita no guarda nada más que el campo de texto y la lista de bóvedas;
//! se destruye al guardar o al cerrarla, y si la app se abrió solo para capturar, se cierra
//! con ella.
use crate::{input, journal, storage, theme, ui};
use gpui::{prelude::*, *};
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

mod hotkey;
pub use hotkey::{Combo, SUPPORTED as HOTKEY_SUPPORTED};

/// Si el atajo de todo el sistema está puesto.
const HOTKEY: &str = "capture_hotkey";
/// Cuál es, si no es el de siempre.
const HOTKEY_KEYS: &str = "capture_hotkey_keys";
/// Dónde va lo apuntado: «diario» o «bandeja».
const TARGET: &str = "capture_target";
/// La nota de la bandeja de entrada, en la raíz de la bóveda.
pub const INBOX: &str = "Bandeja de entrada";
/// Lo más largo que se apunta de una vez.
const MAX_TEXT: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Journal,
    Inbox,
}

impl Target {
    fn key(self) -> &'static str {
        match self {
            Self::Journal => "diario",
            Self::Inbox => "bandeja",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Journal => "Hoja del día",
            Self::Inbox => "Bandeja de entrada",
        }
    }
}

pub fn target() -> Target {
    match storage::setting(TARGET).as_ref().and_then(|v| v.as_str()) {
        Some("bandeja") => Target::Inbox,
        _ => Target::Journal,
    }
}

pub fn set_target(target: Target, cx: &mut App) {
    storage::remember(cx, TARGET, target.key().into());
    cx.refresh_windows();
}

pub fn hotkey_on() -> bool {
    HOTKEY_SUPPORTED
        && storage::setting(HOTKEY)
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
}

/// El atajo está activado pero no se pudo poner: lo tiene otro programa.
pub fn hotkey_taken() -> bool {
    hotkey_on() && !hotkey::active()
}

/// El atajo elegido, o el de siempre.
pub fn combo() -> Combo {
    storage::setting(HOTKEY_KEYS)
        .and_then(|v| Combo::load(&v))
        .unwrap_or_default()
}

/// Cambia el atajo. Si otro programa tiene el nuevo, se queda el que había.
pub fn set_combo(new: &Combo, cx: &mut App) -> Result<(), String> {
    let old = combo();
    hotkey::unregister();
    if !hotkey::register(new) {
        if hotkey_on() {
            hotkey::register(&old);
        }
        return Err(format!("Otro programa ya usa {}.", new.label()));
    }
    storage::remember(cx, HOTKEY_KEYS, new.save());
    storage::remember(cx, HOTKEY, true.into());
    cx.refresh_windows();
    Ok(())
}

pub fn set_hotkey(on: bool, cx: &mut App) {
    storage::remember(cx, HOTKEY, on.into());
    if on {
        hotkey::register(&combo());
    } else {
        hotkey::unregister();
    }
    cx.refresh_windows();
}

/// Pone el atajo, si está activado, y abre la ventanita cada vez que se pulsa.
pub fn init(cx: &mut App) {
    let presses = hotkey::listen();
    if hotkey_on() {
        hotkey::register(&combo());
    }
    let Some(mut presses) = presses else { return };
    cx.spawn(async move |cx| {
        while presses.recv().await.is_some() {
            cx.update(|cx| open(false, cx));
        }
    })
    .detach();
}

/// Lo que se añade a la nota: una viñeta con la hora y, si hay más líneas, dentro de ella.
pub(crate) fn entry(text: &str, now: &jiff::Zoned) -> String {
    let mut lines = text.trim().lines();
    let first = lines.next().unwrap_or_default().trim_end();
    let mut out = format!("- {} {first}", now.strftime("%H:%M"));
    for line in lines {
        out.push('\n');
        if !line.trim().is_empty() {
            out.push_str("  ");
            out.push_str(line.trim_end());
        }
    }
    out
}

/// `note` con `entry` al final: pegada si la nota ya acaba en una viñeta, tras una línea en
/// blanco si no. Respeta los saltos de línea de Windows.
pub(crate) fn appended(note: &str, entry: &str) -> String {
    let breaks = if note.contains("\r\n") { "\r\n" } else { "\n" };
    let entry = entry.replace('\n', breaks);
    let body = note.trim_end_matches(['\n', '\r']);
    if body.is_empty() {
        return format!("{entry}{breaks}");
    }
    let last = body.lines().last().unwrap_or_default().trim_start();
    let gap = if last.starts_with("- ") || last.starts_with("* ") {
        breaks.to_owned()
    } else {
        format!("{breaks}{breaks}")
    };
    format!("{body}{gap}{entry}{breaks}")
}

/// La nota en la que se apunta, sin salir de la bóveda.
fn note_path(
    root: &Path,
    kit: &journal::Kit,
    target: Target,
    now: &jiff::Zoned,
) -> io::Result<PathBuf> {
    let path = match target {
        Target::Journal => journal::daily_path(root, kit, now.date())?,
        Target::Inbox => root.join(format!("{INBOX}.md")),
    };
    journal::ensure_parent(root, &path)?;
    Ok(path)
}

/// Apunta `text` en la nota del día o en la bandeja de `root`, y la crea si no existe (la
/// del día, con su plantilla). Guarda como la app: si alguien la cambió a la vez, junta los
/// dos textos. Devuelve la nota.
pub(crate) fn store(
    root: &Path,
    kit: &journal::Kit,
    target: Target,
    text: &str,
    now: &jiff::Zoned,
    registry: Option<&Path>,
) -> io::Result<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        return Err(io::Error::other("No hay nada que apuntar."));
    }
    if text.len() > MAX_TEXT {
        return Err(io::Error::other("Es demasiado largo para una captura."));
    }
    let path = note_path(root, kit, target, now)?;
    if fs::symlink_metadata(&path).is_ok_and(|meta| !meta.is_file()) {
        return Err(io::Error::other("La hoja no es un archivo normal."));
    }
    if !path.exists() {
        let title = path.file_stem().unwrap_or_default().to_string_lossy();
        let start = match target {
            Target::Journal => journal::daily_text(root, kit, &title, now)?,
            Target::Inbox => format!("# {INBOX}\n"),
        };
        match fs::File::create_new(&path) {
            Ok(mut file) => file.write_all(start.as_bytes())?,
            // Otro la creó a la vez: se apunta en la suya.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    let disk = crate::workspace::outside::read(&path)?;
    let new = appended(&disk, &entry(text, now));
    crate::workspace::outside::save(registry, &path, &disk, &new)?;
    Ok(path)
}

/// La ventanita abierta, para no abrir dos.
#[derive(Default)]
struct Open(Option<WindowHandle<Capture>>);

impl Global for Open {}

/// Abre la ventanita, o la trae delante si ya está. `alone`: la app se abrió solo para
/// esto y se cierra con ella.
pub fn open(alone: bool, cx: &mut App) {
    cx.activate(true);
    if let Some(handle) = cx.try_global::<Open>().and_then(|open| open.0) {
        let shown = handle.update(cx, |view, window, cx| {
            window.activate_window();
            window.focus(&view.field.focus_handle(cx), cx);
        });
        if shown.is_ok() {
            return;
        }
    }
    // La bóveda de la ventana activa, o la de cualquiera, va primero.
    let here: Option<PathBuf> = cx
        .active_window()
        .into_iter()
        .chain(cx.windows())
        .filter_map(|w| w.downcast::<crate::workspace::Workspace>())
        .find_map(|w| w.read(cx).ok().map(|v| v.vault_path().to_owned()));
    let bounds = Bounds::centered(None, size(px(520.), px(196.)), cx);
    let options = WindowOptions {
        // La barra del sistema, opaca: nada queda bajo sus botones y se puede arrastrar.
        titlebar: Some(TitlebarOptions {
            title: Some("Captura rápida".into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_background: theme::background(cx),
        is_resizable: false,
        is_minimizable: false,
        app_id: Some(crate::APP_ID.into()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| Capture::new(here, alone, cx));
        let focus = view.read(cx).field.focus_handle(cx);
        window.focus(&focus, cx);
        view
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(handle) => cx.update(|cx| cx.set_global(Open(Some(handle)))),
        Err(e) => {
            eprintln!("No se pudo abrir la captura rápida: {e:?}");
            if alone {
                cx.update(|cx| cx.quit());
            }
        }
    })
    .detach();
}

struct Capture {
    field: Entity<input::TextInput>,
    vaults: Vec<PathBuf>,
    vault: usize,
    target: Target,
    error: Option<String>,
    saving: bool,
    alone: bool,
}

impl Capture {
    fn new(here: Option<PathBuf>, alone: bool, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = "Apunta algo y pulsa Intro".into();
            field
        });
        let mut vaults: Vec<PathBuf> = storage::registry()
            .and_then(|file| storage::registered_paths(&file))
            .unwrap_or_default();
        if let Some(here) = here {
            vaults.retain(|v| *v != here);
            vaults.insert(0, here);
        }
        // Al cerrar la ventanita, se suelta del todo.
        cx.on_release(|_, cx| {
            if cx.has_global::<Open>() {
                cx.set_global(Open(None));
            }
        })
        .detach();
        Self {
            field,
            vaults,
            vault: 0,
            target: target(),
            error: None,
            saving: false,
            alone,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.remove_window();
        if self.alone {
            cx.quit();
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let text = self.field.read(cx).content.to_string();
        if text.trim().is_empty() {
            return self.close(window, cx);
        }
        let Some(root) = self.vaults.get(self.vault).cloned() else {
            self.error = Some("No hay ninguna rama. Crea una en Drasil.".into());
            return cx.notify();
        };
        self.saving = true;
        self.error = None;
        cx.notify();
        let target = self.target;
        let task = cx.background_executor().spawn(async move {
            let data = storage::data()?;
            let kit = journal::Kit::load(&data);
            let registry = storage::registry_in(&data);
            store(
                &root,
                &kit,
                target,
                &text,
                &jiff::Zoned::now(),
                Some(&registry),
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |view, window, cx| match result {
                Ok(_) => view.close(window, cx),
                Err(e) => {
                    view.saving = false;
                    view.error = Some(format!("No se pudo apuntar: {e}"));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "enter" => self.save(window, cx),
            "escape" => self.close(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn choose(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.target = target;
        set_target(target, cx);
        // Se sigue escribiendo sin volver a pulsar el campo.
        window.focus(&self.field.focus_handle(cx), cx);
    }
}

impl Render for Capture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let vault = self
            .vaults
            .get(self.vault)
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        let many = self.vaults.len() > 1;
        let targets = [Target::Journal, Target::Inbox].map(|target| {
            crate::settings::segment(target.label(), self.target == target, t)
                .on_click(cx.listener(move |view, _, window, cx| view.choose(target, window, cx)))
        });
        div()
            .size_full()
            .bg(t.canvas)
            .text_color(t.text)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .on_key_down(cx.listener(Self::key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .children(targets)
                    .child(div().flex_1())
                    .children(vault.map(|name| {
                        div()
                            .id("capture-vault")
                            .role(Role::Button)
                            .aria_label(SharedString::from(format!("Rama: {name}")))
                            .px(px(8.))
                            .h(px(28.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .rounded(t.round(6.))
                            .text_size(px(12.5))
                            .text_color(t.muted)
                            .child(ui::icon("vault", 14., t.muted))
                            .child(name)
                            .when(many, |d| {
                                d.cursor_pointer()
                                    .hover(|s| s.bg(t.hover))
                                    .child(ui::icon("chevron-right", 12., t.faint))
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.vault = (view.vault + 1) % view.vaults.len();
                                        window.focus(&view.field.focus_handle(cx), cx);
                                        cx.notify();
                                    }))
                            })
                    })),
            )
            .child(
                div()
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(t.round(8.))
                    .border_1()
                    .border_color(t.line_strong)
                    .child(self.field.clone()),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(if self.error.is_some() {
                        t.danger
                    } else {
                        t.faint
                    })
                    .child(match (&self.error, self.saving) {
                        (Some(error), _) => error.clone(),
                        (None, true) => "Apuntando…".to_owned(),
                        (None, false) => "Intro apunta con la hora · Esc cierra".to_owned(),
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Target, appended, entry, journal, store};
    use std::{fs, io};

    fn at(time: &str) -> jiff::Zoned {
        format!("2026-12-19T{time}[Europe/Madrid]").parse().unwrap()
    }

    #[test]
    fn an_entry_is_a_bullet_with_the_time() {
        assert_eq!(
            entry("  Llamar a Ana  ", &at("09:05")),
            "- 09:05 Llamar a Ana"
        );
        assert_eq!(
            entry("Idea\n\n detalle ñ \n", &at("23:59")),
            "- 23:59 Idea\n\n   detalle ñ"
        );
        assert_eq!(appended("", "- a"), "- a\n");
        assert_eq!(appended("# Hoy\n", "- a"), "# Hoy\n\n- a\n");
        assert_eq!(appended("# Hoy\n\n- a\n\n\n", "- b"), "# Hoy\n\n- a\n- b\n");
        assert_eq!(
            appended("Texto\r\n", "- b\nmás"),
            "Texto\r\n\r\n- b\r\nmás\r\n"
        );
    }

    #[test]
    fn captures_go_to_the_day_or_the_inbox() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let kit = journal::Kit::default();
        let path = store(root, &kit, Target::Journal, "Primera", &at("10:00"), None)?;
        assert!(path.starts_with(root));
        store(root, &kit, Target::Journal, "Segunda", &at("10:30"), None)?;
        let day = fs::read_to_string(&path)?;
        assert!(day.ends_with("- 10:00 Primera\n- 10:30 Segunda\n"), "{day}");
        let inbox = store(root, &kit, Target::Inbox, "Comprar pan", &at("11:00"), None)?;
        assert_eq!(inbox, root.join("Bandeja de entrada.md"));
        assert_eq!(
            fs::read_to_string(&inbox)?,
            "# Bandeja de entrada\n\n- 11:00 Comprar pan\n"
        );
        assert!(store(root, &kit, Target::Inbox, "  \n ", &at("11:00"), None).is_err());
        Ok(())
    }
}
