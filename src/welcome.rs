//! Bienvenida: la primera vez deja configurar la app paso a paso; después de actualizar
//! enseña lo nuevo y deja activarlo. Las funciones salen de `features::ALL`.
use crate::{
    access::Access,
    budget,
    features::{self, Control, Feature, Welcome as Kind},
    motion, settings, storage, theme, ui,
};
use gpui::{prelude::*, *};
use serde_json::json;

/// Preferencia con la última versión cuya bienvenida se vio.
const SEEN: &str = "seen_version";

pub struct Welcome {
    kind: Kind,
    steps: Vec<&'static Feature>,
    /// 0 es la portada; luego, una función por paso.
    at: usize,
    ai: bool,
    focus: FocusHandle,
}

/// Abre la bienvenida si hay algo que enseñar.
pub fn open_if_needed(cx: &mut App) {
    let installed = storage::data()
        .is_ok_and(|data| data.join("vaults.json").exists() || data.join("settings.json").exists());
    let seen = storage::setting(SEEN).and_then(|v| v.as_str().map(str::to_owned));
    if let Some(kind) = features::pending(installed, seen.as_deref()) {
        open(kind, cx);
    }
}

pub fn open(kind: Kind, cx: &mut App) {
    // Al abrirla ya cuenta como vista: cerrarla a medias no la vuelve a lanzar.
    storage::remember(cx, SEEN, json!(features::VERSION));
    crate::overlay::open(
        "welcome",
        move |_, cx| {
            let focus = cx.focus_handle();
            let view = cx.new(|_| {
                let mut view = Welcome {
                    kind: Kind::Setup,
                    steps: vec![],
                    at: 0,
                    ai: false,
                    focus: focus.clone(),
                };
                view.restart(kind);
                view
            });
            (view.into(), focus)
        },
        cx,
    );
}

impl Welcome {
    fn restart(&mut self, kind: Kind) {
        self.steps = kind.features();
        self.kind = kind;
        self.at = 0;
        self.ai = storage::data().is_ok_and(|data| Access::load(&data).enabled);
    }

    fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        if to > self.steps.len() {
            crate::overlay::close(cx);
            return;
        }
        self.at = to;
        cx.notify();
    }

    fn set_ai(&mut self, on: bool, cx: &mut Context<Self>) {
        self.ai = on;
        cx.notify();
        cx.background_executor()
            .spawn(async move {
                let result = storage::data().and_then(|d| Access::change(&d, |a| a.enabled = on));
                if let Err(error) = result {
                    eprintln!("No se pudo cambiar el permiso de la IA. {error}");
                }
            })
            .detach();
    }

    fn cover(&self, t: &theme::Theme) -> Div {
        let (title, text) = match &self.kind {
            Kind::Setup => (
                "Te damos la bienvenida a Yggdrasil".to_owned(),
                "Unos pasos para dejarla a tu gusto. Todo se puede cambiar después en \
                 Configuración."
                    .to_owned(),
            ),
            Kind::News { .. } => (
                format!("Novedades de la versión {}", features::VERSION),
                "Lo nuevo desde la última vez, con lo que se puede activar y cómo se usa."
                    .to_owned(),
            ),
        };
        let list = self.steps.iter().map(|f| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(ui::icon(f.icon, 16., t.muted))
                .child(f.title)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .text_size(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(div().text_color(t.muted).line_height(px(21.)).child(text))
            .child(
                div()
                    .mt(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .children(list),
            )
    }

    fn control(&self, feature: &Feature, cx: &mut Context<Self>) -> AnyElement {
        let t = theme::of(cx);
        let switch = |id, label, on: bool| settings::switch(id, label, on, t);
        match feature.control {
            Control::Theme => settings::group(
                t,
                [settings::row("Apariencia", "Se aplica al momento.", t)
                    .child(ui::theme_switch(cx))],
            )
            .into_any_element(),
            Control::Wide => {
                let on = theme::wide(cx);
                settings::group(
                    t,
                    [settings::row(
                        "Contenido a todo el ancho",
                        "Puedes cambiarlo cuando quieras.",
                        t,
                    )
                    .child(
                        switch("wide", "Contenido a todo el ancho", on)
                            .on_click(move |_, _, cx| theme::set_wide(!on, cx)),
                    )],
                )
                .into_any_element()
            }
            Control::Layout => settings::group(
                t,
                [
                    settings::row("Vista", "Puedes cambiarla cuando quieras.", t)
                        .child(settings::layout_choice(cx)),
                ],
            )
            .into_any_element(),
            Control::Preview => {
                let on = crate::input::preview_default();
                settings::group(
                    t,
                    [settings::row(
                        "Vista previa automática",
                        "Si no, se abre con el botón «Vista previa».",
                        t,
                    )
                    .child(
                        switch("preview", "Vista previa automática", on)
                            .on_click(move |_, _, cx| crate::input::set_preview_default(!on, cx)),
                    )],
                )
                .into_any_element()
            }
            Control::Glass => {
                let on = theme::glass(cx);
                settings::group(
                    t,
                    [
                        settings::row("Ventanas translúcidas", "Míralo en esta misma ventana.", t)
                            .child(
                                switch("glass", "Ventanas translúcidas", on)
                                    .on_click(move |_, _, cx| theme::set_glass(!on, cx)),
                            ),
                    ],
                )
                .into_any_element()
            }
            Control::Updates => {
                let on = crate::update::auto(cx);
                settings::group(
                    t,
                    [
                        settings::row(
                            "Buscar actualizaciones",
                            "Al abrir y cada tres horas, con un aviso al encontrarla.",
                            t,
                        )
                        .child(
                            switch("auto-update", "Buscar actualizaciones", on)
                                .on_click(move |_, _, cx| crate::update::set_auto(!on, cx)),
                        ),
                        settings::updates_row(cx),
                    ],
                )
                .into_any_element()
            }
            Control::Performance => {
                let current = budget::mode(cx);
                let mut choice = div()
                    .flex()
                    .flex_none()
                    .gap(px(2.))
                    .p(px(2.))
                    .rounded(t.round(8.))
                    .bg(t.hover);
                for (mode, text) in [
                    (budget::Mode::Saver, "Ahorro"),
                    (budget::Mode::Fast, "Rápido"),
                ] {
                    choice = choice.child(
                        settings::segment(text, mode == current, t)
                            .on_click(move |_, _, cx| budget::set(mode, cx)),
                    );
                }
                settings::group(
                    t,
                    [
                        settings::row("Rendimiento", "Con 8 GB o menos, mejor Ahorro.", t)
                            .child(choice),
                    ],
                )
                .into_any_element()
            }
            Control::Ai => {
                let on = self.ai;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(settings::group(
                        t,
                        [settings::row(
                            "Permitir que una IA se conecte",
                            "Apágalo y se corta al momento.",
                            t,
                        )
                        .child(
                            switch("ai", "Permitir que una IA se conecte", on)
                                .on_click(cx.listener(move |view, _, _, cx| view.set_ai(!on, cx))),
                        )],
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .text_size(px(12.5))
                            .text_color(t.muted)
                            .child(div().flex_1().min_w_0().child(
                                "Qué bóvedas puede leer o escribir y cómo conectar Claude se \
                                 elige en Configuración.",
                            ))
                            .child(
                                ui::button("ai-more", "Abrir", ui::Kind::Plain, true, t)
                                    .on_click(|_, _, cx| settings::open(cx)),
                            ),
                    )
                    .into_any_element()
            }
            Control::Tour(steps) => {
                let steps = steps.iter().enumerate().map(|(i, text)| {
                    let text = text.replace("{G}", &ui::keys("G"));
                    div()
                        .flex()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex_none()
                                .size(px(22.))
                                .rounded(t.round(999.))
                                .bg(t.hover)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(12.))
                                .text_color(t.muted)
                                .child(format!("{}", i + 1)),
                        )
                        .child(div().flex_1().min_w_0().line_height(px(21.)).child(text))
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .children(steps)
                    .into_any_element()
            }
        }
    }

    fn step(&self, feature: &'static Feature, cx: &mut Context<Self>) -> Div {
        let t = theme::of(cx);
        let fresh = feature.since == features::VERSION || matches!(&self.kind, Kind::News { .. });
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(ui::icon(feature.icon, 22., t.accent_text))
                    .child(
                        div()
                            .text_size(px(21.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(feature.title),
                    )
                    .when(fresh, |d| {
                        d.child(
                            div()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded(t.round(999.))
                                .bg(t.hover)
                                .text_size(px(11.5))
                                .text_color(t.accent_text)
                                .child(format!("Nuevo en {}", feature.since)),
                        )
                    }),
            )
            .child(
                div()
                    .text_color(t.muted)
                    .line_height(px(21.))
                    .child(feature.about),
            )
            .child(div().mt(px(6.)).child(self.control(feature, cx)))
    }
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let view = window.viewport_size();
        let (width, height) = (
            crate::ui::fit(f32::from(view.width), 640.),
            crate::ui::fit(f32::from(view.height), 580.),
        );
        let total = self.steps.len();
        let last = self.at == total;
        let at = self.at;
        let body = if at == 0 {
            self.cover(t)
        } else {
            self.step(self.steps[at - 1], cx)
        };
        // El punto del paso actual se alarga: se ve dónde vas sin contar. Con muchos pasos
        // los puntos no caben y sacarían los botones del panel: entonces, una barra.
        let progress = if total <= 10 {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .children((0..=total).map(|i| {
                    motion::enter(
                        ("dot", i),
                        div()
                            .h(px(6.))
                            .w(px(if i == at { 20. } else { 6. }))
                            .rounded(t.round(999.))
                            .bg(if i == at { t.accent } else { t.line_strong }),
                    )
                }))
        } else {
            let done = at as f32 / total as f32;
            // Mide lo mismo en todos los pasos: no depende de cuántos botones haya al lado.
            div()
                .flex_shrink(1.)
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .w(px(120.))
                        .flex_shrink(1.)
                        .min_w(px(24.))
                        .h(px(6.))
                        .rounded(t.round(999.))
                        .bg(t.line_strong)
                        .child(
                            div()
                                .h_full()
                                .rounded(t.round(999.))
                                .bg(t.accent)
                                .w(relative(done)),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .min_w(px(56.))
                        .text_size(px(12.))
                        .text_color(t.faint)
                        .child(format!("{at} de {total}")),
                )
        };
        let next = match (at, last) {
            (0, _) => "Empezar",
            (_, true) => "Listo",
            _ => "Siguiente",
        };
        let focus = self.focus.clone();
        ui::float_card(t)
            .id("welcome")
            .role(Role::Dialog)
            .aria_label("Bienvenida")
            .track_focus(&self.focus)
            .w(px(width))
            .h(px(height))
            .flex()
            .flex_col()
            .text_size(px(14.))
            .on_key_down(move |event, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => crate::overlay::close(cx),
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev(cx)
                        } else {
                            window.focus_next(cx)
                        }
                        if !focus.contains_focused(window, cx) {
                            window.focus(&focus, cx);
                        }
                    }
                    _ => {}
                }
                cx.stop_propagation();
            })
            .child(
                div()
                    .id("welcome-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(44.))
                    .pt(px(40.))
                    .child(motion::enter(("step", at), body)),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(24.))
                    .py(px(18.))
                    .border_t_1()
                    .border_color(t.line)
                    .child(progress)
                    .child(div().flex_1().min_w(px(0.)))
                    .when(!last, |d| {
                        d.child(
                            ui::button("skip", "Saltar", ui::Kind::Plain, true, t)
                                .on_click(|_, _, cx| crate::overlay::close(cx)),
                        )
                    })
                    .when(at > 0, |d| {
                        d.child(
                            ui::button("back", "Atrás", ui::Kind::Plain, true, t)
                                .on_click(cx.listener(move |view, _, _, cx| view.go(at - 1, cx))),
                        )
                    })
                    .child(
                        ui::button("next", next, ui::Kind::Primary, true, t)
                            .on_click(cx.listener(move |view, _, _, cx| view.go(at + 1, cx))),
                    ),
            )
    }
}
