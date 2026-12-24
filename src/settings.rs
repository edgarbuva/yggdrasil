//! Configuración: un panel sobre la ventana, con la app, las conexiones de IA y su historial.
use crate::features::Welcome;
use crate::{
    access::{self, Access, Level},
    budget,
    history::{self, Change},
    mcp::sessions,
    motion, picker, storage,
    theme::{self, Theme},
    ui,
};
use gpui::{prelude::*, *};
use serde_json::json;
use std::{
    io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_CHANGES: usize = 200;
/// Dónde se proponen las bóvedas nuevas.
pub const FOLDER: &str = "vaults_folder";

actions!(yggdrasil, [OpenSettings]);

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Appearance,
    Writing,
    Storage,
    Ai,
    History,
    Plugins,
    About,
}

/// Página, icono, nombre y el grupo de la barra lateral al que pertenece.
const PAGES: [(Page, &str, &str, &str); 7] = [
    (Page::Appearance, "sun", "Apariencia", "App"),
    (Page::Writing, "pencil", "Escritura", "App"),
    (Page::Storage, "vault", "Ramas y rendimiento", "App"),
    (Page::Ai, "spark", "Inteligencia artificial", "Conexiones"),
    (Page::Plugins, "code", "Plugins", "Conexiones"),
    (Page::History, "clock", "Historial", "Conexiones"),
    (Page::About, "down", "Actualizaciones y ayuda", "Drasil"),
];

mod plugins;

pub struct Settings {
    page: Page,
    focus: FocusHandle,
    access: Access,
    vaults: Vec<PathBuf>,
    changes: Vec<Change>,
    folder: Option<PathBuf>,
    /// Resultado de lo último que se pidió, y si salió bien.
    notice: Option<(bool, String)>,
    busy: bool,
    /// Nombre con el que se firman los comentarios hechos desde la app.
    author: Entity<crate::input::TextInput>,
    _author_edits: Subscription,
    /// Carpetas y formato de las notas diarias, únicas y de plantilla.
    journal: Vec<(&'static str, Entity<crate::input::TextInput>, Subscription)>,
    plugins: plugins::PluginsPage,
    /// Minutos del bloqueo por inactividad si hay contraseña puesta (0, solo al abrir).
    lock: Option<u32>,
    /// Escribiendo la contraseña nueva (dos veces) o la actual para quitarla.
    lock_form: Option<LockForm>,
    /// Los temas propios que se pueden elegir.
    themes: Vec<crate::themes::Entry>,
    /// Cuánto duran y ocupan las copias de las notas.
    limits: Option<crate::snapshots::Limits>,
    /// Una carpeta «Memoria» de antes que se puede adoptar en lugar de crear otra.
    found_memory: bool,
    /// Esperando a que se pulse el atajo nuevo de la captura rápida.
    recording: Option<Subscription>,
}

struct LockForm {
    removing: bool,
    first: Entity<crate::secret::Secret>,
    second: Option<Entity<crate::secret::Secret>>,
}

struct Loaded {
    access: Access,
    vaults: Vec<PathBuf>,
    changes: Vec<Change>,
    folder: Option<PathBuf>,
    lock: Option<u32>,
    limits: Option<crate::snapshots::Limits>,
    /// Una carpeta «Memoria» de antes que se puede adoptar en lugar de crear otra.
    found_memory: bool,
}

fn load() -> io::Result<Loaded> {
    let data = storage::data()?;
    Ok(Loaded {
        access: Access::load(&data),
        vaults: storage::registered_paths(&storage::registry_in(&data))?,
        changes: history::list(&data, MAX_CHANGES),
        folder: folder(),
        lock: crate::lock::load(&data).map(|c| c.idle),
        limits: Some(crate::snapshots::limits(&data)),
        found_memory: access::found_memory(&data, MEMORY),
    })
}

/// Carpeta elegida para las bóvedas nuevas, si sigue existiendo.
pub fn folder() -> Option<PathBuf> {
    storage::setting(FOLDER)
        .and_then(|value| value.as_str().map(PathBuf::from))
        .filter(|path| path.is_dir())
}

/// Abre la configuración sobre la ventana activa, o la deja como estaba si ya está abierta.
pub fn open(cx: &mut App) {
    crate::overlay::open(
        "settings",
        |window, cx| {
            let focus = cx.focus_handle();
            let view = cx.new(|cx| {
                // Al volver a la ventana se ve lo que la IA hizo mientras tanto.
                cx.observe_window_activation(window, |view: &mut Settings, window, cx| {
                    if window.is_window_active() {
                        view.reload(cx);
                    }
                })
                .detach();
                let author = cx.new(|cx| {
                    let saved = storage::setting(crate::comments::AUTHOR)
                        .and_then(|value| value.as_str().map(str::to_owned))
                        .unwrap_or_default();
                    let mut field = crate::input::with_name(cx, saved);
                    field.placeholder = crate::comments::me().into();
                    field.bare = true;
                    field
                });
                let author_edits =
                    cx.subscribe(&author, |_, field, _: &crate::input::Edited, cx| {
                        let name = field.read(cx).content.trim().to_owned();
                        let saved = storage::data().and_then(|data| {
                            storage::revise(&data, crate::comments::AUTHOR, |_| json!(name))
                        });
                        if let Err(error) = saved {
                            eprintln!("No se pudo guardar tu nombre. {error}");
                        }
                    });
                let journal = journal_fields(cx);
                let mut view = Settings {
                    author,
                    _author_edits: author_edits,
                    journal,
                    page: Page::Appearance,
                    focus: focus.clone(),
                    access: Access::default(),
                    vaults: vec![],
                    changes: vec![],
                    folder: None,
                    notice: None,
                    busy: false,
                    plugins: Default::default(),
                    lock: None,
                    lock_form: None,
                    themes: vec![],
                    limits: None,
                    found_memory: false,
                    recording: None,
                };
                view.reload(cx);
                view
            });
            (view.into(), focus)
        },
        cx,
    );
}

/// Nombre de la rama de memoria que se crea o se adopta.
const MEMORY: &str = "Memoria";

/// Lo que otro programa necesita para arrancar el servidor.
fn launcher() -> io::Result<String> {
    let exe = std::env::current_exe()?;
    exe.to_str()
        .map(String::from)
        .ok_or_else(|| io::Error::other("La ruta de Drasil no se puede escribir como texto."))
}

fn snippet() -> io::Result<String> {
    let config = json!({
        "mcpServers": { "yggdrasil": { "command": launcher()?, "args": ["--mcp"] } }
    });
    Ok(serde_json::to_string_pretty(&config)?)
}

fn claude(args: &[&str]) -> io::Result<std::process::Output> {
    let run = |name: &str| {
        crate::ask::claude(name)
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
    };
    match run("claude") {
        // Instalado con npm, en Windows es un guion y no un programa.
        Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::NotFound => run("claude.cmd"),
        result => result,
    }
}

/// Registra el servidor en Claude Code para todos los proyectos.
fn connect() -> io::Result<String> {
    let exe = launcher()?;
    let missing = |e: io::Error| {
        if e.kind() == io::ErrorKind::NotFound {
            io::Error::other("No se encontró Claude Code en este equipo.")
        } else {
            e
        }
    };
    // Si ya estaba, quizá apunta a otra copia de Yggdrasil.
    claude(&["mcp", "remove", "--scope", "user", "yggdrasil"]).map_err(missing)?;
    let added = claude(&[
        "mcp",
        "add",
        "--scope",
        "user",
        "yggdrasil",
        "--",
        &exe,
        "--mcp",
    ])?;
    if !added.status.success() {
        let error = String::from_utf8_lossy(&added.stderr);
        return Err(io::Error::other(error.trim().to_owned()));
    }
    // Los hooks de la memoria de sesiones también tienen que apuntar a esta copia.
    if Access::load(&storage::data()?).sessions {
        sessions::configure(&sessions::claude_settings()?, Some(&exe))?;
    }
    Ok("Claude Code ya está conectado. Abre una sesión nueva para usarlo.".into())
}

/// Enciende o apaga los resúmenes de sesión: el permiso y los hooks de Claude Code, a la vez.
fn remember_sessions(on: bool) -> io::Result<Option<String>> {
    let file = sessions::claude_settings()?;
    if on {
        sessions::configure(&file, Some(&launcher()?))?;
    } else {
        sessions::configure(&file, None)?;
    }
    Access::change(&storage::data()?, |access| access.sessions = on)?;
    Ok(Some(if on {
        "Claude Code guardará un resumen de cada sesión. Abre una sesión nueva para usarlo.".into()
    } else {
        "Ya no se guardan resúmenes de sesión. Los que hay se quedan en la rama.".into()
    }))
}

fn ago(when: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    match now.saturating_sub(when) / 60_000 {
        0 => "ahora mismo".into(),
        n @ 1..60 => format!("hace {n} min"),
        n @ 60..1440 => format!("hace {} h", n / 60),
        n @ 1440..2880 => format!("hace {} día", n / 1440),
        n => format!("hace {} días", n / 1440),
    }
}

fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn about(change: &Change) -> String {
    let action = change.action.label();
    match &change.to {
        Some(to) => format!("{action} {} a {to}", change.path),
        None if change.path.is_empty() => format!("{action} {}", label(&change.vault)),
        None => format!("{action} {}", change.path),
    }
}

impl Settings {
    /// Escucha la próxima combinación de teclas, antes que nadie, para el atajo de captura.
    /// Pulsar otra vez el botón, o Esc, lo deja.
    fn record_hotkey(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.recording.take().is_some() {
            return cx.notify();
        }
        self.notice = None;
        let view = cx.weak_entity();
        let here = window.window_handle();
        self.recording = Some(cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != here {
                return;
            }
            cx.stop_propagation();
            let key = event.keystroke.clone();
            // El código de la tecla solo se sabe ahora, mientras se atiende.
            let pressed = crate::capture::Combo::pressed(&key);
            let view = view.clone();
            cx.defer(move |cx| {
                view.update(cx, |v, cx| {
                    let plain = !key.modifiers.modified();
                    match pressed {
                        _ if plain && key.key == "escape" => {}
                        Ok(combo) => return v.use_hotkey(&combo, cx),
                        Err(why) => {
                            v.notice = Some((false, why.to_owned()));
                            return cx.notify();
                        }
                    }
                    v.recording = None;
                    cx.notify();
                })
                .ok();
            });
        }));
        cx.notify();
    }

    fn use_hotkey(&mut self, combo: &crate::capture::Combo, cx: &mut Context<Self>) {
        self.recording = None;
        self.notice = Some(match crate::capture::set_combo(combo, cx) {
            Ok(()) => (
                true,
                format!("La captura rápida se abre con {}.", combo.label()),
            ),
            Err(why) => (false, why),
        });
        cx.notify();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        // Al volver del editor con el que se retoca un tema, se ve ya cambiado.
        if let Err(e) = theme::refresh_custom(cx) {
            self.notice = Some((false, e));
        }
        if let Ok(data) = storage::data() {
            self.themes = crate::themes::list(&data, &crate::themes::plugins(cx));
        }
        let job = cx.background_executor().spawn(async { load() });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                match result {
                    Ok(loaded) => {
                        view.access = loaded.access;
                        view.vaults = loaded.vaults;
                        view.changes = loaded.changes;
                        view.folder = loaded.folder;
                        view.lock = loaded.lock;
                        view.limits = loaded.limits;
                        view.found_memory = loaded.found_memory;
                    }
                    Err(e) => view.notice = Some((false, e.to_string())),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_lock(&mut self, removing: bool, window: &mut Window, cx: &mut Context<Self>) {
        use crate::secret::{Secret, Submit};
        let first = cx.new(|cx| {
            Secret::new(
                if removing {
                    "Contraseña actual"
                } else {
                    "Contraseña nueva"
                },
                cx,
            )
        });
        let second = (!removing).then(|| cx.new(|cx| Secret::new("Repítela", cx)));
        for field in std::iter::once(&first).chain(second.as_ref()) {
            cx.subscribe_in(field, window, |view, _, _: &Submit, window, cx| {
                view.finish_lock(window, cx)
            })
            .detach();
        }
        window.focus(&first.read(cx).handle(), cx);
        self.lock_form = Some(LockForm {
            removing,
            first,
            second,
        });
        self.notice = None;
        cx.notify();
    }

    fn finish_lock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.lock_form.take() else {
            return;
        };
        // Los campos desaparecen: sin esto, Escape ya no cerraría el panel.
        window.focus(&self.focus, cx);
        let first = form.first.update(cx, |f, cx| f.take(cx));
        if form.removing {
            self.run(cx, move || {
                let data = storage::data()?;
                let Some(config) = crate::lock::load(&data) else {
                    return Ok(None);
                };
                if !config.check(&first) {
                    return Err(io::Error::other("Esa no es la contraseña."));
                }
                crate::lock::clear(&data)?;
                Ok(Some("Se quitó la contraseña.".into()))
            });
            return;
        }
        let second = form
            .second
            .map(|s| s.update(cx, |f, cx| f.take(cx)))
            .unwrap_or_default();
        if first != second {
            self.notice = Some((false, "Las dos contraseñas no coinciden.".into()));
            cx.notify();
            return;
        }
        self.run(cx, move || {
            let data = storage::data()?;
            crate::lock::set(&data, &first, 0)?;
            crate::lock::beat(&data);
            Ok(Some(
                "Listo: Drasil pedirá la contraseña cada vez que se abra.".into(),
            ))
        });
    }

    fn lock_rows(&self, cx: &Context<Self>) -> Vec<Div> {
        let t = theme::of(cx);
        if let Some(form) = &self.lock_form {
            let mut fields = div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .w(px(260.))
                .max_w_full()
                .child(form.first.clone());
            if let Some(second) = &form.second {
                fields = fields.child(second.clone());
            }
            let label = if form.removing { "Quitar" } else { "Guardar" };
            return vec![
                row(
                    if form.removing {
                        "Quitar la contraseña"
                    } else {
                        "Poner contraseña"
                    },
                    format!(
                        "Al menos {} caracteres. Si la olvidas, no hay forma de recuperarla \
                         desde la app.",
                        crate::lock::MIN
                    ),
                    t,
                )
                .child(
                    fields.child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                ui::button("lock-ok", label, ui::Kind::Primary, !self.busy, t)
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.finish_lock(window, cx)
                                    })),
                            )
                            .child(
                                ui::button("lock-cancel", "Cancelar", ui::Kind::Plain, true, t)
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.lock_form = None;
                                        window.focus(&view.focus, cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
                ),
            ];
        }
        let Some(idle) = self.lock else {
            return vec![
                row(
                    "Bloquear con contraseña",
                    "Drasil la pedirá al abrirse. De la contraseña solo se guarda su huella.",
                    t,
                )
                .child(
                    ui::button("lock-set", "Poner contraseña…", ui::Kind::Plain, true, t).on_click(
                        cx.listener(|view, _, window, cx| view.open_lock(false, window, cx)),
                    ),
                ),
            ];
        };
        let mut choice = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .gap(px(2.))
            .p(px(2.))
            .rounded(t.round(999.))
            .bg(t.hover);
        for (minutes, text) in [
            (0, "Solo al abrir"),
            (5, "5 min"),
            (15, "15 min"),
            (60, "1 hora"),
        ] {
            choice = choice.child(segment(text, idle == minutes, t).on_click(cx.listener(
                move |view, _, _, cx| {
                    view.run(cx, move || {
                        crate::lock::set_idle(&storage::data()?, minutes)?;
                        Ok(None)
                    })
                },
            )));
        }
        vec![
            row(
                "Bloqueada con contraseña",
                "Se pide al abrir Drasil. Mientras está bloqueada, la IA tampoco puede leer \
                 ni cambiar nada.",
                t,
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        ui::button("lock-now", "Bloquear ahora", ui::Kind::Plain, true, t)
                            .on_click(|_, _, cx| crate::lockscreen::lock_now(cx)),
                    )
                    .child(
                        ui::button("lock-remove", "Quitar…", ui::Kind::Plain, true, t).on_click(
                            cx.listener(|view, _, window, cx| view.open_lock(true, window, cx)),
                        ),
                    ),
            ),
            row(
                "Bloquear tras un rato sin usarla",
                "Sin teclas ni clics durante ese tiempo, vuelve a pedir la contraseña.",
                t,
            )
            .child(choice),
        ]
    }

    /// Hace algo fuera de la interfaz, cuenta cómo fue y vuelve a leerlo todo.
    fn run(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> io::Result<Option<String>> + Send + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.notice = None;
        cx.notify();
        let job = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                view.busy = false;
                view.notice = match result {
                    Ok(text) => text.map(|text| (true, text)),
                    Err(e) => Some((false, e.to_string())),
                };
                view.reload(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn permit(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Access) + Send + 'static) {
        self.run(cx, move || {
            Access::change(&storage::data()?, edit)?;
            Ok(None)
        });
    }

    fn pick(
        &mut self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static,
    ) {
        let dialog = picker::choose(cx);
        cx.spawn(async move |this, cx| {
            let result = dialog.await;
            this.update(cx, |view, cx| match result {
                Ok(Some(path)) => then(view, path, cx),
                Ok(None) => {}
                Err(e) => {
                    view.notice = Some((false, e));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn appearance(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let [colors, make] = self.theme_rows(cx);
        page("Apariencia", "Cómo se ven las hojas y las ventanas.", t).child(group(
            t,
            [
                row("Tema", "Claro, oscuro o el del sistema.", t).child(ui::theme_switch(cx)),
                row("Vista", "Se cambia al momento, sin reiniciar.", t).child(layout_choice(cx)),
                colors,
                make,
                {
                    let on = theme::glass(cx);
                    row(
                        "Ventanas translúcidas",
                        "Deja ver el escritorio, difuminado, detrás de las hojas.",
                        t,
                    )
                    .child(
                        switch("glass", "Ventanas translúcidas", on, t)
                            .on_click(move |_, _, cx| theme::set_glass(!on, cx)),
                    )
                },
                {
                    let on = theme::wide(cx);
                    row(
                        "Contenido a todo el ancho",
                        "La hoja ocupa toda la ventana en vez de una columna de lectura.",
                        t,
                    )
                    .child(
                        switch("wide", "Contenido a todo el ancho", on, t)
                            .on_click(move |_, _, cx| theme::set_wide(!on, cx)),
                    )
                },
            ],
        ))
    }

    /// El tema de fábrica, los propios y cómo hacer uno.
    fn theme_rows(&self, cx: &Context<Self>) -> [Div; 2] {
        let t = theme::of(cx);
        let current = theme::custom(cx);
        let mut choice = div().flex().flex_wrap().gap(px(6.));
        let all = std::iter::once(None).chain(self.themes.iter().map(Some));
        for (i, entry) in all.enumerate() {
            let name: SharedString = match entry {
                Some(entry) => entry.name.clone().into(),
                None => "Fresno y savia".into(),
            };
            let on = entry.map(|e| e.id.as_str()) == current;
            let entry = entry.cloned();
            let ring = t.text;
            choice = choice.child(
                div()
                    .id(("theme", i))
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .aria_selected(on)
                    .h(px(30.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .max_w(px(220.))
                    .rounded(t.round(999.))
                    .border_1()
                    .border_color(if on { t.accent } else { t.line_strong })
                    .when(on, |d| d.bg(t.accent_soft))
                    .text_size(px(12.5))
                    .cursor_pointer()
                    .tab_index(0)
                    .focus_visible(move |s| s.border_color(ring))
                    .child(div().truncate().child(name))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.notice = theme::set_custom(entry.as_ref(), cx)
                            .err()
                            .map(|e| (false, e));
                        cx.notify();
                    })),
            );
        }
        [
            row(
                "Colores",
                "El tema de la app o uno propio. Cada uno tiene su tono claro y su oscuro.",
                t,
            )
            .child(choice),
            row(
                "Hacer un tema",
                "Crea un archivo con todos los colores para cambiarlos. Al volver aquí se aplica.",
                t,
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        ui::button("theme-folder", "Abrir carpeta", ui::Kind::Plain, true, t)
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.run(cx, || {
                                    crate::themes::explore(&storage::data()?)?;
                                    Ok(None)
                                })
                            })),
                    )
                    .child(
                        ui::button("theme-new", "Crear", ui::Kind::Plain, !self.busy, t).on_click(
                            cx.listener(|view, _, _, cx| {
                                view.run(cx, || {
                                let data = storage::data()?;
                                let path = crate::themes::create(&data)?;
                                crate::themes::explore(&data)?;
                                Ok(Some(format!(
                                    "Creado «{}». Ábrelo con un editor de texto y elígelo arriba.",
                                    label(&path)
                                )))
                            })
                            }),
                        ),
                    ),
            ),
        ]
    }

    fn writing(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        #[cfg(any(windows, target_os = "macos"))]
        let web = {
            use crate::workspace::web;
            let on = web::in_app();
            Some(
                row(
                    "Abrir los enlaces web en una pestaña",
                    "Al pulsar un enlace, la página se ve dentro de Drasil. Si no, se abre en \
                     tu navegador.",
                    t,
                )
                .child(
                    switch("web", "Abrir los enlaces web en una pestaña", on, t)
                        .on_click(move |_, _, cx| web::set_in_app(!on, cx)),
                ),
            )
        };
        #[cfg(not(any(windows, target_os = "macos")))]
        let web = None;
        page("Escritura", "Cómo se abren las hojas y quién las firma.", t)
            .child(title("Hojas", t))
            .child(group(
                t,
                [
                    {
                        let on = crate::input::raw_default();
                        row(
                            "Abrir las hojas en Markdown puro",
                            "El archivo tal cual, con colores, en vez del editor por bloques.",
                            t,
                        )
                        .child(
                            switch("raw", "Abrir las hojas en Markdown puro", on, t)
                                .on_click(move |_, _, cx| crate::input::set_raw_default(!on, cx)),
                        )
                    },
                    {
                        let on = crate::input::preview_default();
                        row(
                            "Vista previa automática",
                            "Al pasar a Markdown puro, la hoja con formato aparece al lado. Si \
                             no, se abre con su botón.",
                            t,
                        )
                        .child(
                            switch("preview", "Vista previa automática", on, t).on_click(
                                move |_, _, cx| crate::input::set_preview_default(!on, cx),
                            ),
                        )
                    },
                    {
                        let on = crate::input::peek_with_key();
                        row(
                            "Vista previa de enlaces solo con una tecla",
                            if cfg!(target_os = "macos") {
                                "Al pasar sobre un [[enlace]], su hoja se asoma solo si pulsas ⌘. \
                                 Si no, sale tras una pausa."
                            } else {
                                "Al pasar sobre un [[enlace]], su hoja se asoma solo si pulsas \
                                 Ctrl. Si no, sale tras una pausa."
                            },
                            t,
                        )
                        .child(
                            switch("peek", "Vista previa de enlaces solo con una tecla", on, t)
                                .on_click(move |_, _, cx| crate::input::set_peek_with_key(!on, cx)),
                        )
                    },
                ]
                .into_iter()
                .chain(web),
            ))
            .child(title("Diario y plantillas", t))
            .child(group(
                t,
                self.journal.iter().map(|(key, field, _)| {
                    let (name, about) = match *key {
                        crate::journal::DAILY_FOLDER => (
                            "Carpeta del diario",
                            "Donde nace la hoja de cada día. Mayús+D abre la de hoy.",
                        ),
                        crate::journal::DAILY_FORMAT => (
                            "Nombre de cada día",
                            "%Y año, %m mes, %d día. Con «/» se reparte en carpetas: %Y/%m-%d.",
                        ),
                        crate::journal::DAILY_TEMPLATE => (
                            "Plantilla del diario",
                            "Nombre de la plantilla con la que nace cada día. Vacío, ninguna.",
                        ),
                        _ => (
                            "Carpeta de hojas únicas",
                            "Donde nacen las hojas con fecha y hora por nombre. Vacío, la raíz.",
                        ),
                    };
                    row(name, about, t).child(
                        div()
                            .w(px(200.))
                            .max_w_full()
                            .px(px(12.))
                            .py(px(6.))
                            .rounded(t.round(999.))
                            .border_1()
                            .border_color(t.line_strong)
                            .overflow_hidden()
                            .child(field.clone()),
                    )
                })
                .chain(std::iter::once(row(
                    "Plantillas",
                    "Se guardan en la carpeta de sistema .yggdrasil/templates de cada rama. \
                     Créalas, cámbialas o bórralas desde la paleta; admiten {{titulo}}, \
                     {{fecha}} y {{hora}}.",
                    t,
                ))),
            ))
            .child(title("Captura rápida", t))
            .child(group(t, {
                let target = crate::capture::target();
                let mut rows = vec![
                    row(
                        "Dónde se apunta",
                        "Lo que escribes en la captura rápida va, con la hora, a la hoja del día \
                         o a «Bandeja de entrada» en la raíz de la rama.",
                        t,
                    )
                    .child(div().flex().gap(px(4.)).children(
                        [crate::capture::Target::Journal, crate::capture::Target::Inbox].map(
                            |choice| {
                                segment(choice.label(), target == choice, t).on_click(
                                    move |_, _, cx| crate::capture::set_target(choice, cx),
                                )
                            },
                        ),
                    )),
                ];
                if crate::capture::HOTKEY_SUPPORTED {
                    let on = crate::capture::hotkey_on();
                    let keys = crate::capture::combo().label();
                    let about = if crate::capture::hotkey_taken() {
                        format!("Otro programa ya usa {keys}. Elige otras teclas aquí debajo.")
                    } else {
                        format!(
                            "{keys} abre la captura desde cualquier programa mientras Drasil \
                             está abierto."
                        )
                    };
                    rows.push(row("Atajo de todo el sistema", about, t).child(
                        switch("capture-hotkey", "Atajo de todo el sistema", on, t)
                            .on_click(move |_, _, cx| crate::capture::set_hotkey(!on, cx)),
                    ));
                    let recording = self.recording.is_some();
                    let usual = crate::capture::combo() == crate::capture::Combo::default();
                    rows.push(
                        row(
                            "Teclas del atajo",
                            if recording {
                                "Pulsa las teclas nuevas, o Esc para dejar las que hay."
                            } else {
                                "Con Ctrl o la tecla de comando, o una tecla de función."
                            },
                            t,
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(4.))
                                .child(
                                    ui::button(
                                        "capture-keys",
                                        if recording {
                                            "Pulsa las teclas…".to_owned()
                                        } else {
                                            crate::capture::combo().label()
                                        },
                                        ui::Kind::Plain,
                                        true,
                                        t,
                                    )
                                    .on_click(cx.listener(|v, _, w, cx| v.record_hotkey(w, cx))),
                                )
                                .when(!usual && !recording, |d| {
                                    d.child(
                                        ui::icon_button(
                                            "capture-keys-reset",
                                            "restore",
                                            "Volver al atajo de siempre",
                                            None,
                                            t,
                                        )
                                        .on_click(cx.listener(|v, _, _, cx| {
                                            v.use_hotkey(&crate::capture::Combo::default(), cx)
                                        })),
                                    )
                                }),
                        ),
                    );
                } else {
                    rows.push(row(
                        "Atajo de todo el sistema",
                        "Pon «yggdrasil --captura» en un atajo de tu escritorio: abre solo la \
                         ventanita, sin la rama.",
                        t,
                    ));
                }
                rows
            }))
            .child(title("Comentarios", t))
            .child(group(
                t,
                [row(
                    "Tu nombre",
                    "Firma los comentarios que haces. Vacío, usa el del sistema.",
                    t,
                )
                .child(
                    div()
                        .w(px(200.))
                        .max_w_full()
                        .px(px(12.))
                        .py(px(6.))
                        .rounded(t.round(999.))
                        .border_1()
                        .border_color(t.line_strong)
                        .overflow_hidden()
                        .child(self.author.clone()),
                )],
            ))
    }

    fn storage(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let folder = match &self.folder {
            Some(path) => ui::short_path(path),
            None => "Junto a la última rama".into(),
        };
        let current = budget::mode(cx);
        let mut choice = div()
            .flex()
            .flex_none()
            .gap(px(2.))
            .p(px(2.))
            .rounded(t.round(999.))
            .bg(t.hover);
        for (mode, text) in [
            (budget::Mode::Saver, "Ahorro"),
            (budget::Mode::Fast, "Rápido"),
        ] {
            choice = choice.child(
                segment(text, mode == current, t).on_click(move |_, _, cx| budget::set(mode, cx)),
            );
        }
        page(
            "Ramas y rendimiento",
            "Dónde viven tus hojas y cuánto gasta la app.",
            t,
        )
        .child(title("Ramas", t))
        .child(group(
            t,
            [row("Carpeta para ramas nuevas", folder, t).child(
                ui::button("pick-folder", "Elegir…", ui::Kind::Plain, true, t).on_click(
                    cx.listener(|view, _, _, cx| {
                        view.pick(cx, |view, path, cx| {
                            view.run(cx, move || {
                                storage::revise(&storage::data()?, FOLDER, |_| json!(path))?;
                                Ok(None)
                            })
                        })
                    }),
                ),
            )],
        ))
        .child(title("Rendimiento", t))
        .child(group(
            t,
            [row(
                "Rendimiento",
                "Ahorro gasta menos memoria; Rápido, más nitidez.",
                t,
            )
            .child(choice)],
        ))
        .child(title("Bloqueo", t))
        .child(group(t, self.lock_rows(cx)))
    }

    fn about(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let on = crate::update::auto(cx);
        page(
            "Actualizaciones y ayuda",
            "La versión que tienes y cómo repasar la app.",
            t,
        )
        .child(title("Versión", t))
        .child(group(
            t,
            [
                updates_row(cx),
                row(
                    "Buscar actualizaciones",
                    "Al abrir y cada tres horas. Solo pregunta a GitHub qué versión hay.",
                    t,
                )
                .child(
                    switch("auto-update", "Buscar actualizaciones", on, t)
                        .on_click(move |_, _, cx| crate::update::set_auto(!on, cx)),
                ),
            ],
        ))
        .child(title("Ayuda", t))
        .child(group(
            t,
            [
                row(
                    "Bienvenida",
                    "Vuelve a configurar la app paso a paso o mira lo nuevo.",
                    t,
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            ui::button("news", "Novedades", ui::Kind::Plain, true, t)
                                .on_click(|_, _, cx| crate::welcome::open(Welcome::latest(), cx)),
                        )
                        .child(
                            ui::button("setup", "Configurar", ui::Kind::Plain, true, t)
                                .on_click(|_, _, cx| crate::welcome::open(Welcome::Setup, cx)),
                        ),
                ),
                row(
                    "Manual de usuario",
                    "Cómo se usa cada parte de Drasil, por capítulos.",
                    t,
                )
                .child(
                    ui::button("manual", "Abrir el manual", ui::Kind::Plain, true, t)
                        .on_click(|_, _, cx| crate::manual::open(cx)),
                ),
                row(
                    "Registro de errores",
                    "Si Drasil se cierra solo, aquí queda qué falló. No sale de tu equipo.",
                    t,
                )
                .child(
                    ui::button("crash-log", "Mostrar archivo", ui::Kind::Plain, true, t).on_click(
                        cx.listener(|view, _, _, cx| {
                            view.run(cx, || {
                                let log = crate::crash::path()?;
                                if !log.exists() {
                                    return Ok(Some("No hay ningún error guardado.".into()));
                                }
                                crate::storage::reveal_note(&log).map(|()| None)
                            })
                        }),
                    ),
                ),
            ],
        ))
    }

    fn ai(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let on = self.access.enabled;
        let page = page(
            "Inteligencia artificial",
            "Un asistente como Claude puede crear y rellenar hojas en las ramas que elijas. \
             Lo que lea llega a su proveedor.",
            t,
        )
        .child(group(
            t,
            [row(
                "Permitir que una IA se conecte",
                "Apágalo y se corta al momento.",
                t,
            )
            .child(
                switch("enabled", "Permitir que una IA se conecte", on, t).on_click(cx.listener(
                    move |view, _, _, cx| view.permit(cx, move |access| access.enabled = !on),
                )),
            )],
        ));
        if !on {
            return page;
        }
        let connect = group(
            t,
            [
                row("Claude Code", "Lo conecta para todos tus proyectos.", t).child(
                    ui::button("connect", "Conectar", ui::Kind::Primary, !self.busy, t).on_click(
                        cx.listener(|view, _, _, cx| view.run(cx, || connect().map(Some))),
                    ),
                ),
                row(
                    "Claude Desktop y otros",
                    "Copia el texto que va en su archivo de configuración.",
                    t,
                )
                .child(
                    ui::button("copy", "Copiar", ui::Kind::Plain, true, t).on_click(cx.listener(
                        |view, _, _, cx| {
                            view.notice = Some(match snippet() {
                                Ok(text) => {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                                    (true, "Configuración copiada.".into())
                                }
                                Err(e) => (false, e.to_string()),
                            });
                            cx.notify();
                        },
                    )),
                ),
            ],
        );
        let vaults = self.vaults.iter().enumerate().map(|(i, path)| {
            let level = self.access.level(path);
            let detail = if self.access.memory.as_ref() == Some(path) {
                format!("Memoria de la IA · {}", ui::short_path(path))
            } else {
                ui::short_path(path)
            };
            let mut choice = div()
                .id(("level", i))
                .flex()
                .flex_none()
                .gap(px(2.))
                .p(px(2.))
                .rounded(t.round(8.))
                .bg(t.hover);
            for (option, text) in [
                (Level::None, "Nada"),
                (Level::Read, "Leer"),
                (Level::Write, "Escribir"),
            ] {
                let path = path.clone();
                choice = choice.child(segment(text, option == level, t).on_click(cx.listener(
                    move |view, _, _, cx| {
                        let path = path.clone();
                        view.permit(cx, move |access| access.set(&path, option));
                    },
                )));
            }
            row(label(path), detail, t).child(choice)
        });
        let home = self.access.home.clone();
        let delete = self.access.delete;
        let mut create = row(
            "Puede crear ramas",
            match &home {
                Some(path) => format!("Dentro de {}", ui::short_path(path)),
                None => "Elige la carpeta donde podrá crearlas.".into(),
            },
            t,
        );
        if home.is_some() {
            create = create.child(
                ui::button("no-home", "Quitar", ui::Kind::Plain, true, t).on_click(
                    cx.listener(|view, _, _, cx| view.permit(cx, |access| access.home = None)),
                ),
            );
        }
        let create = create.child(
            ui::button("home", "Elegir…", ui::Kind::Plain, true, t).on_click(cx.listener(
                |view, _, _, cx| {
                    view.pick(cx, |view, path, cx| {
                        view.permit(cx, move |access| access.home = Some(path))
                    })
                },
            )),
        );
        let delete = row(
            "Puede borrar hojas",
            "Siempre van a la papelera, y se recuperan desde Historial.",
            t,
        )
        .child(
            switch("delete", "Puede borrar hojas", delete, t).on_click(cx.listener(
                move |view, _, _, cx| view.permit(cx, move |access| access.delete = !delete),
            )),
        );
        let ready = home.is_some() && !self.busy;
        let memory = match self.access.memory.as_ref().filter(|path| path.is_dir()) {
            Some(path) => row(
                "Rama de memoria",
                format!("{}. La IA la consulta al empezar.", label(path)),
                t,
            ),
            None => row(
                "Rama de memoria",
                match &home {
                    None => "Antes elige dónde puede crear ramas.".into(),
                    Some(home) if self.found_memory => format!(
                        "Ya tienes una carpeta «{MEMORY}» en {}: se adopta y se pone al día, \
                         sin perder nada.",
                        ui::short_path(home)
                    ),
                    Some(_) => "Lo que la IA debe recordar entre conversaciones.".into(),
                },
                t,
            )
            .child(
                ui::button(
                    "memory",
                    if self.found_memory {
                        "Adoptar"
                    } else {
                        "Crear"
                    },
                    ui::Kind::Plain,
                    ready,
                    t,
                )
                .when(ready, |d| {
                    d.on_click(cx.listener(|view, _, _, cx| {
                        view.run(cx, || {
                            let made = access::create(&storage::data()?, MEMORY, true, true)?;
                            Ok(Some(made.message()))
                        })
                    }))
                }),
            ),
        };
        let mut permissions = vec![create, delete, memory];
        if self
            .access
            .memory
            .as_ref()
            .is_some_and(|path| path.is_dir())
        {
            let on = self.access.sessions;
            permissions.push(
                row(
                    "Resumen de cada sesión",
                    "Al terminar, Claude Code guarda en la memoria qué se pidió, qué cambió y cómo \
                     acabó; al empezar, lee las últimas sesiones del proyecto.",
                    t,
                )
                .child(
                    switch("sessions", "Resumen de cada sesión", on, t).on_click(cx.listener(
                        move |view, _, _, cx| view.run(cx, move || remember_sessions(!on)),
                    )),
                ),
            );
        }
        page.child(title("Conectar", t))
            .child(connect)
            .child(title("Acceso a cada rama", t))
            .child(if self.vaults.is_empty() {
                div()
                    .text_color(t.muted)
                    .child("Todavía no hay ramas registradas.")
            } else {
                group(t, vaults)
            })
            .child(title("Permisos", t))
            .child(group(t, permissions))
    }

    /// Cuánto se guardan las copias de las notas.
    fn copies(&self, cx: &Context<Self>) -> Div {
        use crate::snapshots::{self, Limits};
        let t = theme::of(cx);
        let now = self.limits.unwrap_or(Limits { days: 30, mb: 100 });
        let choices = |options: &[(&'static str, Limits)]| {
            let mut choice = div()
                .flex()
                .flex_wrap()
                .gap(px(2.))
                .p(px(2.))
                .rounded(t.round(999.))
                .bg(t.hover);
            for &(text, limits) in options {
                choice = choice.child(segment(text, limits == now, t).on_click(cx.listener(
                    move |view, _, _, cx| {
                        view.run(cx, move || {
                            snapshots::set_limits(&storage::data()?, limits)?;
                            Ok(None)
                        })
                    },
                )));
            }
            choice
        };
        let days = |days| Limits { days, ..now };
        let mb = |mb| Limits { mb, ..now };
        group(
            t,
            [
                row(
                    "Guardar copias",
                    "Cómo estaba cada hoja antes de editarla, como mucho una cada cinco minutos. \
                     Se ven en la paleta, en «Historial de la hoja».",
                    t,
                )
                .child(choices(&[
                    ("No", days(0)),
                    ("7 días", days(7)),
                    ("30 días", days(30)),
                    ("90 días", days(90)),
                ])),
                row(
                    "Espacio para las copias",
                    "Al llenarse, se quitan las más antiguas. Viven en la carpeta de datos, sin \
                     cifrar.",
                    t,
                )
                .child(choices(&[
                    ("50 MB", mb(50)),
                    ("100 MB", mb(100)),
                    ("500 MB", mb(500)),
                ])),
            ],
        )
    }

    fn history(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let page = page(
            "Historial",
            "Las copias de tus hojas y lo que hizo la IA en los últimos 90 días. Revertir \
             conserva lo que se escribió después.",
            t,
        )
        .child(title("Copias de las hojas", t))
        .child(self.copies(cx))
        .child(title("Cambios de la IA", t));
        if self.changes.is_empty() {
            return page.child(
                div()
                    .py(px(30.))
                    .text_color(t.muted)
                    .child("Aún no ha cambiado nada."),
            );
        }
        let rows = self.changes.iter().enumerate().map(|(i, change)| {
            let detail = format!(
                "{} · {} · {}",
                label(&change.vault),
                change.who,
                ago(change.when)
            );
            let row = row(about(change), detail, t);
            if change.undone {
                return row.child(div().flex_none().text_color(t.muted).child("Revertido"));
            }
            if !change.action.reversible() {
                return row;
            }
            let id = change.id.clone();
            row.child(div().id(("change", i)).flex_none().child(
                ui::button("undo", "Revertir", ui::Kind::Plain, !self.busy, t).on_click(
                    cx.listener(move |view, _, _, cx| {
                        let id = id.clone();
                        view.run(cx, move || {
                            history::undo(&storage::data()?, &id, crate::trash::discard).map(Some)
                        })
                    }),
                ),
            ))
        });
        page.child(group(t, rows))
    }
}

/// Cabecera de página: título grande y una línea que dice para qué sirve.
fn page(name: &'static str, lead: &'static str, t: &Theme) -> Div {
    div().flex().flex_col().gap(px(12.)).child(
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .pb(px(4.))
            .child(ui::heading(name).text_size(px(24.)).line_height(px(30.)))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .text_color(t.muted)
                    .child(lead),
            ),
    )
}

/// Título de un grupo de ajustes dentro de una página.
fn title(text: &'static str, t: &Theme) -> Div {
    div()
        .mt(px(10.))
        .text_size(px(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.faint)
        .child(text.to_uppercase())
}

/// Elegir entre la vista simple y la avanzada, con un dibujo de cada una.
pub(crate) fn layout_choice(cx: &App) -> Div {
    let t = theme::of(cx);
    let advanced = theme::advanced(cx);
    let card = |id: &'static str, name: &'static str, about: &'static str, columns: &[f32], on| {
        let mut sketch = div()
            .flex()
            .gap(px(3.))
            .h(px(46.))
            .p(px(4.))
            .rounded(t.round(6.))
            .bg(t.hover);
        for (i, width) in columns.iter().enumerate() {
            let column = div()
                .h_full()
                .rounded(t.round(3.))
                .bg(if i + 1 == columns.len() {
                    t.canvas
                } else {
                    t.active
                });
            sketch = sketch.child(if *width == 0. {
                column.flex_1()
            } else {
                column.w(px(*width))
            });
        }
        div()
            .id(id)
            .role(Role::RadioButton)
            .aria_label(name)
            .aria_selected(on)
            .w(px(150.))
            .p(px(if on { 7. } else { 8. }))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(t.round(10.))
            .border_1()
            .when(on, |d| d.border_2())
            .border_color(if on { t.accent } else { t.line_strong })
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .child(sketch)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
            .child(
                div()
                    .text_xs()
                    .text_color(t.muted)
                    .line_height(px(16.))
                    .child(about),
            )
    };
    div()
        .flex()
        .gap(px(8.))
        .child(
            card(
                "layout-simple",
                "Vista simple",
                "El árbol de la rama y la hoja.",
                &[34., 0.],
                !advanced,
            )
            .on_click(|_, _, cx| theme::set_advanced(false, cx)),
        )
        .child(
            card(
                "layout-advanced",
                "Vista avanzada",
                "Todas las ramas y una lista de hojas.",
                &[24., 34., 0.],
                advanced,
            )
            .on_click(|_, _, cx| theme::set_advanced(true, cx)),
        )
}

pub(crate) fn group(t: &Theme, rows: impl IntoIterator<Item = Div>) -> Div {
    let rows = rows
        .into_iter()
        .enumerate()
        .map(|(i, row)| row.when(i > 0, |d| d.border_t_1().border_color(t.line)));
    div()
        .flex()
        .flex_col()
        .rounded(t.round(18.))
        .border_1()
        .border_color(t.line)
        .bg(t.hover.opacity(0.5))
        .px(px(16.))
        .children(rows)
}

/// Estado de las actualizaciones y lo que se puede hacer con él.
pub(crate) fn updates_row(cx: &App) -> Div {
    use crate::update::{self, State};
    let t = theme::of(cx);
    let state = update::state(cx);
    let current = crate::features::VERSION;
    let detail: SharedString = match &state {
        State::Idle => format!("Tienes la {current}.").into(),
        State::Checking => "Buscando…".into(),
        State::UpToDate => format!("Tienes la última, la {current}.").into(),
        State::Available(release) => format!(
            "Hay una nueva, la {}. Tienes la {current}.",
            release.version
        )
        .into(),
        State::Installing(version) => {
            format!("Bajando la {version}. La app se cerrará para instalarla.").into()
        }
        State::Failed(error) => error.clone().into(),
    };
    let actions = div().flex().gap(px(8.));
    let actions = match state {
        State::Available(_) => actions
            .child(
                ui::button("update-notes", "Ver cambios", ui::Kind::Plain, true, t)
                    .on_click(|_, _, cx| update::open_page(cx)),
            )
            .child(
                ui::button("update-install", "Instalar", ui::Kind::Primary, true, t)
                    .on_click(|_, _, cx| update::install(cx)),
            ),
        State::Checking | State::Installing(_) => actions.child(ui::button(
            "update-wait",
            "Espera…",
            ui::Kind::Plain,
            false,
            t,
        )),
        _ => actions.child(
            ui::button("update-check", "Buscar", ui::Kind::Plain, true, t)
                .on_click(|_, _, cx| update::check(cx)),
        ),
    };
    row("Actualizaciones", detail, t).child(actions)
}

pub(crate) fn row(
    name: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    t: &Theme,
) -> Div {
    // Si el panel es estrecho, el control baja bajo el texto en vez de salirse.
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .min_h(px(56.))
        .py(px(9.))
        .child(
            div()
                .flex_1()
                .min_w(px(160.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().truncate().child(name.into()))
                .child(
                    div()
                        .text_size(px(12.5))
                        .line_height(px(17.))
                        .text_color(t.muted)
                        .child(detail.into()),
                ),
        )
}

pub(crate) fn switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    t: &Theme,
) -> Stateful<Div> {
    let ring = t.text;
    div()
        .id(id)
        .role(Role::Switch)
        .aria_label(label)
        .aria_selected(on)
        .flex_none()
        .w(px(40.))
        .h(px(24.))
        .p(px(2.))
        .flex()
        .when(on, |d| d.justify_end())
        .rounded(t.round(999.))
        .border_1()
        .border_color(transparent_black())
        .bg(if on { t.accent } else { t.line_strong })
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |s| s.border_color(ring))
        .child(div().size(px(18.)).rounded(t.round(999.)).bg(white()))
}

pub(crate) fn segment(text: &'static str, on: bool, t: &Theme) -> Stateful<Div> {
    let ring = t.text;
    div()
        .id(text)
        .role(Role::Button)
        .aria_label(text)
        .aria_selected(on)
        .h(px(28.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(t.round(999.))
        .border_1()
        .border_color(transparent_black())
        .text_size(px(12.5))
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |s| s.border_color(ring))
        .map(|d| {
            if on {
                d.bg(t.raised).text_color(t.text).shadow_sm()
            } else {
                d.text_color(t.muted)
            }
        })
        .child(text)
}

/// Un elemento de la barra lateral: píldora que se enciende con un fundido.
fn nav_item(
    id: &'static str,
    icon: &'static str,
    name: &'static str,
    on: bool,
    compact: bool,
    t: &Theme,
) -> Stateful<Div> {
    let ink = if on { t.accent_text } else { t.text };
    let mut item = div()
        .id(id)
        .role(Role::Button)
        .aria_label(name)
        .aria_selected(on)
        .relative()
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(36.))
        .rounded(t.round(999.))
        .cursor_pointer()
        .tab_index(0)
        .text_color(ink)
        .when(on, |d| d.font_weight(FontWeight::MEDIUM))
        .child(motion::hover(t.hover, 18.))
        .child(motion::glow("selected", t.accent_soft, 18., on))
        .child(ui::icon(
            icon,
            17.,
            if on { t.accent_text } else { t.muted },
        ));
    if compact {
        item = item
            .w(px(40.))
            .justify_center()
            .tooltip(ui::hint(name, None));
    } else {
        item = item.px(px(12.)).child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(13.5))
                .child(name),
        );
    }
    item
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let view = window.viewport_size();
        let (width, height) = (
            ui::fit(f32::from(view.width), 880.),
            ui::fit(f32::from(view.height), 620.),
        );
        // En una ventana estrecha la barra lateral se queda en iconos.
        let compact = width < 700.;
        let mut nav = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(if compact { 8. } else { 12. }));
        let mut group_name = "";
        for (page, icon, name, group) in PAGES {
            if group != group_name {
                group_name = group;
                nav = nav.child(if compact {
                    div().mx(px(6.)).my(px(8.)).h(px(1.)).bg(t.line)
                } else {
                    div()
                        .px(px(12.))
                        .pt(px(14.))
                        .pb(px(4.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.faint)
                        .child(group.to_uppercase())
                });
            }
            nav = nav.child(
                nav_item(name, icon, name, page == self.page, compact, t).on_click(cx.listener(
                    move |view, _, window, cx| {
                        if view.page != page {
                            view.page = page;
                            view.notice = None;
                            view.recording = None;
                            view.reload(cx);
                            if page == Page::Plugins {
                                view.open_plugins(window, cx);
                            }
                            cx.notify();
                        }
                    },
                )),
            );
        }
        let content = match self.page {
            Page::Appearance => self.appearance(cx),
            Page::Writing => self.writing(cx),
            Page::Storage => self.storage(cx),
            Page::Ai => self.ai(cx),
            Page::History => self.history(cx),
            Page::Plugins => self.plugins_page(cx),
            Page::About => self.about(cx),
        };
        let page_key = self.page as usize;
        let side = div()
            .flex_none()
            .w(px(if compact { 56. } else { 232. }))
            .h_full()
            .flex()
            .flex_col()
            .bg(t.side)
            .border_r_1()
            .border_color(t.line)
            .child(
                div()
                    .flex_none()
                    .h(px(60.))
                    .flex()
                    .items_center()
                    .px(px(if compact { 16. } else { 24. }))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(compact, |d| d.child(ui::icon("settings", 18., t.muted)))
                            .when(!compact, |d| d.child("Configuración")),
                    ),
            )
            .child(nav);
        let main = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id(("page", page_key))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(if compact { 20. } else { 36. }))
                    .pt(px(26.))
                    .pb(px(32.))
                    .child(motion::enter(("page-in", page_key), div().child(content))),
            )
            .when_some(self.notice.clone(), |d, (good, text)| {
                d.child(
                    div()
                        .flex_none()
                        .px(px(32.))
                        .py(px(12.))
                        .border_t_1()
                        .border_color(t.line)
                        .child(if good {
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_size(px(13.))
                                .child(ui::icon("check", 16., t.accent_text))
                                .child(div().flex_1().min_w_0().child(text))
                        } else {
                            ui::problem(text, t)
                        }),
                )
            })
            .child(
                div().absolute().top(px(14.)).right(px(14.)).child(
                    ui::icon_button("settings-close", "close", "Cerrar", Some("Esc".into()), t)
                        .on_click(|_, _, cx| crate::overlay::close(cx)),
                ),
            );
        let focus = self.focus.clone();
        ui::float_card(t)
            .id("settings")
            .role(Role::Dialog)
            .aria_label("Configuración")
            .track_focus(&self.focus)
            .w(px(width))
            .h(px(height))
            .flex()
            .text_size(px(14.))
            .on_key_down(move |event, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => crate::overlay::close(cx),
                    "w" if event.keystroke.modifiers.secondary(cx) => crate::overlay::close(cx),
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev(cx)
                        } else {
                            window.focus_next(cx)
                        }
                        // Tabular más allá del último control vuelve al panel, no a la nota.
                        if !focus.contains_focused(window, cx) {
                            window.focus(&focus, cx);
                        }
                    }
                    _ => {}
                }
                cx.stop_propagation();
            })
            .child(side)
            .child(main)
    }
}

/// Un campo por ajuste del diario y las plantillas, que se guarda al escribir.
fn journal_fields(
    cx: &mut Context<Settings>,
) -> Vec<(&'static str, Entity<crate::input::TextInput>, Subscription)> {
    use crate::journal::{DAILY_FOLDER, DAILY_FORMAT, DAILY_TEMPLATE, Kit, UNIQUE_FOLDER};
    let kit = Kit::current();
    let defaults = Kit::default();
    [
        (DAILY_FOLDER, kit.daily_folder, defaults.daily_folder),
        (DAILY_FORMAT, kit.daily_format, defaults.daily_format),
        (DAILY_TEMPLATE, kit.daily_template, "Ninguna".into()),
        (UNIQUE_FOLDER, kit.unique_folder, "La raíz".into()),
    ]
    .into_iter()
    .map(|(key, value, hint)| {
        let field = cx.new(|cx| {
            let mut field = crate::input::with_name(cx, value);
            field.placeholder = hint.into();
            field.bare = true;
            field
        });
        let edits = cx.subscribe(&field, move |_, field, _: &crate::input::Edited, cx| {
            let value = field.read(cx).content.trim().to_owned();
            let saved =
                storage::data().and_then(|data| storage::revise(&data, key, |_| json!(value)));
            if let Err(error) = saved {
                eprintln!("No se pudo guardar el ajuste. {error}");
            }
        });
        (key, field, edits)
    })
    .collect()
}
