//! Historial de una nota: sus copias (`crate::snapshots`), qué cambió desde cada una y volver a
//! cualquiera. El panel lee una copia cada vez y lo suelta todo al cerrarse.
use super::*;
use crate::{
    merge::{Line, diff},
    overlay,
    snapshots::{self, Copy},
};

/// Líneas de la comparación que se enseñan: más no se leen de un vistazo.
const MOST: usize = 600;
/// Líneas iguales alrededor de cada cambio.
const AROUND: usize = 3;

struct Timeline {
    owner: WeakEntity<Workspace>,
    path: PathBuf,
    copies: Vec<Copy>,
    at: usize,
    /// La copia elegida: su texto y en qué se diferencia de la nota de ahora.
    shown: Option<Result<(String, Vec<Line>), String>>,
    focus: FocusHandle,
    _read: Option<Task<()>>,
}

impl Workspace {
    /// Abre el historial de la nota de la pestaña activa.
    pub(super) fn open_timeline(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.panes.current().path().map(Path::to_owned) else {
            return self.announce("Abre antes la nota cuyo historial quieres ver.", cx);
        };
        let owner = cx.weak_entity();
        overlay::open(
            "timeline",
            move |_, cx| {
                let focus = cx.focus_handle();
                let view = cx.new(|cx| {
                    let copies = storage::data()
                        .map(|data| snapshots::list(&data, &path))
                        .unwrap_or_default();
                    let mut view = Timeline {
                        owner,
                        path,
                        copies,
                        at: 0,
                        shown: None,
                        focus: focus.clone(),
                        _read: None,
                    };
                    view.show(0, cx);
                    view
                });
                (view.into(), focus)
            },
            cx,
        );
    }
}

impl Timeline {
    fn show(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(copy) = self.copies.get(at).copied() else {
            return;
        };
        self.at = at;
        self.shown = None;
        let path = self.path.clone();
        let now = self
            .owner
            .upgrade()
            .ok_or_else(|| io::Error::other("La bóveda se cerró."))
            .and_then(|owner| owner.read(cx).note_text(&path, cx));
        let job = cx.background_executor().spawn(async move {
            let then = snapshots::read(&storage::data()?, &path, copy.at)?;
            let lines = diff(&then, &now?, AROUND);
            io::Result::Ok((then, lines))
        });
        // Al elegir otra copia, la lectura anterior se abandona.
        self._read = Some(cx.spawn(async move |this, cx| {
            let result = job.await.map_err(|e| e.to_string());
            this.update(cx, |view, cx| {
                view.shown = Some(result);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Pone el texto de la copia en la nota. Se puede deshacer, y lo de ahora queda a su vez
    /// en una copia si la última tiene ya unos minutos.
    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok((text, _))) = &self.shown else {
            return;
        };
        let (text, path) = (text.clone(), self.path.clone());
        let when = self.copies[self.at].when("%d/%m/%Y a las %H:%M");
        let done = self.owner.update(cx, |view, cx| {
            let base = view.note_text(&path, cx)?;
            // Lo que se deja atrás no puede perderse aunque la última copia sea reciente.
            snapshots::keep_now(&storage::data()?, &path, &base)?;
            view.put_text(&path, &base, text, window, cx)?;
            view.announce(format!("La nota volvió a como estaba el {when}."), cx);
            io::Result::Ok(())
        });
        match done {
            Ok(Ok(())) => overlay::close(cx),
            Ok(Err(e)) => {
                self.shown = Some(Err(e.to_string()));
                cx.notify();
            }
            Err(_) => overlay::close(cx),
        }
    }

    fn lines(&self, lines: &[Line], t: &'static theme::Theme) -> Vec<Div> {
        let mut out: Vec<Div> = lines
            .iter()
            .take(MOST)
            .map(|line| {
                let (sign, text, ink, fill) = match line {
                    Line::Same(text) => (" ", text.clone(), t.muted, transparent_black()),
                    Line::Gone(text) => ("−", text.clone(), t.danger, t.danger.opacity(0.1)),
                    Line::New(text) => ("+", text.clone(), t.text, t.accent_soft),
                    Line::Skip(1) => ("", "1 línea igual".into(), t.faint, t.hover),
                    Line::Skip(n) => ("", format!("{n} líneas iguales"), t.faint, t.hover),
                };
                div()
                    .flex()
                    .px(px(10.))
                    .min_h(px(19.))
                    .bg(fill)
                    .text_color(ink)
                    .child(div().flex_none().w(px(16.)).child(sign))
                    .child(div().flex_1().min_w_0().child(text))
            })
            .collect();
        if lines.len() > MOST {
            out.push(
                div()
                    .px(px(10.))
                    .py(px(6.))
                    .text_color(t.faint)
                    .child("Hay más cambios que no caben aquí."),
            );
        }
        out
    }
}

impl Render for Timeline {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let room = window.viewport_size();
        let (wide, high) = (
            ui::fit(room.width.into(), 860.),
            ui::fit(room.height.into(), 600.),
        );
        let ready = matches!(&self.shown, Some(Ok((_, lines))) if !lines.is_empty());
        let mut list = div()
            .id("copies")
            .role(Role::Group)
            .aria_label("Copias de la nota")
            .flex_none()
            .w(px(if wide < 560. { 124. } else { 190. }))
            .h_full()
            .overflow_y_scroll()
            .p(px(8.))
            .border_r_1()
            .border_color(t.line)
            .flex()
            .flex_col()
            .gap(px(2.));
        for (i, copy) in self.copies.iter().enumerate() {
            let on = i == self.at;
            let name = copy.when("%d/%m/%Y %H:%M");
            let ring = t.text;
            list = list.child(
                div()
                    .id(("copy", i))
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .aria_selected(on)
                    .flex_none()
                    .h(px(32.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(t.round(8.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .tab_index(0)
                    .focus_visible(move |s| s.border_color(ring))
                    .when(on, |d| d.bg(t.active))
                    .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                    .child(div().truncate().child(name))
                    .on_click(cx.listener(move |view, _, _, cx| view.show(i, cx))),
            );
        }
        let message = |text: SharedString| {
            div()
                .p(px(24.))
                .text_color(t.muted)
                .child(text)
                .into_any_element()
        };
        let detail = match &self.shown {
            _ if self.copies.is_empty() => message(
                "Aún no hay copias de esta nota. Se guarda una antes de editarla, como mucho \
                 cada cinco minutos."
                    .into(),
            ),
            None => message("Leyendo…".into()),
            Some(Err(e)) => message(e.clone().into()),
            Some(Ok((_, lines))) if lines.is_empty() => {
                message("La nota está igual que en esta copia.".into())
            }
            Some(Ok((_, lines))) => div()
                .id(("diff", self.at))
                .size_full()
                .overflow_y_scroll()
                .py(px(8.))
                .font_family(ui::mono())
                .text_size(px(12.5))
                .line_height(px(19.))
                .children(self.lines(lines, t))
                .into_any_element(),
        };
        ui::float_card(t)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|view, e: &KeyDownEvent, _, cx| {
                match e.keystroke.key.as_str() {
                    "escape" => overlay::close(cx),
                    "up" => view.show(view.at.saturating_sub(1), cx),
                    "down" => view.show(view.at + 1, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .w(px(wide))
            .h(px(high))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(18.))
                    .py(px(12.))
                    .border_b_1()
                    .border_color(t.line)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(ui::heading("Historial de la nota").text_size(px(16.)))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.5))
                                    .text_color(t.muted)
                                    .child(note_drag::name(&self.path)),
                            ),
                    )
                    .child(
                        ui::icon_button("timeline-close", "close", "Cerrar", None, t)
                            .on_click(|_, _, cx| overlay::close(cx)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(!self.copies.is_empty(), |d| d.child(list))
                    .child(div().flex_1().min_w_0().h_full().child(detail)),
            )
            .when(!self.copies.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.))
                        .px(px(18.))
                        .py(px(10.))
                        .border_t_1()
                        .border_color(t.line)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.))
                                .text_size(px(12.5))
                                .text_color(t.muted)
                                .child("− estaba entonces y ya no · + se escribió después"),
                        )
                        .child(
                            ui::button(
                                "timeline-restore",
                                "Restaurar esta copia",
                                ui::Kind::Primary,
                                ready,
                                t,
                            )
                            .when(ready, |d| {
                                d.on_click(
                                    cx.listener(|view, _, window, cx| view.restore(window, cx)),
                                )
                            }),
                        ),
                )
            })
    }
}
