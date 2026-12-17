//! Ventana de configuración: apariencia, conexión con IA e historial de lo que hizo.
use crate::features::Welcome;
use crate::{
    access::{self, Access, Level},
    budget,
    history::{self, Change},
    picker, storage,
    theme::{self, Theme},
    ui,
};
use gpui::{prelude::*, *};
use serde_json::json;
use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_CHANGES: usize = 200;
/// Dónde se proponen las bóvedas nuevas.
pub const FOLDER: &str = "vaults_folder";

actions!(yggdrasil, [OpenSettings]);

#[derive(Clone, Copy, PartialEq)]
enum Page {
    General,
    Ai,
    History,
    Plugins,
}

const PAGES: [(Page, &str, &str); 4] = [
    (Page::General, "settings", "General"),
    (Page::Ai, "spark", "Inteligencia artificial"),
    (Page::History, "clock", "Historial"),
    (Page::Plugins, "spark", "Plugins"),
];

mod plugins;

pub struct Settings {
    page: Page,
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
    plugins: plugins::PluginsPage,
}

struct Loaded {
    access: Access,
    vaults: Vec<PathBuf>,
    changes: Vec<Change>,
    folder: Option<PathBuf>,
}

fn load() -> io::Result<Loaded> {
    let data = storage::data()?;
    Ok(Loaded {
        access: Access::load(&data),
        vaults: storage::registered_paths(&storage::registry_in(&data))?,
        changes: history::list(&data, MAX_CHANGES),
        folder: folder(),
    })
}

/// Carpeta elegida para las bóvedas nuevas, si sigue existiendo.
pub fn folder() -> Option<PathBuf> {
    storage::setting(FOLDER)
        .and_then(|value| value.as_str().map(PathBuf::from))
        .filter(|path| path.is_dir())
}

/// Abre la configuración, o trae al frente la que ya estaba abierta.
pub fn open(cx: &mut App) {
    // Puede llegar a mitad de una actualización de la ventana activa.
    cx.defer(|cx| {
        let opened = cx
            .windows()
            .iter()
            .find_map(|window| window.downcast::<Settings>());
        if let Some(handle) = opened {
            handle
                .update(cx, |_, window, _| window.activate_window())
                .ok();
            return;
        }
        let bounds = Bounds::centered(None, size(px(820.), px(620.)), cx);
        let options = WindowOptions {
            #[cfg(target_os = "linux")]
            window_decorations: Some(WindowDecorations::Client),
            titlebar: Some(ui::titlebar("Configuración · Yggdrasil".into())),
            app_owns_titlebar_drag: cfg!(target_os = "macos"),
            app_id: Some(crate::APP_ID.into()),
            window_min_size: Some(size(px(640.), px(440.))),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_background: theme::background(cx),
            ..Default::default()
        };
        let opening = cx.open_window(options, |window, cx| {
            window
                .observe_window_appearance(|_, cx| theme::sync(cx))
                .detach();
            cx.new(|cx| {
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
                let mut view = Settings {
                    author,
                    _author_edits: author_edits,
                    page: Page::General,
                    access: Access::default(),
                    vaults: vec![],
                    changes: vec![],
                    folder: None,
                    notice: None,
                    busy: false,
                    plugins: Default::default(),
                };
                view.reload(cx);
                view
            })
        });
        cx.spawn(async move |_| {
            if let Err(error) = opening.await {
                eprintln!("No se pudo abrir la configuración. {error}");
            }
        })
        .detach();
    });
}

/// Lo que otro programa necesita para arrancar el servidor.
fn launcher() -> io::Result<String> {
    let exe = std::env::current_exe()?;
    exe.to_str()
        .map(String::from)
        .ok_or_else(|| io::Error::other("La ruta de Yggdrasil no se puede escribir como texto."))
}

fn snippet() -> io::Result<String> {
    let config = json!({
        "mcpServers": { "yggdrasil": { "command": launcher()?, "args": ["--mcp"] } }
    });
    Ok(serde_json::to_string_pretty(&config)?)
}

fn claude(args: &[&str]) -> io::Result<std::process::Output> {
    let run = |name: &str| {
        let mut command = Command::new(name);
        command.args(args).stdin(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command.output()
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
    Ok("Claude Code ya está conectado. Abre una sesión nueva para usarlo.".into())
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
    fn reload(&mut self, cx: &mut Context<Self>) {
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
                    }
                    Err(e) => view.notice = Some((false, e.to_string())),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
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

    fn general(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let folder = match &self.folder {
            Some(path) => ui::short_path(path),
            None => "Junto a la última bóveda".into(),
        };
        page("General").child(group(
            t,
            [
                row("Tema", "Claro, oscuro o el del sistema.", t).child(ui::theme_switch(cx)),
                {
                    let on = theme::wide(cx);
                    row(
                        "Contenido a todo el ancho",
                        "La nota ocupa toda la ventana en vez de una columna de lectura.",
                        t,
                    )
                    .child(
                        switch("wide", "Contenido a todo el ancho", on, t)
                            .on_click(move |_, _, cx| theme::set_wide(!on, cx)),
                    )
                },
                {
                    let on = theme::glass(cx);
                    row(
                        "Ventanas translúcidas",
                        "Deja ver el escritorio, difuminado, detrás de las notas.",
                        t,
                    )
                    .child(
                        switch("glass", "Ventanas translúcidas", on, t)
                            .on_click(move |_, _, cx| theme::set_glass(!on, cx)),
                    )
                },
                {
                    let current = budget::mode(cx);
                    let mut choice = div()
                        .flex()
                        .flex_none()
                        .gap(px(2.))
                        .p(px(2.))
                        .rounded_lg()
                        .bg(t.hover);
                    for (mode, text) in [
                        (budget::Mode::Saver, "Ahorro"),
                        (budget::Mode::Fast, "Rápido"),
                    ] {
                        choice = choice.child(
                            segment(text, mode == current, t)
                                .on_click(move |_, _, cx| budget::set(mode, cx)),
                        );
                    }
                    row(
                        "Rendimiento",
                        "Ahorro gasta menos memoria; Rápido, más nitidez.",
                        t,
                    )
                    .child(choice)
                },
                {
                    let on = crate::input::raw_default();
                    row(
                        "Abrir las notas en Markdown puro",
                        "El archivo tal cual, con colores, en vez del editor por bloques.",
                        t,
                    )
                    .child(
                        switch("raw", "Abrir las notas en Markdown puro", on, t)
                            .on_click(move |_, _, cx| crate::input::set_raw_default(!on, cx)),
                    )
                },
                {
                    let on = crate::input::preview_default();
                    row(
                        "Vista previa automática",
                        "Al pasar a Markdown puro, la nota con formato aparece al lado. Si no, \
                         se abre con su botón.",
                        t,
                    )
                    .child(
                        switch("preview", "Vista previa automática", on, t)
                            .on_click(move |_, _, cx| crate::input::set_preview_default(!on, cx)),
                    )
                },
                row(
                    "Tu nombre",
                    "Firma los comentarios que haces. Vacío, usa el del sistema.",
                    t,
                )
                .child(
                    div()
                        .w(px(200.))
                        .px(px(10.))
                        .py(px(5.))
                        .rounded_md()
                        .border_1()
                        .border_color(t.line_strong)
                        .overflow_hidden()
                        .child(self.author.clone()),
                ),
                updates_row(cx),
                {
                    let on = crate::update::auto(cx);
                    row(
                        "Buscar actualizaciones",
                        "Al abrir y cada tres horas. Solo pregunta a GitHub qué versión hay.",
                        t,
                    )
                    .child(
                        switch("auto-update", "Buscar actualizaciones", on, t)
                            .on_click(move |_, _, cx| crate::update::set_auto(!on, cx)),
                    )
                },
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
                row("Carpeta para bóvedas nuevas", folder, t).child(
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
                ),
            ],
        ))
    }

    fn ai(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let on = self.access.enabled;
        let page = page("Inteligencia artificial")
            .child(div().text_color(t.muted).line_height(px(20.)).child(
                "Un asistente como Claude puede crear y rellenar notas en las bóvedas que \
                     elijas. Lo que lea llega a su proveedor.",
            ))
            .child(group(
                t,
                [row(
                    "Permitir que una IA se conecte",
                    "Apágalo y se corta al momento.",
                    t,
                )
                .child(
                    switch("enabled", "Permitir que una IA se conecte", on, t).on_click(
                        cx.listener(move |view, _, _, cx| {
                            view.permit(cx, move |access| access.enabled = !on)
                        }),
                    ),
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
                .rounded_lg()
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
            "Puede crear bóvedas",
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
            "Puede borrar notas",
            "Siempre van a la papelera, y se recuperan desde Historial.",
            t,
        )
        .child(
            switch("delete", "Puede borrar notas", delete, t).on_click(cx.listener(
                move |view, _, _, cx| view.permit(cx, move |access| access.delete = !delete),
            )),
        );
        let ready = home.is_some() && !self.busy;
        let memory = match self.access.memory.as_ref().filter(|path| path.is_dir()) {
            Some(path) => row(
                "Bóveda de memoria",
                format!("{}. La IA la consulta al empezar.", label(path)),
                t,
            ),
            None => row(
                "Bóveda de memoria",
                if home.is_some() {
                    "Lo que la IA debe recordar entre conversaciones."
                } else {
                    "Antes elige dónde puede crear bóvedas."
                },
                t,
            )
            .child(
                ui::button("memory", "Crear", ui::Kind::Plain, ready, t).when(ready, |d| {
                    d.on_click(cx.listener(|view, _, _, cx| {
                        view.run(cx, || {
                            access::create_vault(&storage::data()?, "Memoria", true)?;
                            Ok(Some(
                                "Bóveda «Memoria» creada, con permiso para la IA.".into(),
                            ))
                        })
                    }))
                }),
            ),
        };
        page.child(title("Conectar", t))
            .child(connect)
            .child(title("Acceso a cada bóveda", t))
            .child(if self.vaults.is_empty() {
                div()
                    .text_color(t.muted)
                    .child("Todavía no hay bóvedas registradas.")
            } else {
                group(t, vaults)
            })
            .child(title("Permisos", t))
            .child(group(t, [create, delete, memory]))
    }

    fn history(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let page = page("Historial").child(div().text_color(t.muted).line_height(px(20.)).child(
            "Lo que hizo la IA en los últimos 90 días. Revertir conserva lo que se escribió \
                 después.",
        ));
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
                            history::undo(&storage::data()?, &id, storage::recycle).map(Some)
                        })
                    }),
                ),
            ))
        });
        page.child(group(t, rows))
    }
}

fn page(name: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(ui::heading(name).text_size(px(21.)))
}

fn title(text: &'static str, t: &Theme) -> Div {
    div()
        .mt(px(10.))
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.muted)
        .child(text)
}

pub(crate) fn group(t: &Theme, rows: impl IntoIterator<Item = Div>) -> Div {
    let rows = rows
        .into_iter()
        .enumerate()
        .map(|(i, row)| row.when(i > 0, |d| d.border_t_1().border_color(t.line)));
    div()
        .flex()
        .flex_col()
        .rounded_xl()
        .border_1()
        .border_color(t.line)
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
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(60.))
        .py(px(10.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().truncate().child(name.into()))
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.5))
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
        .rounded_full()
        .border_1()
        .border_color(transparent_black())
        .bg(if on { t.accent } else { t.line_strong })
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |s| s.border_color(ring))
        .child(div().size(px(18.)).rounded_full().bg(white()))
}

pub(crate) fn segment(text: &'static str, on: bool, t: &Theme) -> Stateful<Div> {
    let ring = t.text;
    div()
        .id(text)
        .role(Role::Button)
        .aria_label(text)
        .aria_selected(on)
        .h(px(26.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded_md()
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

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let mut nav = div().flex().flex_col().gap(px(2.)).px(px(8.));
        for (page, icon, name) in PAGES {
            let on = page == self.page;
            nav = nav.child(
                ui::menu_item(name, icon, name, t)
                    .aria_selected(on)
                    .when(on, |d| d.bg(t.active))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.page = page;
                        view.notice = None;
                        view.reload(cx);
                        if page == Page::Plugins {
                            view.open_plugins(window, cx);
                        }
                        cx.notify();
                    })),
            );
        }
        let content = match self.page {
            Page::General => self.general(cx),
            Page::Ai => self.ai(cx),
            Page::History => self.history(cx),
            Page::Plugins => self.plugins_page(cx),
        };
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(
                div()
                    .flex_none()
                    .w(px(216.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .bg(t.side)
                    .border_r_1()
                    .border_color(t.line)
                    .child(ui::drag_region(div().flex_none().h(px(ui::BAR))))
                    .child(nav),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(ui::drag_region(div().flex_none().h(px(ui::BAR))))
                    .child(
                        div()
                            .id(("page", self.page as usize))
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(32.))
                            .pb(px(32.))
                            .child(div().max_w(px(620.)).child(content)),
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
                    }),
            );
        let frame = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.canvas)
            .text_color(t.text)
            .text_size(px(14.))
            .on_key_down(|event, window, cx| match event.keystroke.key.as_str() {
                "tab" if event.keystroke.modifiers.shift => window.focus_prev(cx),
                "tab" => window.focus_next(cx),
                "escape" => window.remove_window(),
                "w" if event.keystroke.modifiers.secondary(cx) => window.remove_window(),
                _ => {}
            });
        #[cfg(target_os = "linux")]
        let frame = frame.child(crate::titlebar(
            false,
            window,
            |_, window, _| window.remove_window(),
            t,
        ));
        frame
            .child(body)
            .when(cfg!(windows), |d| d.child(ui::window_controls(window, t)))
    }
}
