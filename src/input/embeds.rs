//! Incrustaciones de nota: un párrafo que es solo `![[Nota]]`, `![[Nota#Título]]` o
//! `![[Nota#^id]]` se ve como una tarjeta de solo lectura con ese texto y un botón para
//! ir al original.
//!
//! *Memoria:* se guardan como mucho `MOST` textos, solo de las incrustaciones que se
//! pintaron en el último cuadro; las demás se sueltan (`sweep`). Cada lectura va en
//! segundo plano y se queda en 256 KB. Al guardar el original, la workspace pasa su texto
//! nuevo (`embed_changed`) y la tarjeta se rehace sin volver a leer el disco.
use super::{NoteLink, TextInput, markdown::render_full};
use crate::{
    links,
    pictures::{Look, Want},
    theme::Theme,
    ui,
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, prelude::FluentBuilder, px,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

/// Incrustaciones distintas que se guardan a la vez.
const MOST: usize = 16;
/// Lo más que se lee de una nota incrustada.
const READ: u64 = 256 * 1024;
/// Bloques que se pintan de una incrustación.
const LINES: usize = 40;
/// Líneas y letras que se guardan de cada una.
const KEPT: (usize, usize) = (60, 6000);
/// Lo más ancha y alta que se ve una imagen dentro de la tarjeta.
const PICTURE: (f32, f32) = (620., 320.);

/// Lo que se enseña de `text` para `part` (lo que va tras `#`, si hay): el bloque, el
/// apartado o el principio de la nota, o el motivo de que no haya nada.
pub(crate) fn shown(text: &str, part: Option<&str>) -> Result<String, String> {
    let part = part.map(str::trim).filter(|p| !p.is_empty());
    let out = crate::peek::section(text, part, KEPT.0, KEPT.1);
    match part {
        Some(id) if id.starts_with('^') && out.is_empty() => {
            Err(format!("Esa hoja no tiene ningún bloque «{id}»."))
        }
        _ if out.trim().is_empty() => Err("La hoja está vacía.".to_owned()),
        _ => Ok(out),
    }
}

enum State {
    Loading,
    Missing,
    Ready(Shown),
}

struct Embed {
    /// Archivo del que sale, cuando ya se sabe.
    path: Option<PathBuf>,
    state: State,
    _task: Option<gpui::Task<()>>,
}

#[derive(Default)]
pub(super) struct Embeds {
    cache: RefCell<HashMap<String, Embed>>,
    used: RefCell<HashSet<String>>,
    /// Trozos de la propia nota (`![[#Título]]`, `![[#^id]]`): salen del texto que se está
    /// editando, y valen mientras no cambie.
    own: RefCell<Own>,
}

type Shown = Result<Rc<str>, Rc<str>>;

#[derive(Default)]
struct Own {
    text: SharedString,
    parts: HashMap<String, Shown>,
}

impl Embeds {
    /// Suelta las que no se pintaron desde el último barrido.
    pub(super) fn sweep(&self) {
        let used = std::mem::take(&mut *self.used.borrow_mut());
        self.cache
            .borrow_mut()
            .retain(|target, _| used.contains(target));
        let mut own = self.own.borrow_mut();
        own.parts.retain(|target, _| used.contains(target));
        if own.parts.is_empty() {
            *own = Own::default();
        }
    }

    /// La nota ya no se ve: se suelta todo.
    pub(super) fn rest(&self) {
        self.cache.borrow_mut().clear();
        self.used.borrow_mut().clear();
        *self.own.borrow_mut() = Own::default();
    }

    /// El archivo `path` cambió a `text`: se rehacen sus incrustaciones. Devuelve si había
    /// alguna.
    fn changed(&self, path: &Path, text: &str) -> bool {
        let mut any = false;
        for (target, embed) in self.cache.borrow_mut().iter_mut() {
            if embed.path.as_deref() == Some(path) {
                let part = target.split_once('#').map(|(_, p)| p);
                embed.state = State::Ready(shown(text, part).map(Into::into).map_err(Into::into));
                embed._task = None;
                any = true;
            }
        }
        any
    }
}

impl TextInput {
    /// Copia la referencia del bloque que hay en `offset` (`[[Nota#^id]]`), poniéndole un
    /// `^id` si no lo tiene. En un título copia `[[Nota#Título]]`. Devuelve lo copiado o
    /// por qué no se pudo.
    pub fn copy_block_ref(
        &mut self,
        offset: usize,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Result<String, &'static str> {
        let body = self.body.as_ref().ok_or("Esta pestaña no es una hoja.")?;
        let from = body.around.from.clone();
        let note = body
            .around
            .names
            .as_ref()
            .and_then(|n| n.shortest(&from, &from))
            .unwrap_or_else(|| links::name(&from).to_owned());
        let list = self.list();
        let heading = list
            .iter()
            .find(|b| b.heading > 0 && b.range.start <= offset && offset <= b.range.end)
            .map(|b| {
                let raw = &self.content[b.range.clone()];
                raw.trim_start_matches('#')
                    .trim()
                    .trim_end_matches('#')
                    .trim()
                    .to_owned()
            });
        let reference = if let Some(title) = heading.filter(|t| !t.is_empty()) {
            format!("[[{note}#{title}]]")
        } else {
            let found = crate::blocks::at(&self.content, offset)
                .ok_or("Pon el cursor en un párrafo o una viñeta.")?;
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as u64);
            let (changed, id) = crate::blocks::ensure(&self.content, &found, seed);
            if let Some(text) = changed {
                let mut caret = self.selected_range.end;
                if caret >= found.tail {
                    caret += id.len() + 2;
                }
                self.commit(super::visual::Edit::new(text, caret), window, cx);
            }
            format!("[[{note}#^{id}]]")
        };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(reference.clone()));
        Ok(reference)
    }

    /// Se guardó `path` con `text`: si esta nota lo incrusta, se vuelve a pintar.
    pub fn embed_changed(&mut self, path: &Path, text: &str, cx: &mut Context<Self>) {
        if let Some(body) = self.body.as_ref() {
            // Las consultas vivas pueden cambiar con cualquier nota, salvo con esta, que
            // no sale en su propia lista: escribir en ella no repite sus consultas.
            let mine = links::path(&body.root, &body.around.from) == path;
            let queries = !mine && body.queries.stale();
            if body.embeds.changed(path, text) || queries {
                cx.notify();
            }
        }
    }

    /// Lo que hay de `target`; si aún no se tiene, se pide.
    fn embed_state(&self, target: &str, cx: &mut Context<Self>) -> Option<Shown> {
        let body = self.body.as_ref()?;
        body.embeds.used.borrow_mut().insert(target.to_owned());
        if let Some(part) = target.strip_prefix('#') {
            let mut own = body.embeds.own.borrow_mut();
            // El mismo texto comparte puntero: comparar no lo recorre.
            let same =
                own.text.as_ptr() == self.content.as_ptr() && own.text.len() == self.content.len();
            if !same {
                own.parts.clear();
                own.text = self.content.clone();
            }
            let text = &self.content;
            let found = own
                .parts
                .entry(target.to_owned())
                .or_insert_with(|| shown(text, Some(part)).map(Into::into).map_err(Into::into));
            return Some(found.clone());
        }
        if let Some(embed) = body.embeds.cache.borrow().get(target) {
            return match &embed.state {
                State::Loading => None,
                State::Missing => Some(Err("Esa hoja no existe.".into())),
                State::Ready(found) => Some(found.clone()),
            };
        }
        let names = body.around.names.clone()?;
        let mut cache = body.embeds.cache.borrow_mut();
        if cache.len() >= MOST {
            return Some(Err("Hay demasiadas incrustaciones a la vista.".into()));
        }
        let (path, state) = match names.resolve(target, &body.around.from) {
            Some(id) => (Some(links::path(&body.root, &id)), State::Loading),
            None => (None, State::Missing),
        };
        let task = path.clone().map(|path| {
            let target = target.to_owned();
            let part = target.split_once('#').map(|(_, p)| p.to_owned());
            cx.spawn(async move |this, cx| {
                let found = cx
                    .background_executor()
                    .spawn(async move {
                        use std::io::Read;
                        let mut bytes = Vec::new();
                        std::fs::File::open(&path)
                            .and_then(|f| f.take(READ).read_to_end(&mut bytes))
                            .map_err(|e| format!("No se pudo leer: {e}"))?;
                        shown(&String::from_utf8_lossy(&bytes), part.as_deref())
                    })
                    .await;
                this.update(cx, |input, cx| {
                    let Some(body) = input.body.as_ref() else {
                        return;
                    };
                    if let Some(embed) = body.embeds.cache.borrow_mut().get_mut(&target) {
                        embed.state = State::Ready(found.map(Into::into).map_err(Into::into));
                        embed._task = None;
                    }
                    cx.notify();
                })
                .ok();
            })
        });
        cache.insert(
            target.to_owned(),
            Embed {
                path,
                state,
                _task: task,
            },
        );
        None
    }

    /// La tarjeta de una incrustación. Al pulsarla se edita el `![[…]]`; el botón abre el
    /// original. Devuelve también si ya tiene su alto definitivo.
    pub(super) fn embed_view(
        &self,
        target: &str,
        start: usize,
        t: &'static Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (gpui::Stateful<gpui::Div>, bool) {
        let state = self.embed_state(target, cx);
        let mut settled = state.is_some();
        let (name, part) = target.split_once('#').unwrap_or((target, ""));
        let title = if name.trim().is_empty() {
            format!("En esta hoja › {}", part.trim())
        } else if part.is_empty() {
            links::name(name.trim()).to_owned()
        } else {
            format!("{} › {}", links::name(name.trim()), part.trim())
        };
        let known = settled;
        let open = target.to_owned();
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(12.5))
            .text_color(t.muted)
            .child(ui::icon("link", 14., t.faint))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .id(("embed-open", start))
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .hover(|d| d.bg(t.hover).text_color(t.text))
                    .child("Ir al original")
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(NoteLink {
                            target: open.clone(),
                            open: true,
                        });
                    })),
            );
        let mut card = div()
            .id(("embed", start))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(14.))
            .py(px(10.))
            .rounded(t.round(8.))
            .border_l_2()
            .border_color(t.accent)
            .bg(t.code)
            .line_height(px(24.))
            .child(head)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |input, _, window, cx| {
                    cx.stop_propagation();
                    input.close_menus(cx);
                    window.focus(&input.focus_handle, cx);
                    input.move_to(start, window, cx);
                }),
            );
        card = match state {
            None => card.child(div().text_color(t.faint).child("Leyendo…")),
            Some(Err(why)) => card.child(div().text_color(t.faint).child(why.to_string())),
            Some(Ok(text)) => {
                let base = self.embed_base(target);
                let (scale, view) = (window.scale_factor(), cx.entity_id());
                let picture = |dest: &str, alt: &str, cx: &mut gpui::App| {
                    let (view, done) = self.embed_picture(&base, dest, alt, scale, view, t, cx);
                    settled &= done;
                    view
                };
                card.children(render_full(&text, 15., LINES, picture, cx))
            }
        };
        (card.when(!known, |d| d.opacity(0.7)), settled)
    }

    /// La carpeta de la nota incrustada: de ella parten las rutas de sus imágenes.
    fn embed_base(&self, target: &str) -> PathBuf {
        let Some(body) = self.body.as_ref() else {
            return PathBuf::new();
        };
        let cache = body.embeds.cache.borrow();
        let other = cache.get(target).and_then(|e| e.path.as_ref()?.parent());
        match other {
            Some(folder) => folder.to_owned(),
            None => body
                .root
                .join(links::folder(&body.around.from).trim_end_matches('/')),
        }
    }

    /// Una imagen de la nota incrustada, al tamaño en que se ve y con el mismo almacén que las
    /// de la nota: se suelta al dejar de verse. Devuelve si ya se sabe cuánto ocupa.
    #[allow(clippy::too_many_arguments)]
    fn embed_picture(
        &self,
        base: &Path,
        dest: &str,
        alt: &str,
        scale: f32,
        view: gpui::EntityId,
        t: &'static Theme,
        cx: &mut gpui::App,
    ) -> (gpui::AnyElement, bool) {
        let say = |text: String| {
            div()
                .text_color(t.faint)
                .text_size(px(13.))
                .child(text)
                .into_any_element()
        };
        let Some((body, path)) = self.body.as_ref().zip(super::local(base, dest)) else {
            return (say(format!("Imagen de fuera de este equipo: {dest}")), true);
        };
        let spare = super::local(&body.root, dest.trim_start_matches("../"));
        let seen = |(width, height): (u32, u32)| {
            let ratio = width.max(1) as f32 / height.max(1) as f32;
            let width = (width as f32).min(ratio * PICTURE.1).min(PICTURE.0);
            (width, ratio)
        };
        let mut look = |path: &Path| {
            let fit = |extent| seen(extent).0 * scale;
            body.pictures.look(path, Want::Load, fit, view, cx)
        };
        let found = match (look(&path), spare) {
            (Look::Missing, Some(spare)) if spare != path => look(&spare),
            (found, _) => found,
        };
        match found {
            Look::Ready(extent, data) => {
                let (width, ratio) = seen(extent);
                let place = div()
                    .relative()
                    // El ancho propio va primero: con `w_full` el alto se medía con el de la
                    // tarjeta entera y quedaba un hueco debajo.
                    .w(px(width))
                    .max_w_full()
                    .aspect_ratio(ratio)
                    .rounded(t.round(8.));
                let place = match data {
                    Some(data) => place.child(
                        gpui::img(data)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(gpui::ObjectFit::Fill)
                            .rounded(t.round(8.)),
                    ),
                    None => place.bg(t.hover),
                };
                (place.into_any_element(), true)
            }
            Look::Missing => {
                let name = if alt.is_empty() { dest } else { alt };
                (say(format!("Imagen no encontrada: {name}")), true)
            }
            Look::Waiting => (say("Cargando la imagen…".into()), false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn what_an_embed_shows_or_why_not() {
        let text = "# Plan\nUno ^a\n\n## Hoy\nDos\n";
        assert_eq!(shown(text, Some("^a")).unwrap(), "Uno");
        assert_eq!(shown(text, Some("Hoy")).unwrap(), "## Hoy\nDos");
        assert!(shown(text, None).unwrap().starts_with("# Plan"));
        assert!(shown(text, Some("^b")).unwrap_err().contains("«^b»"));
        assert_eq!(shown("", None).unwrap_err(), "La hoja está vacía.");
    }
}
