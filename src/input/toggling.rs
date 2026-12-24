//! Prueba de pasar una hoja de bloques a Markdown puro y volver, dibujándola sin tarjeta gráfica
//! ni ventana del sistema. En Windows y Linux el texto pasa por el sistema de verdad.
use super::*;
use gpui::{HeadlessAppContext, PlatformTextSystem, ScrollHandle};
use std::sync::{Arc, OnceLock};

/// Como la pestaña de una hoja: el editor y, en Markdown puro, su vista previa al lado.
struct Page {
    editor: Entity<TextInput>,
    preview: Option<Entity<TextInput>>,
    scroll: ScrollHandle,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let side = |id: &'static str| div().id(id).flex_1().min_w_0().h_full();
        div()
            .flex()
            .size_full()
            .child(
                side("body")
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(self.editor.clone()),
            )
            .children(self.preview.clone().map(|p| side("preview").child(p)))
    }
}

/// Un bloque de cada clase, con acentos y un emoji.
const TEXT: &str = "---\nestado: activa\n---\n\n# Título\n\n\
    Un **párrafo**, *x*, [[Otra]], `código`, #tema y $a^2$.\nsegunda\n\n\
    - uno\n- [ ] dos\n\t- tres\n-\n\n1. a\n\n> cita\n\n\
    | a | b |\n| --- | --- |\n| 1 | **2** |\n\n\
    <!-- kanban -->\n| Hacer | Hecho |\n| --- | --- |\n| x | y |\n\n---\n\n\
    ```rust\nfn main() {}\n```\n\n$$\nx^2\n$$\n\n![](a.png)\n\n[voz](a.mp3)\n\n\
    <b>html</b>\n\nFin ñandú 🌳[^1].\n\n[^1]: nota\n\n";

/// Sin ventana, Windows trae un sistema de texto vacío: se le pide la plataforma entera para
/// pasar por DirectWrite. macOS solo deja crear la suya en el hilo principal, donde no corren
/// las pruebas, así que ahí el texto se mide sin dibujar letras.
fn text_system() -> Arc<dyn PlatformTextSystem> {
    static SYSTEM: OnceLock<Arc<dyn PlatformTextSystem>> = OnceLock::new();
    SYSTEM
        .get_or_init(|| {
            if cfg!(target_os = "macos") {
                Arc::new(gpui::NoopTextSystem::new())
            } else {
                gpui_platform::current_platform(!cfg!(windows)).text_system()
            }
        })
        .clone()
}

/// Con el cursor en cada posición del texto, dibuja la hoja en Markdown puro y otra vez en
/// bloques.
fn toggle_everywhere(eol: &str) {
    let mut cx = HeadlessAppContext::new(text_system());
    cx.update(crate::theme::init);
    let text = TEXT.replace('\n', eol);
    let dir = tempfile::tempdir().unwrap();
    let note = |text: SharedString, scroll: ScrollHandle, cx: &mut Context<Page>| {
        cx.new(|cx| TextInput::markdown(text, dir.path(), dir.path(), scroll, cx))
    };
    let window = cx
        .open_window(size(px(900.), px(700.)), |window, cx| {
            cx.new(|cx| {
                let scroll = ScrollHandle::new();
                let editor = note(text.clone().into(), scroll.clone(), cx);
                window.focus(&editor.read(cx).focus_handle.clone(), cx);
                Page {
                    editor,
                    preview: None,
                    scroll,
                }
            })
        })
        .unwrap();
    for at in (0..=text.len()).filter(|at| text.is_char_boundary(*at)) {
        for raw in [true, false] {
            let blocks = cx
                .update(|cx| {
                    let page = window.update(cx, |page, window, cx| {
                        page.editor.update(cx, |editor, cx| {
                            editor.set_raw(raw, cx);
                            if raw {
                                editor.move_to(at, window, cx);
                            }
                        });
                        page.preview =
                            raw.then(|| note(text.clone().into(), ScrollHandle::new(), cx));
                        cx.notify();
                        page.editor.clone()
                    })?;
                    cx.update_window(window.into(), |_, window, cx| {
                        window.draw(cx).clear(cx);
                        let body = page.read(cx).body.as_ref();
                        body.and_then(|b| b.parsed.as_ref())
                            .map_or(0, |(_, list)| list.len())
                    })
                })
                .unwrap();
            // En Markdown puro todo el texto es un solo bloque.
            assert_eq!(blocks == 1, raw, "cursor en {at}, {blocks} bloques");
        }
    }
}

#[test]
fn a_note_goes_to_raw_and_back_with_the_cursor_anywhere() {
    toggle_everywhere("\n");
}

#[test]
fn a_note_with_windows_line_ends_goes_to_raw_and_back() {
    toggle_everywhere("\r\n");
}

/// Una hoja que se abre ya en Markdown puro se dibuja así la primera vez: al pasar a bloques
/// no puede quedar nada calculado para aquel único bloque.
#[test]
fn a_note_opened_in_raw_goes_to_blocks() {
    let mut cx = HeadlessAppContext::new(text_system());
    cx.update(crate::theme::init);
    let dir = tempfile::tempdir().unwrap();
    let window = cx
        .open_window(size(px(900.), px(700.)), |_, cx| {
            cx.new(|cx| {
                let scroll = ScrollHandle::new();
                let editor = cx.new(|cx| {
                    let text = "# Título\n\n- uno\n".into();
                    let mut editor =
                        TextInput::markdown(text, dir.path(), dir.path(), scroll.clone(), cx);
                    editor.set_raw(true, cx);
                    editor
                });
                Page {
                    editor,
                    preview: None,
                    scroll,
                }
            })
        })
        .unwrap();
    for raw in [true, false] {
        cx.update(|cx| {
            window.update(cx, |page, _, cx| {
                page.editor.update(cx, |editor, cx| editor.set_raw(raw, cx));
                cx.notify();
            })?;
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
        })
        .unwrap();
    }
}
