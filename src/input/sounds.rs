//! Un audio en la hoja: un párrafo que es solo un enlace a él se ve como un reproductor, con
//! la onda del sonido por barra de progreso.
use super::*;
use crate::{
    player::{self, BARS, Player, Stamp, Wave},
    recorder,
    theme::Theme,
    ui,
};
use gpui::{prelude::*, *};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

enum State {
    /// Al soltarla se deja de leer el archivo.
    Reading(#[expect(dead_code)] Task<()>, #[expect(dead_code)] Arc<()>),
    Ready(Rc<Wave>),
    Failed,
}

/// Los audios de una hoja abierta. Se van con ella, y el que suene se calla.
#[derive(Default)]
pub(super) struct Sounds {
    waves: RefCell<HashMap<PathBuf, (Stamp, State)>>,
    playing: Option<Player>,
    /// Redibuja mientras suena.
    tick: Option<Task<()>>,
    problem: Option<(PathBuf, String)>,
}

/// Si `raw` es solo un enlace a un audio de la rama, su destino y su texto.
pub(super) fn sound(raw: &str) -> Option<(String, String)> {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let mut found: Option<(String, String)> = None;
    let mut open = false;
    for event in Parser::new(raw) {
        match event {
            Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) => {}
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. })
                if found.is_none() && player::is_audio(&dest_url) && !dest_url.contains("://") =>
            {
                found = Some((dest_url.to_string(), String::new()));
                open = true;
            }
            Event::End(TagEnd::Link | TagEnd::Image) => open = false,
            Event::Text(text) | Event::Code(text) if open => found.as_mut()?.1.push_str(&text),
            _ => return None,
        }
    }
    found
}

impl TextInput {
    fn sounds(&mut self) -> Option<&mut Sounds> {
        self.body.as_mut().map(|body| &mut body.sounds)
    }

    /// La onda de `path`, o empieza a leerla.
    fn wave_of(&self, path: &Path, stamp: Stamp, cx: &mut Context<Self>) -> Option<Rc<Wave>> {
        let body = self.body.as_ref()?;
        let mut waves = body.sounds.waves.borrow_mut();
        if let Some((seen, state)) = waves.get(path)
            && *seen == stamp
        {
            return match state {
                State::Ready(wave) => Some(wave.clone()),
                _ => None,
            };
        }
        let wanted = Arc::new(());
        let (file, weak) = (path.to_owned(), Arc::downgrade(&wanted));
        let read = cx.background_spawn(async move { player::wave(&file, &weak) });
        let file = path.to_owned();
        let task = cx.spawn(async move |this, cx| {
            let made = read.await;
            this.update(cx, |input, cx| {
                if let Some(sounds) = input.sounds() {
                    let state = match made {
                        Ok(wave) => State::Ready(Rc::new(wave)),
                        Err(_) => State::Failed,
                    };
                    sounds.waves.get_mut().insert(file, (stamp, state));
                }
                cx.notify();
            })
            .ok();
        });
        waves.insert(path.to_owned(), (stamp, State::Reading(task, wanted)));
        None
    }

    /// Suena desde `from`, o desde donde iba.
    fn play(&mut self, path: &Path, from: Option<Duration>, cx: &mut Context<Self>) {
        let Some(sounds) = self.sounds() else { return };
        sounds.problem = None;
        let same = (sounds.playing.as_ref()).filter(|p| p.path == path && !p.over());
        if let Some(player) = same {
            if let Some(from) = from {
                player.seek(from);
            }
            player.pause(false);
        } else {
            match Player::start(path, from.unwrap_or_default()) {
                Ok(player) => sounds.playing = Some(player),
                Err(e) => sounds.problem = Some((path.to_owned(), e.to_string())),
            }
        }
        sounds.tick = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let going = this.update(cx, |input, cx| {
                    cx.notify();
                    let Some(sounds) = input.sounds() else {
                        return false;
                    };
                    let Some(player) = &sounds.playing else {
                        return false;
                    };
                    if player.over() {
                        sounds.problem = player.error().map(|e| (player.path.clone(), e));
                        sounds.playing = None;
                        return false;
                    }
                    !player.paused()
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn toggle_sound(&mut self, path: &Path, cx: &mut Context<Self>) {
        let player = self.sounds().and_then(|s| s.playing.as_ref());
        match player.filter(|p| p.path == path && !p.over() && !p.paused()) {
            Some(player) => {
                player.pause(true);
                cx.notify();
            }
            None => self.play(path, None, cx),
        }
    }

    /// El reproductor del bloque que empieza en `start`.
    pub(super) fn sound_view(
        &self,
        start: usize,
        dest: &str,
        name: &str,
        active: bool,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = match name.trim() {
            "" => dest.rsplit('/').next().unwrap_or(dest).to_owned(),
            name => name.to_owned(),
        };
        let card = div()
            .id(("sound", start))
            .role(Role::Group)
            .aria_label(format!("Audio: {name}"))
            .w_full()
            .h(px(76.))
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(14.))
            .rounded(t.round(12.))
            .bg(t.code)
            .border_2()
            .border_color(if active {
                t.accent
            } else {
                transparent_black()
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |input, _, window, cx| {
                    cx.stop_propagation();
                    input.close_menus(cx);
                    window.focus(&input.focus_handle, cx);
                    input.move_to(start, window, cx);
                }),
            );
        let title = |note: Option<String>| {
            div()
                .flex()
                .gap(px(10.))
                .text_size(px(13.))
                .line_height(px(18.))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text)
                        .child(name.clone()),
                )
                .children(note.map(|n| div().flex_none().text_color(t.muted).child(n)))
        };
        let quiet = |icon: &'static str, note: &str| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(ui::icon(icon, 20., t.faint))
                .child(div().flex_1().min_w_0().child(title(Some(note.to_owned()))))
        };
        let Some(body) = self.body.as_ref() else {
            return card;
        };
        // Si la hoja cambió de carpeta, el audio se busca desde la raíz de la rama.
        let file = [
            markdown::local(&body.base, dest),
            markdown::local(&body.root, dest.trim_start_matches("../")),
        ]
        .into_iter()
        .flatten()
        .find_map(|path| player::stamp(&path).map(|stamp| (path, stamp)));
        let Some((path, stamp)) = file else {
            return card.child(quiet("mic", "No se encuentra el archivo"));
        };
        if recorder::is_live(&path) {
            return card.child(quiet("mic", "Grabando…"));
        }
        let wave = self.wave_of(&path, stamp, cx);
        let failed = matches!(
            body.sounds.waves.borrow().get(&path),
            Some((_, State::Failed))
        );
        let outside = {
            let dest = dest.to_owned();
            ui::icon_button(
                "sound-outside",
                "folder-open",
                "Abrir con el reproductor del sistema",
                None,
                t,
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(FileLink(dest.clone()))))
        };
        if failed {
            return card
                .child(quiet("mic", "Drasil no puede leer este audio"))
                .child(outside);
        }
        let player = (body.sounds.playing.as_ref()).filter(|p| p.path == path && !p.over());
        let at = player.map_or(Duration::ZERO, Player::at);
        let on = player.is_some_and(|p| !p.paused());
        let length = wave.as_ref().map_or(Duration::ZERO, |w| w.length);
        let note = match &body.sounds.problem {
            Some((file, why)) if *file == path => Some(why.clone()),
            _ => None,
        };
        let button = {
            let path = path.clone();
            div()
                .id("sound-play")
                .role(Role::Button)
                .aria_label(if on { "Pausar" } else { "Reproducir" })
                .flex_none()
                .size(px(42.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(t.accent)
                .hover(|s| s.opacity(0.88))
                .child(ui::icon(
                    if on { "pause" } else { "play" },
                    20.,
                    t.on_accent,
                ))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |input, _, _, cx| {
                    cx.stop_propagation();
                    input.toggle_sound(&path, cx);
                }))
        };
        let done = match length.is_zero() {
            true => 0.,
            false => (at.as_secs_f32() / length.as_secs_f32()).min(1.),
        };
        // Dónde quedó dibujada la onda: el clic se traduce a un momento del audio.
        let place = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let moment = {
            let place = place.clone();
            move |x: Pixels| length.mul_f32(share(place.get(), x))
        };
        let (press, drag) = (moment.clone(), moment);
        let (here, there) = (path.clone(), path);
        let bars = wave.map(|wave| wave.bars.clone());
        let line = div()
            .id("sound-wave")
            .role(Role::Slider)
            .aria_label("Avance del audio")
            .h(px(30.))
            .w_full()
            .cursor_pointer()
            .child(
                canvas(
                    move |bounds, _, _| place.set(bounds),
                    move |bounds, _, window, _| {
                        let step = bounds.size.width / BARS as f32;
                        let wide = (step * 0.6).max(px(1.5));
                        for i in 0..BARS {
                            let level = (bars.as_ref()).map_or(0., |b| f32::from(b[i]) / 255.);
                            let tall = (bounds.size.height * level).max(px(3.));
                            let corner = point(
                                bounds.left() + step * i as f32,
                                bounds.center().y - tall / 2.,
                            );
                            let played = (i as f32 + 0.5) / BARS as f32 <= done;
                            let color = if played && done > 0. {
                                t.accent
                            } else {
                                t.line_strong
                            };
                            window.paint_quad(
                                fill(Bounds::new(corner, size(wide, tall)), color)
                                    .corner_radii(wide / 2.),
                            );
                        }
                    },
                )
                .size_full(),
            )
            .when(!length.is_zero(), |d| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |input, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        input.play(&here, Some(press(event.position.x)), cx);
                    }),
                )
                .on_mouse_move(cx.listener(
                    move |input, event: &MouseMoveEvent, _, cx| {
                        let player = input.sounds().and_then(|s| s.playing.as_ref());
                        if event.pressed_button == Some(MouseButton::Left)
                            && let Some(player) = player.filter(|p| p.path == there)
                        {
                            cx.stop_propagation();
                            player.seek(drag(event.position.x));
                            cx.notify();
                        }
                    },
                ))
            });
        let clock = match (length.is_zero(), player.is_some()) {
            (true, _) => "…".to_owned(),
            (_, true) => format!("{} / {}", recorder::clock(at), recorder::clock(length)),
            _ => recorder::clock(length),
        };
        card.child(button)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(title(note))
                    .child(line),
            )
            .child(
                div()
                    .flex_none()
                    .min_w(px(44.))
                    .text_right()
                    .text_size(px(12.5))
                    .text_color(t.muted)
                    .child(clock),
            )
            .child(outside)
    }
}

/// En qué parte del ancho cae `x`, de 0 a 1.
fn share(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    let wide = f32::from(bounds.size.width).max(1.);
    (f32::from(x - bounds.left()) / wide).clamp(0., 1.)
}

#[cfg(test)]
mod tests {
    use super::{super::markdown::blocks, share, sound};
    use gpui::{Bounds, point, px, size};

    #[test]
    fn only_a_link_on_its_own_is_a_player() {
        let raw = "[Grabación 1](<adjuntos/Grabación 1.wav>)";
        assert_eq!(
            sound(raw),
            Some(("adjuntos/Grabación 1.wav".into(), "Grabación 1".into()))
        );
        assert!(sound("![](tema.mp3)").is_some());
        for other in [
            "Escucha [esto](a.mp3)",
            "[a](a.mp3) [b](b.mp3)",
            "[web](https://x.y/a.mp3)",
            "[a](a.pdf)",
        ] {
            assert_eq!(sound(other), None, "{other}");
        }
    }

    #[test]
    fn the_player_is_one_solid_block() {
        let text = format!("Antes\n\n{}\n\nDespués", "[Voz](adjuntos/voz.m4a)");
        let list = blocks(&text);
        let block = list.iter().find(|b| b.sound.is_some()).unwrap();
        assert!(block.solid() && !block.visual() && block.image.is_none());
        assert_eq!(&text[block.range.clone()], "[Voz](adjuntos/voz.m4a)");
    }

    #[test]
    fn a_click_picks_a_moment() {
        let bounds = Bounds::new(point(px(100.), px(0.)), size(px(200.), px(30.)));
        assert_eq!(share(bounds, px(150.)), 0.25);
        assert_eq!(share(bounds, px(20.)), 0.);
        assert_eq!(share(bounds, px(900.)), 1.);
    }
}
