#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod access;
mod agents;
mod ask;
mod assets;
mod bases;
mod blocks;
mod board;
mod bookmarks;
mod budget;
mod capture;
mod change_scope;
mod chart;
mod comments;
mod crash;
mod diagram;
mod drawing;
mod emoji;
mod export;
mod features;
mod folds;
mod footnotes;
mod formula;
mod highlights;
mod history;
mod import;
mod input;
mod journal;
mod links;
mod lock;
mod lockscreen;
mod manual;
mod map;
mod math;
mod mcp;
mod mentions;
mod merge;
mod motion;
mod native_focus;
mod overlay;
mod peek;
mod picker;
mod pictures;
mod player;
mod plugins;
mod properties;
mod raster;
mod recorder;
mod reshape;
mod scene;
mod scope;
mod scrollbar;
mod secret;
mod settings;
mod similar;
mod sketch;
mod slides;
mod snapshots;
mod spaces;
mod splash;
mod sql;
mod status;
mod tags;
mod theme;
mod themes;
mod trash;
mod trim;
mod types;
mod ui;
use storage::{Scope, Vault};
use yggdrasil::storage;
mod update;
mod vault_menu;
mod welcome;
mod workspace;
use yggdrasil::json_canvas;

use gpui::{App, prelude::*, *};
use std::path::PathBuf;

/// En Linux relaciona las ventanas con `yggdrasil.desktop`, de donde sale su icono.
pub const APP_ID: &str = "yggdrasil";

/// Lado del logo en la portada.
const LOGO: f32 = 72.;

#[derive(Default)]
struct Home {
    owner: Option<WindowHandle<workspace::Workspace>>,
    vaults: Vec<Vault>,
    scope: Scope,
    change: Option<change_scope::Dialog>,
    menu: Option<vault_menu::Menu>,
    rename: Option<vault_menu::Rename>,
    retry_open: Option<PathBuf>,
    vault_error: Option<String>,
    cleanup_pending: bool,
    cleaning: bool,
    load_error: Option<String>,
    name: Option<Entity<input::TextInput>>,
    parent: Option<PathBuf>,
    created: Option<Vault>,
    error: Option<String>,
    busy: bool,
    /// La pantalla de arranque, solo en la primera ventana de la sesión.
    splash: bool,
    /// Donde cae el foco al abrirse, para que las teclas funcionen sin pulsar antes.
    focus: Option<FocusHandle>,
    /// Se dibujó bloqueada: al desbloquear, el foco vuelve a la lista.
    gated: bool,
}

impl Home {
    fn cleanup(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = yggdrasil::memory::local() else {
            return;
        };
        self.cleaning = true;
        let job = engine.cleanup();
        let task = cx.background_executor().spawn(async move { job.wait() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |v, cx| {
                v.cleaning = false;
                v.cleanup_pending = result.is_err();
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.cleanup(cx);
        self.busy = true;
        self.load_error = None;
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async { storage::load(&storage::registry()?) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |home, cx| {
                home.busy = false;
                match result {
                    Ok(paths) => home.vaults = paths,
                    Err(e) => home.load_error = Some(format!("No se pudo cargar el listado. {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn start_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(input::new);
        window.focus(&input.read(cx).focus_handle(cx), cx);
        self.scope = Scope::Global;
        self.name = Some(input);
        self.menu = None;
        self.error = None;
        // Propone un sitio razonable: junto a la última bóveda o en Documentos.
        self.parent = settings::folder()
            .or_else(|| Some(self.vaults.last()?.path.parent()?.to_owned()))
            .filter(|path| path.is_dir())
            .or_else(dirs::document_dir)
            .or_else(dirs::home_dir);
    }

    /// Registra una carpeta que ya existe, sin tocar su contenido, y la abre.
    fn adopt(&mut self, initial: AnyWindowHandle, cx: &mut Context<Self>) {
        let dialog = picker::choose(cx);
        self.busy = true;
        self.vault_error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = match dialog.await {
                Ok(Some(path)) => cx
                    .background_executor()
                    .spawn(async move {
                        let path = path.canonicalize()?;
                        let paths = storage::register(
                            &storage::registry()?,
                            &Vault::pending_at(path.clone()),
                        )?;
                        Ok::<_, std::io::Error>(Some((path, paths)))
                    })
                    .await
                    .map_err(|e| e.to_string()),
                Ok(None) => Ok(None),
                Err(e) => Err(e),
            };
            this.update(cx, |home, cx| {
                home.busy = false;
                match result {
                    Ok(Some((path, paths))) => {
                        home.vaults = paths;
                        home.open_vault(path, initial, cx);
                    }
                    Ok(None) => {}
                    Err(e) => home.vault_error = Some(format!("No se pudo abrir la carpeta. {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let editing = self
            .rename
            .as_ref()
            .map(|edit| &edit.input)
            .or(self.name.as_ref())
            .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window));
        match event.keystroke.key.as_str() {
            "tab" if event.keystroke.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            "escape" if self.busy => return,
            "escape" if self.change.is_some() => self.change = None,
            "escape" if self.menu.is_some() => self.menu = None,
            "escape" if self.rename.as_ref().is_some_and(|r| !r.pending()) => self.rename = None,
            "escape" if self.name.is_some() && self.rename.is_none() => self.close_form(),
            "enter" if editing && self.rename.is_some() => self.confirm_rename(cx),
            "enter" if editing => self.submit(window.window_handle(), cx),
            key if key.len() == 1
                && key.as_bytes()[0].is_ascii_digit()
                && !editing
                && self.name.is_none()
                && self.rename.is_none()
                && self.change.is_none()
                && self.menu.is_none()
                && !self.busy =>
            {
                // 1 a 9 abren la bóveda de esa posición.
                let Some(index) = key.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) else {
                    return;
                };
                let Some(path) = self.vaults.get(index).map(|vault| vault.path.clone()) else {
                    return;
                };
                self.open_vault(path, window.window_handle(), cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        window.prevent_default();
        cx.notify();
    }

    fn choose(&mut self, cx: &mut Context<Self>) {
        let dialog = picker::choose(cx);
        self.busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = dialog.await;
            this.update(cx, |home, cx| {
                home.busy = false;
                match result {
                    Ok(Some(path)) => {
                        home.parent = Some(path);
                        home.error = None;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        home.error = Some(format!("No se pudo abrir el selector de carpetas. {e}"))
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn close_form(&mut self) {
        self.name = None;
        self.parent = None;
        self.created = None;
        self.error = None;
    }

    fn submit(&mut self, initial: AnyWindowHandle, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let (Some(parent), Some(input)) = (self.parent.clone(), self.name.as_ref()) else {
            return;
        };
        let name = input.read(cx).content.to_string();
        if self.created.is_none() && !storage::valid(&name) {
            self.error = Some("Escribe un nombre de carpeta válido, sin incluir una ruta.".into());
            cx.notify();
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let created = self.created.clone();
        let scope = self.scope;
        let task = cx.background_executor().spawn(async move {
            let vault = match created {
                Some(vault) => vault,
                None => {
                    let root = storage::create(&parent, &name)?;
                    // La carpeta de sistema de las plantillas nace con la bóveda.
                    journal::ensure_template_dir(&root)?;
                    Vault::new(root, scope)
                }
            };
            let result = storage::registry().and_then(|file| storage::register(&file, &vault));
            Ok::<_, std::io::Error>((vault, result))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |home, cx| {
                home.busy = false;
                match result {
                    Ok((vault, Ok(paths))) => {
                        home.vaults = paths;
                        home.load_error = None;
                        home.close_form();
                        home.open_vault(vault.path, initial, cx);
                    }
                    Ok((vault, Err(e))) => {
                        home.error = Some(format!(
                            "Se creó {}, pero falló el registro. {e}",
                            vault.path.display()
                        ));
                        home.created = Some(vault);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        home.error =
                            Some("El destino ya existe. Cambia el nombre o la ubicación.".into())
                    }
                    Err(e) => home.error = Some(format!("No se pudo crear la carpeta. {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn action(
        &self,
        label: &'static str,
        kind: ui::Kind,
        enabled: bool,
        cx: &Context<Self>,
        run: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) -> Stateful<Div> {
        let enabled = enabled && !self.busy;
        ui::button(label, label, kind, enabled, theme::of(cx)).when(enabled, |d| {
            d.on_click(cx.listener(move |home, _, window, cx| {
                if !home.busy {
                    run(home, window, cx);
                    cx.notify();
                }
            }))
        })
    }

    fn vaults(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let free = self.rename.is_none();
        let panel =
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .w_full()
                .when(self.cleanup_pending, |panel| {
                    panel
                        .child(ui::problem(
                            "Limpieza de memoria pendiente. Las restricciones siguen vigentes.",
                            t,
                        ))
                        .child(self.action(
                            "Reintentar limpieza",
                            ui::Kind::Plain,
                            !self.cleaning,
                            cx,
                            |v, _, cx| v.cleanup(cx),
                        ))
                });
        if let Some(error) = &self.load_error {
            return panel
                .items_start()
                .child(ui::problem(error.clone(), t))
                .child(
                    self.action("Reintentar", ui::Kind::Plain, free, cx, |home, _, cx| {
                        home.load(cx)
                    }),
                );
        }
        let actions = div()
            .flex()
            .gap_2()
            .child(self.action(
                "Abrir carpeta…",
                ui::Kind::Plain,
                free,
                cx,
                |home, window, cx| home.adopt(window.window_handle(), cx),
            ))
            .child(self.action(
                "Nueva rama",
                ui::Kind::Primary,
                free,
                cx,
                |home, window, cx| home.start_form(window, cx),
            ));
        if self.vaults.is_empty() {
            return panel.when(!self.busy, |d| {
                d.gap(px(22.))
                    .child(
                        div()
                            .text_color(t.muted)
                            .text_size(px(15.))
                            .line_height(px(23.))
                            .child(
                                "Una rama es una carpeta con tus hojas en Markdown. \
                                 Crea una nueva o abre una carpeta que ya tengas.",
                            ),
                    )
                    .child(actions)
                    .children(self.vault_error.clone().map(|e| ui::problem(e, t)))
            });
        }
        let mut list = div().flex().flex_col().gap(px(10.));
        for (index, path) in self.vaults.iter().enumerate() {
            list = list.child(self.vault_row(index, path, cx));
        }
        panel
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(ui::heading(format!("Tus ramas · {}", self.vaults.len())))
                    .child(actions),
            )
            .children(self.vault_error.clone().map(|e| ui::problem(e, t)))
            .when(self.retry_open.is_some(), |d| {
                d.child(div().flex().child(self.action(
                    "Reintentar apertura",
                    ui::Kind::Plain,
                    free,
                    cx,
                    |home, window, cx| {
                        if let Some(path) = home.retry_open.take() {
                            home.open_vault(path, window.window_handle(), cx);
                        }
                    },
                )))
            })
            .child(list)
    }

    fn form(&self, input: &Entity<input::TextInput>, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let free = self.rename.is_none();
        let label = |text: &'static str| {
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .child(text)
        };
        let mut form = div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .w_full()
            .child(ui::heading("Nueva rama"));
        if self.created.is_none() {
            let name = input.read(cx).content.trim().to_owned();
            form = form
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(7.))
                        .child(label("Nombre"))
                        .child(input.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(7.))
                        .child(label("Ubicación"))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(ui::icon("folder", 17., t.muted))
                                .child(
                                    div().flex_1().min_w_0().truncate().child(
                                        self.parent
                                            .as_deref()
                                            .map_or("Sin elegir".into(), ui::short_path),
                                    ),
                                )
                                .child(self.action(
                                    "Cambiar…",
                                    ui::Kind::Plain,
                                    free,
                                    cx,
                                    |home, _, cx| home.choose(cx),
                                )),
                        ),
                )
                .child(scope::options(
                    self.scope,
                    |home, value| home.scope = value,
                    cx,
                ))
                .when(!name.is_empty() && storage::valid(&name), |d| {
                    d.children(self.parent.as_ref().map(|parent| {
                        div()
                            .text_size(px(13.))
                            .text_color(t.muted)
                            .child(format!("Se creará {}", ui::short_path(&parent.join(&name))))
                    }))
                });
        }
        let retry = self.created.is_some();
        form.children(self.error.clone().map(|e| ui::problem(e, t)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        self.action("Cancelar", ui::Kind::Plain, free, cx, |home, _, _| {
                            home.close_form()
                        }),
                    )
                    .child(self.action(
                        if retry {
                            "Reintentar registro"
                        } else {
                            "Crear rama"
                        },
                        ui::Kind::Primary,
                        free && self.parent.is_some(),
                        cx,
                        |home, window, cx| home.submit(window.window_handle(), cx),
                    )),
            )
    }
}

#[cfg(target_os = "linux")]
fn titlebar(
    workspace: bool,
    window: &Window,
    close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    t: &theme::Theme,
) -> Div {
    let button = |id: &'static str, icon: &'static str, label: &'static str, hover: Hsla| {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .w(px(46.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(ui::icon(icon, 16., t.muted))
    };
    div()
        .flex()
        .flex_none()
        .h(px(36.))
        .bg(t.side)
        .child(
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .pl_4()
                .text_size(px(13.))
                .text_color(t.muted)
                .child("Drasil")
                .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move()),
        )
        .child(
            button("minimize", "minimize", "Minimizar", t.hover)
                .on_click(|_, window, _| window.minimize_window()),
        )
        .when(workspace, |bar| {
            bar.child(
                button(
                    "maximize",
                    if window.is_maximized() {
                        "restore"
                    } else {
                        "maximize"
                    },
                    "Maximizar",
                    t.hover,
                )
                .on_click(|_, window, _| window.zoom_window()),
            )
        })
        .child(button("close", "close", "Cerrar", t.danger_fill).on_click(close))
}

/// Crece desde el suelo, como un árbol.
fn logo() -> Div {
    let grow = Animation::new(std::time::Duration::from_millis(520)).with_easing(motion::ease);
    div()
        .flex()
        .flex_none()
        .items_end()
        .justify_center()
        .size(px(LOGO))
        .child(img("logo").with_animation("grow", grow, |logo, p| {
            logo.size(px(LOGO * (0.5 + 0.5 * p))).opacity(p)
        }))
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Bloqueada, tampoco se ven los nombres de las ramas ni se llega a Configuración.
        if lockscreen::is_locked(cx) {
            self.gated = true;
            return lockscreen::view(window, cx)
                .when(self.splash, |frame| {
                    frame.child(splash::view(cx, cx.reduce_motion()))
                })
                .into_any_element();
        }
        if std::mem::take(&mut self.gated)
            && let Some(focus) = &self.focus
        {
            window.focus(focus, cx);
        }
        let t = theme::of(cx);
        let frame = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(t.canvas)
            .when_some(t.font.clone(), |d, font| d.font_family(font))
            .text_color(t.text)
            .text_size(px(14.))
            .child(ui::sheen(t, 280.))
            .when_some(self.focus.clone(), |d, focus| d.track_focus(&focus))
            .on_key_down(cx.listener(Self::key));
        #[cfg(target_os = "linux")]
        let frame = frame.child(titlebar(
            false,
            window,
            |_, window, _| window.remove_window(),
            t,
        ));
        #[cfg(any(target_os = "macos", windows))]
        let frame = frame.child(ui::drag_region(div().flex_none().h(px(ui::BAR))));
        let frame = frame.when(cfg!(windows), |d| d.child(ui::window_controls(window, t)));
        let content = match &self.name {
            Some(input) => motion::enter("form", self.form(input, cx)),
            None => motion::enter("vaults", self.vaults(cx)),
        };
        frame
            .child(
                div()
                    .id("main")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .px(px(40.))
                            .pt(px(40.))
                            .pb(px(32.))
                            .child(
                                div()
                                    .w_full()
                                    .max_w(px(520.))
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(18.))
                                            .mb(px(36.))
                                            .child(logo())
                                            .child(
                                                div().flex().flex_col().gap(px(2.)).child(
                                                    div()
                                                        .text_size(px(32.))
                                                        .line_height(px(38.))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .child("Drasil"),
                                                ),
                                            ),
                                    )
                                    .child(content),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .p(px(12.))
                    .child(ui::theme_switch(cx))
                    .child(ui::settings_button(cx)),
            )
            .when_some(self.change.as_ref(), |frame, dialog| {
                frame.child(self.change_dialog(dialog, cx))
            })
            .when_some(self.rename.as_ref(), |frame, edit| {
                frame.child(self.rename_dialog(edit, cx))
            })
            .children(ui::update_notice(cx))
            .when(self.splash, |frame| {
                frame.child(splash::view(cx, cx.reduce_motion()))
            })
            .children(overlay::render(window, cx))
            .into_any_element()
    }
}

fn home_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(760.), px(600.)), cx);

    WindowOptions {
        #[cfg(target_os = "linux")]
        window_decorations: Some(WindowDecorations::Client),
        titlebar: Some(ui::titlebar("Drasil".into())),
        app_owns_titlebar_drag: cfg!(target_os = "macos"),
        app_id: Some(APP_ID.into()),
        window_min_size: Some(size(px(520.), px(440.))),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_background: theme::background(cx),
        ..Default::default()
    }
}

actions!(yggdrasil, [Quit]);

/// Cierra las ventanas por su vía normal: cada nota pendiente se guarda antes de salir.
fn quit(_: &Quit, cx: &mut App) {
    // La acción llega a mitad de una actualización de la ventana activa: hay que esperar
    // a que termine para poder cerrarla.
    cx.defer(|cx| {
        for handle in cx.windows() {
            if let Some(workspace) = handle.downcast::<workspace::Workspace>() {
                workspace
                    .update(cx, |view, window, cx| view.exit(window, cx))
                    .ok();
            } else {
                handle
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            }
        }
    });
}

fn new_home(
    window: &mut Window,
    cx: &mut App,
    owner: Option<WindowHandle<workspace::Workspace>>,
    splash: bool,
) -> Entity<Home> {
    window
        .observe_window_appearance(|_, cx| theme::sync(cx))
        .detach();
    let home = cx.new(|cx| {
        let mut home = Home {
            owner,
            splash,
            ..Default::default()
        };
        home.focus = Some(cx.focus_handle());
        home.load(cx);
        if splash {
            let time = if cx.reduce_motion() {
                splash::CALM
            } else {
                splash::TOTAL
            };
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(time).await;
                this.update(cx, |home, cx| {
                    home.splash = false;
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        home
    });
    let focus = home.read(cx).focus.clone();
    if let Some(focus) = focus {
        window.focus(&focus, cx);
    }
    home
}

fn main() {
    crash::install();
    // Lo arranca un asistente de IA: habla por la entrada y la salida, sin ventana.
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        if let Err(error) = mcp::serve() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    // Lo llama Claude Code al empezar y al terminar una sesión, para la memoria de sesiones.
    // Un fallo se cuenta, pero nunca detiene a Claude Code.
    if std::env::args().nth(1).as_deref() == Some("--hook") {
        let event = std::env::args().nth(2).unwrap_or_default();
        if let Err(error) = mcp::sessions::run(&event) {
            eprintln!("Drasil: {error}");
        }
        return;
    }
    // Solo la ventanita de la captura rápida, para un atajo del sistema (Linux).
    if std::env::args().nth(1).as_deref() == Some("--captura") {
        gpui_platform::application()
            .with_assets(assets::Assets)
            .with_quit_mode(QuitMode::LastWindowClosed)
            .run(|cx: &mut App| {
                theme::init(cx);
                input::bind(cx);
                capture::open(true, cx);
            });
        return;
    }
    // Antes de leer nada: los datos que seguían en AppData pasan a su carpeta de ahora.
    if let Err(e) = storage::move_old_data() {
        eprintln!("No se pudieron mover los datos de antes: {e}");
    }
    yggdrasil::memory::start_local();
    gpui_platform::application()
        .with_assets(assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            theme::init(cx);
            plugins::registry::Registry::load(cx);
            // El tema puede venir de un plugin, que hasta ahora no se conocía.
            theme::refresh_custom(cx).ok();
            cx.background_executor()
                .spawn(async {
                    if let Ok(data) = storage::data() {
                        snapshots::prune(&data);
                        // Los hooks de las sesiones apuntan a esta copia y traen los eventos
                        // de esta versión. Solo se escribe si algo cambió.
                        if access::Access::load(&data).sessions
                            && let (Ok(file), Ok(exe)) =
                                (mcp::sessions::claude_settings(), std::env::current_exe())
                            && let Some(exe) = exe.to_str()
                            && let Err(e) = mcp::sessions::configure(&file, Some(exe))
                        {
                            eprintln!("No se pudieron poner al día los hooks de Claude Code: {e}");
                        }
                        // Una memoria de una versión anterior se pone al día sin perder nada.
                        if let Some(memory) = access::Access::load(&data).memory
                            && memory.is_dir()
                            && let Err(e) = access::upgrade_memory(&memory)
                        {
                            eprintln!("No se pudo poner al día la memoria: {e}");
                        }
                    }
                })
                .detach();
            budget::init(cx);
            lockscreen::init(cx);
            motion::sync(cx);
            input::bind(cx);
            capture::init(cx);
            cx.on_action(quit);
            cx.on_action(|_: &settings::OpenSettings, cx| settings::open(cx));
            cx.on_action(|_: &manual::OpenManual, cx| manual::open(cx));
            cx.bind_keys([
                KeyBinding::new(input::shortcut("secondary-q"), Quit, None),
                KeyBinding::new(input::shortcut("secondary-,"), settings::OpenSettings, None),
            ]);
            cx.set_menus([
                Menu::new("Drasil").items([
                    MenuItem::action("Configuración…", settings::OpenSettings),
                    MenuItem::action("Manual de usuario", manual::OpenManual),
                    MenuItem::action("Salir de Drasil", Quit),
                ]),
                Menu::new("Edición").items(input::menu()),
            ]);
            let opening = cx.open_window(home_options(cx), |window, cx| {
                new_home(window, cx, None, true)
            });
            cx.spawn(async move |cx| match opening.await {
                Ok(_) => {
                    // La bienvenida espera a que la pantalla de arranque termine.
                    let time = if cx.update(|cx| cx.reduce_motion()) {
                        splash::CALM
                    } else {
                        splash::TOTAL
                    };
                    cx.background_executor().timer(time).await;
                    // Con contraseña, espera también a que se escriba.
                    while cx.update(|cx| lockscreen::is_locked(cx)) {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(500))
                            .await;
                    }
                    cx.update(welcome::open_if_needed);
                }
                Err(error) => {
                    eprintln!("Error al abrir Drasil: {error:?}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            update::startup(cx);
            cx.activate(true);
        });
}
