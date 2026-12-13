#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod input;
mod picker;
mod storage;
mod vault_menu;
mod workspace;

use gpui::{App, prelude::*, *};
use std::{path::PathBuf, time::Instant};

#[derive(Default)]
struct Home {
    owner: Option<WindowHandle<workspace::Workspace>>,
    paths: Vec<PathBuf>,
    menu: Option<vault_menu::Menu>,
    rename: Option<vault_menu::Rename>,
    retry_open: Option<PathBuf>,
    vault_error: Option<String>,
    load_error: Option<String>,
    name: Option<Entity<input::TextInput>>,
    parent: Option<PathBuf>,
    created: Option<PathBuf>,
    error: Option<String>,
    busy: bool,
    transition_start: Option<Instant>,
}

impl Home {
    fn load(&mut self, cx: &mut Context<Self>) {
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
                    Ok(paths) => home.paths = paths,
                    Err(e) => home.load_error = Some(format!("No se pudo cargar el listado. {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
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
        self.transition_start = Some(Instant::now());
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
        let task = cx.background_executor().spawn(async move {
            let path = match created {
                Some(path) => path,
                None => storage::create(&parent, &name)?,
            };
            let result = storage::registry().and_then(|file| storage::register(&file, &path));
            Ok::<_, std::io::Error>((path, result))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |home, cx| {
                home.busy = false;
                match result {
                    Ok((path, Ok(paths))) => {
                        home.paths = paths;
                        home.load_error = None;
                        home.close_form();
                        home.open_vault(path, initial, cx);
                    }
                    Ok((path, Err(e))) => {
                        home.error = Some(format!(
                            "Se creó {}, pero falló el registro. {e}",
                            path.display()
                        ));
                        home.created = Some(path);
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
        primary: bool,
        enabled: bool,
        cx: &Context<Self>,
        run: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) -> Stateful<Div> {
        div()
            .id(label)
            .rounded_md()
            .px_4()
            .py_2()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .bg(rgb(if primary { 0x92e3ba } else { 0x344748 }))
            .text_color(rgb(if primary { 0x102a23 } else { 0xe4eeec }))
            .when(enabled && !self.busy, |d| {
                d.cursor_pointer()
                    .hover(|s| s.opacity(0.85))
                    .on_click(cx.listener(move |home, _, window, cx| {
                        if !home.busy {
                            run(home, window, cx);
                            cx.notify();
                        }
                    }))
            })
            .when(!enabled || self.busy, |d| d.opacity(0.45))
            .child(label)
    }

    fn sidebar(&self, cx: &Context<Self>) -> impl IntoElement {
        let mut list = div()
            .id("vaults")
            .flex()
            .flex_col()
            .gap_4()
            .overflow_y_scroll()
            .flex_1()
            .min_h_0();
        if let Some(error) = &self.load_error {
            list = list
                .child(div().text_color(rgb(0xffb9a9)).child(error.clone()))
                .child(self.action(
                    "Reintentar",
                    false,
                    self.name.is_none(),
                    cx,
                    |home, _, cx| home.load(cx),
                ));
        } else if self.paths.is_empty() {
            list = list.child(if self.busy && self.name.is_none() {
                "Cargando…"
            } else {
                "Aún no tienes bóvedas"
            });
        } else {
            for (index, path) in self.paths.iter().enumerate() {
                list = list.child(self.vault_row(index, path, cx));
            }
        }
        div()
            .flex()
            .flex_col()
            .w(relative(0.34))
            .h_full()
            .bg(rgb(0x1d292c))
            .p_6()
            .gap_6()
            .text_sm()
            .text_color(rgb(0xb4c7c6))
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0xf3f8f5))
                    .child("Bóvedas"),
            )
            .child(list)
            .when(self.retry_open.is_some(), |d| {
                d.child(self.action(
                    "Reintentar apertura",
                    false,
                    true,
                    cx,
                    |home, window, cx| {
                        if let Some(path) = home.retry_open.take() {
                            home.open_vault(path, window.window_handle(), cx);
                        }
                    },
                ))
            })
            .when_some(self.vault_error.clone(), |d, error| {
                d.child(div().text_color(rgb(0xffb9a9)).child(error))
            })
    }

    fn panel(&self, cx: &Context<Self>) -> Div {
        let panel = div()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .max_w(px(440.))
            .rounded_xl()
            .bg(rgb(0x233134))
            .p_6()
            .text_sm();
        let Some(input) = &self.name else {
            return panel
                .items_start()
                .child(div().text_lg().child("Nueva bóveda"))
                .child(
                    div()
                        .text_color(rgb(0xb4c7c6))
                        .child("Elige dónde guardar tu colección de notas."),
                )
                .child(
                    self.action("Crear bóveda", true, true, cx, |home, window, cx| {
                        let input = cx.new(input::new);
                        window.focus(&input.read(cx).focus_handle(cx), cx);
                        home.name = Some(input);
                        home.transition_start = Some(Instant::now());
                    }),
                );
        };
        let back = div()
            .id("back")
            .text_color(rgb(0xb4c7c6))
            .child("← Volver")
            .when(!self.busy, |button| {
                button
                    .cursor_pointer()
                    .hover(|style| style.text_color(rgb(0x92e3ba)))
                    .on_click(cx.listener(|home, _, _, cx| {
                        if !home.busy {
                            home.close_form();
                            cx.notify();
                        }
                    }))
            });
        let mut form = div()
            .w_full()
            .max_w(px(560.))
            .flex()
            .flex_col()
            .gap_4()
            .text_sm()
            .child(div().flex().child(back))
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Crear bóveda local"),
            );
        if self.busy {
            return form.child("Procesando…");
        }
        if self.created.is_none() {
            let row = |title: &'static str, hint: &'static str| {
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .items_center()
                    .justify_between()
                    .py_5()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(170.))
                            .child(div().text_base().child(title))
                            .child(div().mt_1().text_color(rgb(0xb4c7c6)).child(hint)),
                    )
            };
            let card =
                div()
                    .rounded_xl()
                    .bg(rgb(0x233134))
                    .px_6()
                    .child(
                        row("Nombre de la bóveda", "Elige un nombre para tu bóveda.")
                            .border_b_1()
                            .border_color(rgb(0x38494c))
                            .child(div().w(px(200.)).max_w_full().child(input.clone())),
                    )
                    .child(
                        row("Ubicación", "Elige dónde guardar tu nueva bóveda.").child(
                            self.action("Explorar", false, true, cx, |home, _, cx| home.choose(cx)),
                        ),
                    )
                    .when_some(self.parent.as_ref(), |card, path| {
                        card.child(
                            div()
                                .pb_4()
                                .text_color(rgb(0x92e3ba))
                                .child(path.display().to_string()),
                        )
                    });
            form = form.child(card);
        }
        if let Some(error) = &self.error {
            form = form.child(div().text_color(rgb(0xffb9a9)).child(error.clone()));
        }
        let label = if self.created.is_some() {
            "Reintentar registro"
        } else {
            "Crear"
        };
        form.child(div().flex().justify_center().child(self.action(
            label,
            true,
            self.parent.is_some(),
            cx,
            |home, window, cx| home.submit(window.window_handle(), cx),
        )))
    }

    fn animated_panel(&mut self, window: &mut Window, cx: &Context<Self>) -> Div {
        let panel = self.panel(cx);
        let Some(start) = self.transition_start else {
            return panel;
        };
        let progress = start.elapsed().as_secs_f32() / 0.24;
        if progress >= 1.0 {
            self.transition_start = None;
            return panel;
        }
        window.request_animation_frame();
        let direction = if self.name.is_some() { -1.0 } else { 1.0 };
        let eased = ease_in_out(progress);
        panel
            .relative()
            .left(relative(direction * 0.35 * (1.0 - eased)))
            .opacity(eased)
    }
}

#[cfg(target_os = "linux")]
fn titlebar(
    workspace: bool,
    window: &Window,
    close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let button = |id: &'static str, icon: &'static str, hover_color| {
        div()
            .id(id)
            .w(px(48.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_lg()
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(hover_color)))
            .child(icon)
    };
    div()
        .flex()
        .flex_none()
        .h(px(36.))
        .bg(rgb(0x1d292c))
        .child(
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .pl_6()
                .text_sm()
                .text_color(rgb(0xb4c7c6))
                .child("Yggdrasil")
                .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move()),
        )
        .child(button("minimize", "−", 0x344748).on_click(|_, window, _| window.minimize_window()))
        .when(workspace, |bar| {
            bar.child(
                button(
                    "maximize",
                    if window.is_maximized() { "❐" } else { "□" },
                    0x344748,
                )
                .on_click(|_, window, _| window.zoom_window()),
            )
        })
        .child(button("close", "×", 0xb63642).on_click(close))
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x121c20))
            .text_color(rgb(0xeef6f2));
        #[cfg(target_os = "linux")]
        let frame = frame.child(titlebar(false, window, |_, window, _| {
            window.remove_window()
        }));
        let content = div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(self.sidebar(cx))
            .child(
                div()
                    .id("main")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .min_h_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_6()
                            .p_6()
                            .child(
                                div()
                                    .text_3xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(0x92e3ba))
                                    .child("Yggdrasil"),
                            )
                            .child(self.animated_panel(window, cx)),
                    ),
            );
        frame
            .child(content)
            .when_some(self.rename.as_ref(), |frame, edit| {
                frame.child(self.rename_dialog(edit, cx))
            })
    }
}

fn home_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(960.), px(680.)), cx);

    WindowOptions {
        #[cfg(target_os = "linux")]
        window_decorations: Some(WindowDecorations::Client),
        titlebar: Some(TitlebarOptions {
            title: Some("Yggdrasil".into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..Default::default()
    }
}
fn main() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            input::bind(cx);
            let opening = cx.open_window(home_options(cx), |_, cx| {
                cx.new(|cx| {
                    let mut home = Home::default();
                    home.load(cx);
                    home
                })
            });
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
