#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod access;
mod assets;
mod change_scope;
mod emoji;
mod history;
mod input;
mod mcp;
mod merge;
mod motion;
mod picker;
mod pictures;
mod scope;
mod settings;
mod theme;
mod ui;
use storage::{Scope, Vault};
use yggdrasil::storage;
mod vault_menu;
mod workspace;

use gpui::{App, prelude::*, *};
use std::path::PathBuf;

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
                None => Vault::new(storage::create(&parent, &name)?, scope),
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
                "Nueva bóveda",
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
                                "Una bóveda es una carpeta con tus notas en Markdown. \
                                 Crea una nueva o abre una carpeta que ya tengas.",
                            ),
                    )
                    .child(actions)
                    .children(self.vault_error.clone().map(|e| ui::problem(e, t)))
            });
        }
        let mut list = div().flex().flex_col().gap(px(2.)).mx(px(-12.));
        for (index, path) in self.vaults.iter().enumerate() {
            list = list.child(self.vault_row(index, path, cx));
        }
        panel
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(ui::heading("Bóvedas"))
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
            .child(ui::heading("Nueva bóveda"));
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
                            "Crear bóveda"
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
                .child("Yggdrasil")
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

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let frame = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.canvas)
            .text_color(t.text)
            .text_size(px(14.))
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
                                            .gap(px(12.))
                                            .mb(px(44.))
                                            .child(
                                                ui::icon("tree", 38., t.accent_text)
                                                    .with_animation(
                                                        "grow",
                                                        Animation::new(
                                                            std::time::Duration::from_millis(520),
                                                        )
                                                        .with_easing(motion::ease),
                                                        |icon, p| {
                                                            // Crece desde el suelo, como un árbol.
                                                            let side = 0.5 + 0.5 * p;
                                                            icon.with_transformation(
                                                                Transformation::scale(size(
                                                                    side, side,
                                                                ))
                                                                .with_translation(point(
                                                                    px(0.),
                                                                    px(19. * (1. - side)),
                                                                ))
                                                                .with_alpha(p),
                                                            )
                                                        },
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(27.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child("Yggdrasil"),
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
                    .child(ui::settings_button(t)),
            )
            .when_some(self.change.as_ref(), |frame, dialog| {
                frame.child(self.change_dialog(dialog, cx))
            })
            .when_some(self.rename.as_ref(), |frame, edit| {
                frame.child(self.rename_dialog(edit, cx))
            })
    }
}

fn home_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(760.), px(600.)), cx);

    WindowOptions {
        #[cfg(target_os = "linux")]
        window_decorations: Some(WindowDecorations::Client),
        titlebar: Some(ui::titlebar("Yggdrasil".into())),
        app_owns_titlebar_drag: cfg!(target_os = "macos"),
        window_min_size: Some(size(px(520.), px(440.))),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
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
) -> Entity<Home> {
    window
        .observe_window_appearance(|_, cx| theme::sync(cx))
        .detach();
    cx.new(|cx| {
        let mut home = Home {
            owner,
            ..Default::default()
        };
        home.load(cx);
        home
    })
}

fn main() {
    // Lo arranca un asistente de IA: habla por la entrada y la salida, sin ventana.
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        if let Err(error) = mcp::serve() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    yggdrasil::memory::start_local();
    gpui_platform::application()
        .with_assets(assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            theme::init(cx);
            motion::sync(cx);
            input::bind(cx);
            cx.on_action(quit);
            cx.on_action(|_: &settings::OpenSettings, cx| settings::open(cx));
            cx.bind_keys([
                KeyBinding::new(input::shortcut("secondary-q"), Quit, None),
                KeyBinding::new(input::shortcut("secondary-,"), settings::OpenSettings, None),
            ]);
            cx.set_menus([
                Menu::new("Yggdrasil").items([
                    MenuItem::action("Configuración…", settings::OpenSettings),
                    MenuItem::action("Salir de Yggdrasil", Quit),
                ]),
                Menu::new("Edición").items(input::menu()),
            ]);
            let opening = cx.open_window(home_options(cx), |window, cx| new_home(window, cx, None));
            cx.spawn(async move |cx| match opening.await {
                Ok(_) => (),
                Err(error) => {
                    eprintln!("Error al abrir Yggdrasil: {error:?}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}
