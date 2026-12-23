//! Preguntar a la rama: se escribe la pregunta, se ve qué hojas saldrían y con qué texto, y solo
//! entonces se envía. Al cerrar la ventanita se suelta todo y se para lo que esté en marcha.
use super::*;
use crate::{
    access::{Access, Level},
    ask::{self, Pick, Piece},
};

pub(super) struct Asking {
    question: Entity<input::TextInput>,
    stage: Stage,
    /// Distingue una respuesta de otra que ya no se espera.
    turn: u64,
    problem: Option<SharedString>,
}

enum Stage {
    Write,
    Choosing,
    Review {
        pick: Pick,
        /// La hoja de la que se enseña el texto.
        open: Option<usize>,
    },
    Waiting {
        pieces: Vec<Piece>,
        _run: ask::Run,
    },
    Done {
        pieces: Vec<Piece>,
        answer: SharedString,
    },
}

impl Workspace {
    pub(super) fn open_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let question = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = "Tu pregunta. Vacía, resume la rama".into();
            field
        });
        window.focus(&question.focus_handle(cx), cx);
        self.asking = Some(Asking {
            question,
            stage: Stage::Write,
            turn: 0,
            problem: None,
        });
        cx.notify();
    }

    fn close_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking.take().is_some() {
            window.focus(&self.focus, cx);
            self.trim_soon(window, cx);
            cx.notify();
        }
    }

    pub(super) fn ask_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(asking) = &self.asking else {
            return false;
        };
        match key.key.as_str() {
            "escape" => self.close_ask(window, cx),
            "enter" if asking.question.focus_handle(cx).is_focused(window) => self.choose(cx),
            _ => return false,
        }
        true
    }

    /// Busca las hojas en otro hilo y las enseña. Aquí no sale nada del equipo.
    fn choose(&mut self, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        let excluded = self.vault.exclusions().to_vec();
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        if !matches!(asking.stage, Stage::Write | Stage::Review { .. }) {
            return;
        }
        let access = storage::data().map(|data| Access::load(&data));
        let allowed = access.is_ok_and(|a| a.enabled && a.level(&root) != Level::None);
        if !allowed {
            asking.problem = Some(
                "La IA no tiene permiso para leer esta rama. Dale «Leer» en Configuración › \
                 Inteligencia artificial."
                    .into(),
            );
            return cx.notify();
        }
        asking.turn += 1;
        asking.problem = None;
        asking.stage = Stage::Choosing;
        let (turn, question) = (asking.turn, asking.question.read(cx).content.to_string());
        let job = cx.background_executor().spawn(async move {
            ask::pick(&root, &question, &|path| {
                let inner = path.strip_prefix(&root).unwrap_or(path);
                excluded.iter().any(|out| inner.starts_with(out))
            })
        });
        cx.spawn(async move |this, cx| {
            let pick = job.await;
            this.update(cx, |v, cx| {
                let Some(asking) = v.asking.as_mut().filter(|a| a.turn == turn) else {
                    return;
                };
                if pick.pieces.is_empty() {
                    asking.stage = Stage::Write;
                    asking.problem = Some(
                        "Ninguna hoja habla de eso. Prueba con las palabras que uses en ellas."
                            .into(),
                    );
                } else {
                    asking.stage = Stage::Review { pick, open: None };
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn send_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        let Stage::Review { pick, .. } = &mut asking.stage else {
            return;
        };
        let question = asking.question.read(cx).content.to_string();
        let (run, pending) = match ask::start(ask::message(&pick.pieces, &question)) {
            Ok(started) => started,
            Err(e) => {
                asking.problem = Some(e.to_string().into());
                return cx.notify();
            }
        };
        let pieces = std::mem::take(&mut pick.pieces);
        let total = pick.total;
        asking.turn += 1;
        asking.problem = None;
        asking.stage = Stage::Waiting { pieces, _run: run };
        // El campo y el botón dejan de verse: sin esto, Escape no llegaría a cerrar el panel.
        window.focus(&self.focus, cx);
        let turn = asking.turn;
        // Un hilo propio: puede tardar minutos y no debe ocupar uno de los de la app.
        let (send, answer) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || send.send(pending.wait()).ok());
        cx.spawn(async move |this, cx| {
            let result = answer.await;
            this.update(cx, |v, cx| {
                let Some(asking) = v.asking.as_mut().filter(|a| a.turn == turn) else {
                    return;
                };
                let Stage::Waiting { pieces, .. } = &mut asking.stage else {
                    return;
                };
                let pieces = std::mem::take(pieces);
                match result {
                    Ok(Ok(answer)) => {
                        asking.stage = Stage::Done {
                            pieces,
                            answer: answer.into(),
                        }
                    }
                    failed => {
                        let why = match failed {
                            Ok(Err(e)) => e.to_string(),
                            _ => "Claude Code se cerró sin responder.".into(),
                        };
                        asking.problem = Some(why.into());
                        asking.stage = Stage::Review {
                            pick: Pick { pieces, total },
                            open: None,
                        };
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn save_answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        let Stage::Done { pieces, answer } = &asking.stage else {
            return;
        };
        let question = asking.question.read(cx).content.to_string();
        match ask::save(&self.vault.path, &question, answer, pieces) {
            Ok(path) => {
                self.close_ask(window, cx);
                self.survey_links(cx);
                self.navigate(Navigation::Open(path), window, cx);
            }
            Err(e) => {
                asking.problem = Some(format!("No se pudo guardar. {e}").into());
                cx.notify();
            }
        }
    }

    fn sent_rows(&self, pick: &Pick, open: Option<usize>, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = theme::of(cx);
        let mut rows = Vec::new();
        for (i, piece) in pick.pieces.iter().enumerate() {
            let kb = (piece.text.len() as f32 / 1000.).max(0.1);
            let size = format!(
                "{kb:.1} kB{}",
                if piece.cut { ", el principio" } else { "" }
            );
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id(("ask-piece", i))
                            .role(Role::Button)
                            .aria_label(format!("Ver el texto de {}", piece.name))
                            .tab_index(0)
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .px(px(8.))
                            .py(px(5.))
                            .rounded(t.round(8.))
                            .cursor_pointer()
                            .focus_visible(|s| s.bg(t.hover))
                            .child(motion::hover(t.hover, 8.))
                            .child(ui::icon("note", 14., t.muted))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(piece.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(12.))
                                    .text_color(t.faint)
                                    .child(size),
                            )
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(Asking {
                                    stage: Stage::Review { open, .. },
                                    ..
                                }) = &mut v.asking
                                {
                                    *open = (*open != Some(i)).then_some(i);
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        ui::icon_button(("ask-drop", i), "close", "No enviar esta hoja", None, t)
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(Asking {
                                    stage: Stage::Review { pick, open },
                                    ..
                                }) = &mut v.asking
                                    && i < pick.pieces.len()
                                {
                                    pick.pieces.remove(i);
                                    *open = None;
                                    cx.notify();
                                }
                            })),
                    )
                    .into_any_element(),
            );
            if open == Some(i) {
                rows.push(
                    div()
                        .mx(px(8.))
                        .mb(px(6.))
                        .p(px(10.))
                        .rounded(t.round(8.))
                        .bg(t.hover)
                        .text_size(px(12.))
                        .text_color(t.muted)
                        .child(piece.text.clone())
                        .into_any_element(),
                );
            }
        }
        rows
    }

    pub(super) fn ask_dialog(&self, asking: &Asking, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let hint = |text: String| div().text_size(px(12.5)).text_color(t.muted).child(text);
        let close = || {
            ui::button("ask-close", "Cerrar", ui::Kind::Plain, true, t)
                .on_click(cx.listener(|v, _, w, cx| v.close_ask(w, cx)))
        };
        let foot = div().flex().justify_end().gap(px(8.));
        let mut body = div()
            .id("ask-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.));
        let foot = match &asking.stage {
            Stage::Write => {
                body = body.child(hint(
                    "Drasil busca las hojas que tienen que ver y te las enseña. No se envía nada \
                     hasta que lo confirmes."
                        .into(),
                ));
                foot.child(close()).child(
                    ui::button(
                        "ask-choose",
                        "Ver qué se enviaría",
                        ui::Kind::Primary,
                        true,
                        t,
                    )
                    .on_click(cx.listener(|v, _, window, cx| {
                        if let Some(asking) = &v.asking {
                            window.focus(&asking.question.focus_handle(cx), cx);
                        }
                        v.choose(cx)
                    })),
                )
            }
            Stage::Choosing => {
                body = body.child(motion::pulse(
                    "ask-choosing",
                    hint("Buscando en las hojas…".into()),
                ));
                foot.child(close())
            }
            Stage::Review { pick, open } => {
                let n = pick.pieces.len();
                let bytes: usize = pick.pieces.iter().map(|p| p.text.len()).sum();
                body = body
                    .child(hint(format!(
                        "Se enviaría tu pregunta y el texto de {n} de {} hojas ({} kB) a \
                         Anthropic, con tu cuenta de Claude Code. Pulsa una para leer lo que \
                         saldría. Lo que parece una contraseña va tapado.",
                        pick.total,
                        bytes.div_ceil(1000)
                    )))
                    .children(self.sent_rows(pick, *open, cx));
                foot.child(close()).child(
                    ui::button("ask-send", "Enviar", ui::Kind::Primary, n > 0, t)
                        .when(n > 0, |b| {
                            b.on_click(cx.listener(|v, _, w, cx| v.send_question(w, cx)))
                        }),
                )
            }
            Stage::Waiting { pieces, .. } => {
                body = body.child(motion::pulse(
                    "ask-waiting",
                    hint(format!(
                        "Claude está leyendo {}. Al cerrar se cancela.",
                        super::selection::count(pieces.len())
                    )),
                ));
                foot.child(close())
            }
            Stage::Done { answer, .. } => {
                body = body
                    .gap(px(8.))
                    .children(input::render_static(answer, 14., 400, t));
                let text = answer.to_string();
                foot.child(close())
                    .child(
                        ui::button("ask-copy", "Copiar", ui::Kind::Plain, true, t).on_click(
                            cx.listener(move |v, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                                v.announce("Respuesta copiada.", cx);
                            }),
                        ),
                    )
                    .child(
                        ui::button("ask-save", "Guardar como hoja", ui::Kind::Primary, true, t)
                            .on_click(cx.listener(|v, _, w, cx| v.save_answer(w, cx))),
                    )
            }
        };
        let editable = matches!(asking.stage, Stage::Write | Stage::Review { .. });
        let card = div()
            .id("ask-card")
            .role(Role::Dialog)
            .aria_label("Preguntar a la rama")
            .relative()
            .occlude()
            .overflow_hidden()
            .w(px(600.))
            .max_w_full()
            .max_h(px(640.))
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .rounded(t.round(18.))
            .bg(t.raised)
            .border_1()
            .border_color(t.line_strong)
            .shadow(ui::lift(t, 48.))
            .text_color(t.text)
            .text_size(px(13.5))
            .child(ui::sheen(t, 96.))
            .child(ui::heading(format!(
                "Preguntar a «{}»",
                label(&self.vault.path)
            )))
            .child(if editable {
                asking.question.clone().into_any_element()
            } else {
                let question = asking.question.read(cx).content.to_string();
                let shown = if question.trim().is_empty() {
                    "Resumen de la rama".to_owned()
                } else {
                    question
                };
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(shown)
                    .into_any_element()
            })
            .children(asking.problem.clone().map(|why| ui::problem(why, t)))
            .child(body)
            .child(foot);
        ui::layer(
            div()
                .child(motion::glow("scrim", t.scrim, 0., true).entering())
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.))
                .child(motion::pop("ask", card)),
        )
    }
}
