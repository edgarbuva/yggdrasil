// Adapted from GPUI 0.3.0 examples/input.rs (Zed Industries, Apache-2.0, see licenses/GPUI.txt).
mod boards;
mod chrome;
mod comment;
mod effects;
mod embeds;
mod fold;
mod markdown;
mod queries;
mod sketching;
mod sounds;
mod table;
#[cfg(test)]
mod toggling;
mod typing;
pub mod visual;
use crate::theme;
pub use chrome::fold;

pub(crate) use markdown::embed;
pub use markdown::{GUTTER, local, render_slide, render_static};
use std::{ops::Range, time::Instant};

pub struct Edited;
impl gpui::EventEmitter<Edited> for TextInput {}

/// Se ha pedido una imagen: quien conoce la bóveda la elige y la copia.
pub struct PickImage;
impl gpui::EventEmitter<PickImage> for TextInput {}

/// Grabar audio en el cursor.
pub struct RecordHere;
impl gpui::EventEmitter<RecordHere> for TextInput {}

/// Un enlace a un archivo de la rama, tal como está escrito.
pub struct FileLink(pub String);
impl gpui::EventEmitter<FileLink> for TextInput {}

/// Un enlace a otra nota, tal como está escrito: hay que abrirla o, si no, solo crearla.
pub struct NoteLink {
    pub target: String,
    pub open: bool,
}
impl gpui::EventEmitter<NoteLink> for TextInput {}

/// Se pulsó una etiqueta: buscar las notas que la llevan.
pub struct TagClick(pub String);
impl gpui::EventEmitter<TagClick> for TextInput {}

/// Se pegó algo que no es texto: quien conoce la hoja lo guarda en `adjuntos`.
pub enum PasteMedia {
    Image(gpui::Image),
    Files(Vec<std::path::PathBuf>),
}
impl gpui::EventEmitter<PasteMedia> for TextInput {}

/// Se siguió un enlace externo: quien tiene el editor decide dónde se abre.
pub struct WebLink(pub String);
impl gpui::EventEmitter<WebLink> for TextInput {}

/// Cambió qué viñetas están plegadas: quien conoce la nota lo recuerda.
pub struct Folded(pub Vec<String>);
impl gpui::EventEmitter<Folded> for TextInput {}

use gpui::{
    App, Bounds, ClipboardEntry, ClipboardItem, Context, CursorStyle, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, FocusHandle, Focusable, GlobalElementId,
    KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad,
    Pixels, Point, ShapedLine, SharedString, Style, TextRun, UTF16Selection, UnderlineStyle,
    Window, actions, div, fill, point, prelude::*, px, relative, size,
};

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        ShowCharacterPalette,
        Paste,
        Cut,
        Copy,
        Undo,
        Redo,
        Bold,
        Italic,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        SelectHome,
        SelectEnd,
        Top,
        Bottom,
        SelectTop,
        SelectBottom,
        DeleteWord,
        DeleteLine,
        Strike,
        InlineCode,
        AddLink,
        Duplicate,
        MoveUp,
        MoveDown,
    ]
);

pub struct TextInput {
    focus_handle: FocusHandle,
    pub content: SharedString,
    /// Modo foco: el renglón activo se mantiene en el centro de la vista.
    pub typewriter: bool,
    pub placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    body: Option<markdown::Body>,
    is_selecting: bool,
    undo: Vec<Revision>,
    redo: Vec<Revision>,
    typed: Option<(usize, Instant)>,
    /// Sin marco: el contenedor pone el suyo.
    pub bare: bool,
    /// Toma el interlineado de donde está, para los títulos.
    pub large: bool,
    claim: crate::native_focus::Claim,
}

type Revision = (SharedString, Range<usize>);

/// Posición del siguiente límite de palabra en la dirección indicada.
fn word_boundary(text: &str, offset: usize, forward: bool) -> usize {
    use unicode_segmentation::UnicodeSegmentation;
    let is_word = |part: &str| part.chars().any(char::is_alphanumeric);
    if forward {
        text[offset..]
            .split_word_bound_indices()
            .find(|(_, part)| is_word(part))
            .map_or(text.len(), |(i, part)| offset + i + part.len())
    } else {
        text[..offset]
            .split_word_bound_indices()
            .rfind(|(_, part)| is_word(part))
            .map_or(0, |(i, _)| i)
    }
}

impl TextInput {
    /// Posición a un carácter visible de distancia.
    fn stepped(&self, forward: bool) -> usize {
        let at = self.cursor_offset();
        if self.body.is_some() {
            typing::step(&self.content, &self.list(), at, forward)
        } else if forward {
            self.next_boundary(at)
        } else {
            self.previous_boundary(at)
        }
    }

    /// Lleva `at` a donde el cursor puede estar.
    fn settled(&self, at: usize) -> usize {
        if self.body.is_some() {
            typing::settle(&self.content, &self.list(), at)
        } else {
            at
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.stepped(false), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.stepped(true), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.stepped(false), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.stepped(true), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.settled(0), window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    fn line_bounds(&self) -> Range<usize> {
        let at = self.cursor_offset();
        if self.body.is_some() {
            // En una tabla, la línea es la celda.
            let edges = typing::bounds(&self.content, &self.list(), at);
            let start = markdown::line_start(&self.content, at).max(edges.start);
            let end = markdown::line_end(&self.content, at).min(edges.end);
            return self.settled(start.min(at))..self.settled(end.max(at));
        }
        let start = self.content[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = self.content[at..]
            .find('\n')
            .map_or(self.content.len(), |i| at + i);
        start..end
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_bounds().start, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_bounds().end, window, cx);
    }

    fn select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_bounds().start, window, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_bounds().end, window, cx);
    }

    fn top(&mut self, _: &Top, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.settled(0), window, cx);
    }

    fn bottom(&mut self, _: &Bottom, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.settled(self.content.len()), window, cx);
    }

    fn select_top(&mut self, _: &SelectTop, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.settled(0), window, cx);
    }

    fn select_bottom(&mut self, _: &SelectBottom, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.content.len(), window, cx);
    }

    fn word(&self, forward: bool) -> usize {
        let mut at = self.cursor_offset();
        loop {
            let next = word_boundary(&self.content, at, forward);
            let shown = self.settled(next);
            // Las palabras de una dirección o de las propiedades no se ven: se saltan.
            let ahead = if forward {
                shown >= next && shown > at
            } else {
                shown <= next && shown < at
            };
            if ahead || next == at || next == 0 || next == self.content.len() {
                return shown;
            }
            at = next;
        }
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.word(false), window, cx);
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.word(true), window, cx);
    }

    fn select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(self.word(false), window, cx);
    }

    fn select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(self.word(true), window, cx);
    }

    fn delete_word(&mut self, _: &DeleteWord, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.word(false), window, cx);
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete_line(&mut self, _: &DeleteLine, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.line_bounds().start, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    /// Guarda el estado previo a una edición. El tecleo seguido forma un solo paso.
    fn snapshot(&mut self, typing: bool) {
        let at = self.selected_range.end;
        let joined = typing
            && self.typed.is_some_and(|(end, when)| {
                end == at && self.selected_range.is_empty() && when.elapsed().as_millis() < 900
            });
        if !joined {
            if self.undo.len() == 300 {
                self.undo.remove(0);
            }
            self.undo
                .push((self.content.clone(), self.selected_range.clone()));
        }
        self.redo.clear();
        self.typed = None;
    }

    fn restore(&mut self, revision: Revision, window: &Window, cx: &mut Context<Self>) -> Revision {
        let current = (
            std::mem::replace(&mut self.content, revision.0),
            std::mem::replace(&mut self.selected_range, revision.1),
        );
        self.selection_reversed = false;
        self.marked_range = None;
        self.typed = None;
        if let Some(body) = &mut self.body {
            body.reveal = true;
        }
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(Edited);
        cx.notify();
        current
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(revision) = self.undo.pop() {
            let current = self.restore(revision, window, cx);
            self.redo.push(current);
        }
    }

    /// Cambia lo que dice un campo de una línea, con el cursor al final.
    #[cfg(any(windows, target_os = "macos"))]
    pub fn set_line(&mut self, text: String, cx: &mut Context<Self>) {
        let end = text.len();
        self.content = text.into();
        self.selected_range = end..end;
        self.marked_range = None;
        (self.undo, self.redo) = (vec![], vec![]);
        cx.notify();
    }

    /// Sustituye todo el texto como un solo paso que se puede deshacer. Lo usan
    /// las vistas que cambian el archivo sin teclear en él, como el diagrama SQL.
    /// Dónde está el cursor, en bytes del texto.
    pub fn caret(&self) -> usize {
        self.cursor_offset()
    }

    pub fn replace_all(&mut self, text: String, window: &Window, cx: &mut Context<Self>) {
        if self.content.as_ref() == text {
            return;
        }
        self.snapshot(false);
        let at = text.floor_char_boundary(self.selected_range.start.min(text.len()));
        self.content = text.into();
        self.selected_range = at..at;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(Edited);
        cx.notify();
    }

    /// Deshace o rehace un paso desde fuera del campo (sin que tenga el foco).
    pub fn step_back(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if forward {
            self.redo(&Redo, window, cx);
        } else {
            self.undo(&Undo, window, cx);
        }
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(revision) = self.redo.pop() {
            let current = self.restore(revision, window, cx);
            self.undo.push(current);
        }
    }

    fn bold(&mut self, _: &Bold, window: &mut Window, cx: &mut Context<Self>) {
        self.format(visual::Mark::Bold, window, cx);
    }

    fn italic(&mut self, _: &Italic, window: &mut Window, cx: &mut Context<Self>) {
        self.format(visual::Mark::Italic, window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() && self.body.is_some() {
            self.erase(false, window, cx);
            return;
        }
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() && self.body.is_some() {
            self.erase(true, window, cx);
            return;
        }
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Un clic suelta la vista previa de enlace: o se abre la nota o se sigue escribiendo.
        if let Some(body) = self.body.as_mut()
            && body.peek.take().is_some()
        {
            cx.notify();
        }
        if self.body.is_some() && event.modifiers.secondary(cx) {
            let at = self.index_for_mouse_position(event.position);
            if let Some(target) = self.note_at(at) {
                cx.emit(NoteLink { target, open: true });
                return;
            }
            if let Some(url) = self.link_at(at) {
                cx.emit(WebLink(url));
                return;
            }
            if let Some(file) = self.file_at(at) {
                cx.emit(FileLink(file));
                return;
            }
            if let Some(range) = self.footnote_jump(at) {
                self.highlight_fragment(range, window, cx);
                return;
            }
        }
        if self.body.is_some() && event.click_count == 1 && !event.modifiers.shift {
            // Pulsar el número de una nota al pie lleva a la nota, y una etiqueta, a buscarla.
            let at = self.index_for_mouse_position(event.position);
            if let Some(range) = self.tag_at(at) {
                cx.emit(TagClick(
                    self.content[range.start + 1..range.end].to_owned(),
                ));
                return;
            }
            if self.footnote_at(at).is_some()
                && let Some(range) = self.footnote_jump(at)
            {
                window.focus(&self.focus_handle, cx);
                self.highlight_fragment(range, window, cx);
                return;
            }
        }
        window.focus(&self.focus_handle, cx);
        window.request_virtual_keyboard();
        self.close_menus(cx);
        if self.body.is_some() && self.click_below(event.position, window, cx) {
            return;
        }
        if event.click_count > 1 {
            let at = self.index_for_mouse_position(event.position);
            self.move_to(at, window, cx);
            let range = if event.click_count == 2 {
                use unicode_segmentation::UnicodeSegmentation;
                self.content
                    .split_word_bound_indices()
                    .map(|(i, part)| i..i + part.len())
                    .find(|range| at < range.end)
                    .unwrap_or(at..at)
            } else {
                self.line_bounds()
            };
            self.move_to(range.start, window, cx);
            self.select_to(range.end, window, cx);
            return;
        }
        self.is_selecting = true;

        if event.modifiers.shift {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        } else {
            self.move_to(
                self.settled(self.index_for_mouse_position(event.position)),
                window,
                cx,
            )
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.is_selecting) && self.body.is_some() {
            // Al soltar aparece la barra de formato.
            cx.notify();
        }
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        } else if self.body.is_some() {
            let at = self.index_for_mouse_position(event.position);
            let note = self.footnote_at(at);
            let tag = self.tag_at(at).is_some();
            let link = self.wiki_at(at);
            let body = self.body.as_mut().unwrap();
            let start = note.map(|range| range.start);
            if body.hovered_note != start || body.hovered_tag != tag {
                body.hovered_note = start;
                body.hovered_tag = tag;
                cx.notify();
            }
            let held = event.modifiers.secondary(cx);
            self.hover_link(link, held, cx);
        }
    }

    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        // Sin texto, lo copiado puede ser una captura, una imagen o archivos: los guarda quien
        // sabe en qué carpeta está la hoja. Con texto manda el texto, como en una hoja de cálculo.
        if self.body.is_some() && item.text().is_none_or(|text| text.trim().is_empty()) {
            let mut files = Vec::new();
            for entry in item.into_entries() {
                match entry {
                    ClipboardEntry::Image(image) if files.is_empty() => {
                        cx.emit(PasteMedia::Image(image));
                        return;
                    }
                    ClipboardEntry::ExternalPaths(paths) => files.extend(paths.paths().to_vec()),
                    _ => {}
                }
            }
            if !files.is_empty() {
                cx.emit(PasteMedia::Files(files));
            }
        } else if let Some(text) = item.text() {
            let text = if self.body.is_some() {
                return self.paste_blocks(text, window, cx);
            } else {
                text.replace("\n", " ")
            };
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    /// Pone el espacio que le falta a una viñeta recién empezada («-») y devuelve dónde se
    /// escribe entonces.
    fn after_bullet(&mut self, range: Range<usize>, typed: &str) -> Range<usize> {
        if self.body.is_none()
            || self.marked_range.is_some()
            || !range.is_empty()
            || !typing::wants_space(&self.content, &self.list(), range.start, typed)
        {
            return range;
        }
        self.splice(&range, " ");
        range.start + 1..range.start + 1
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.selected_source()));
        }
    }
    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.selected_source()));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    /// Lo seleccionado, en bytes del texto.
    pub fn selection(&self) -> Range<usize> {
        self.selected_range.clone()
    }

    pub(crate) fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        if let Some(body) = &mut self.body {
            body.reveal = true;
            body.pending.clear();
            body.carry = None;
            body.soft = None;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if let Some(body) = &self.body {
            return self
                .content
                .floor_char_boundary(body.index(position).min(self.content.len()));
        }
        if self.content.is_empty() {
            return 0;
        }

        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        line.closest_index_for_x(position.x - bounds.left())
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        if let Some(body) = &mut self.body {
            body.reveal = true;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;

        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }

        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;

        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }

        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn splice(&mut self, range: &Range<usize>, text: &str) {
        let mut next = String::with_capacity(self.content.len() - range.len() + text.len());
        next.push_str(&self.content[..range.start]);
        next.push_str(text);
        next.push_str(&self.content[range.end..]);
        self.content = next.into();
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        unicode_segmentation::GraphemeCursor::new(offset, self.content.len(), true)
            .prev_boundary(&self.content, 0)
            .ok()
            .flatten()
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        unicode_segmentation::GraphemeCursor::new(offset, self.content.len(), true)
            .next_boundary(&self.content, 0)
            .ok()
            .flatten()
            .unwrap_or(self.content.len())
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        if let Some(body) = &mut self.body {
            body.reveal = true;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        if let Some(body) = &mut self.body {
            body.reveal = true;
        }
        cx.emit(Edited);
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        if range.is_empty() && new_text.is_empty() {
            return;
        }
        // La composición con teclas muertas ya guardó el estado al empezar.
        let typing = range.is_empty() && new_text.chars().count() == 1 && new_text != "\n";
        if self.marked_range.is_none() {
            self.snapshot(typing);
        }
        let range = self.after_bullet(range, new_text);
        let end = if self.body.is_some() && self.marked_range.is_none() {
            self.write(&range, new_text)
        } else {
            self.splice(&range, new_text);
            range.start + new_text.len()
        };
        self.selected_range = end..end;
        if typing && self.marked_range.is_none() {
            self.autoformat(new_text);
        }
        self.typed = typing.then(|| (self.selected_range.end, Instant::now()));
        self.selection_reversed = false;
        self.marked_range.take();
        if let Some(body) = &mut self.body {
            body.reveal = true;
        }
        cx.emit(Edited);
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        if self.marked_range.is_none() {
            self.snapshot(true);
        }
        let range = self.after_bullet(range, new_text);
        let range = if self.body.is_some() && self.marked_range.is_none() {
            // Al empezar a componer se respeta la estructura; después solo cambia lo compuesto.
            let end = self.write(&range, new_text);
            end - new_text.len()..end
        } else {
            self.splice(&range, new_text);
            range
        };
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;

        if let Some(body) = &mut self.body {
            body.reveal = true;
        }
        cx.emit(Edited);
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if let Some(body) = &self.body {
            let pos = body.position(self.offset_from_utf16(range_utf16.start))?;
            return Some(Bounds::new(pos, size(px(2.), px(26.))));
        }
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.content {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        Some(Bounds::from_corners(
            point(
                bounds.left() + last_layout.x_for_index(range.start),
                bounds.top(),
            ),
            point(
                bounds.left() + last_layout.x_for_index(range.end),
                bounds.bottom(),
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        if self.body.is_some() {
            return Some(self.offset_to_utf16(self.index_for_mouse_position(point)));
        }
        let line_point = self.last_bounds?.localize(&point)?;
        let last_layout = self.last_layout.as_ref()?;

        if last_layout.text != self.content {
            return None;
        }
        let utf8_index = last_layout.closest_index_for_x(line_point.x);
        Some(self.offset_to_utf16(utf8_index))
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
    shift: Pixels,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.content.clone();
        let selected_range = input.selected_range.clone();
        let cursor = input.cursor_offset();
        let style = window.text_style();
        let t = theme::of(cx);

        let (display_text, text_color) = if content.is_empty() {
            (input.placeholder.clone(), t.faint)
        } else {
            (content, style.color)
        };

        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked_range) = input.marked_range.as_ref() {
            vec![
                TextRun {
                    len: marked_range.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked_range.end - marked_range.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: display_text.len() - marked_range.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else {
            vec![run]
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(display_text, font_size, &runs, None);

        let cursor_pos = line.x_for_index(cursor);
        // Un texto más largo que el campo se desplaza para que el cursor se vea.
        let shift = (cursor_pos + px(4.) - bounds.size.width).max(px(0.));
        let bounds = Bounds::new(point(bounds.left() - shift, bounds.top()), bounds.size);
        let (selection, cursor) = if selected_range.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left() + cursor_pos, bounds.top()),
                        size(px(2.), bounds.bottom() - bounds.top()),
                    ),
                    t.accent,
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(
                            bounds.left() + line.x_for_index(selected_range.start),
                            bounds.top(),
                        ),
                        point(
                            bounds.left() + line.x_for_index(selected_range.end),
                            bounds.bottom(),
                        ),
                    ),
                    t.selection,
                )),
                None,
            )
        };
        PrepaintState {
            line: Some(line),
            cursor,
            selection,
            shift,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let bounds = Bounds::new(
            point(bounds.left() - prepaint.shift, bounds.top()),
            bounds.size,
        );
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection)
        }
        let line = prepaint.line.take().unwrap();
        line.paint(
            bounds.origin,
            window.line_height(),
            gpui::TextAlign::Left,
            None,
            window,
            cx,
        )
        .unwrap();

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        self.input.update(cx, |input, _cx| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.claim.follow(&self.focus_handle, _window, cx);
        let t = theme::of(cx);
        let field = div()
            .id("text-input")
            .role(if self.body.is_some() {
                gpui::Role::MultilineTextInput
            } else {
                gpui::Role::TextInput
            })
            .aria_label(self.placeholder.clone())
            .aria_value(self.content.clone())
            .flex()
            .key_context("TextInput")
            .track_focus(&self.focus_handle(cx))
            // Sobre el número de una nota al pie, la mano: se pulsa para ir a la nota.
            .cursor(
                if self
                    .body
                    .as_ref()
                    .is_some_and(|body| body.hovered_note.is_some() || body.hovered_tag)
                {
                    CursorStyle::PointingHand
                } else {
                    CursorStyle::IBeam
                },
            )
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::show_character_palette))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::bold))
            .on_action(cx.listener(Self::italic))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::top))
            .on_action(cx.listener(Self::bottom))
            .on_action(cx.listener(Self::select_top))
            .on_action(cx.listener(Self::select_bottom))
            .on_action(cx.listener(Self::delete_word))
            .on_action(cx.listener(Self::delete_line))
            .on_action(cx.listener(Self::on_strike))
            .on_action(cx.listener(Self::on_code))
            .on_action(cx.listener(Self::on_link))
            .on_action(cx.listener(Self::on_duplicate))
            .on_action(cx.listener(Self::on_move_up))
            .on_action(cx.listener(Self::on_move_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_modifiers_changed(cx.listener(
                |input, event: &gpui::ModifiersChangedEvent, _, cx| {
                    // Con el puntero ya sobre un enlace, pulsar ⌘/Ctrl abre su vista previa.
                    let link = input
                        .body
                        .as_ref()
                        .and_then(|b| b.peek.as_ref())
                        .map(|p| (p.start(), p.target().to_owned()));
                    if link.is_some() {
                        let held = event.modifiers.secondary(cx);
                        input.hover_link(link, held, cx);
                    }
                },
            ));
        if self.body.is_some() {
            return field
                .w_full()
                .min_h(px(260.))
                .on_key_down(cx.listener(Self::body_key))
                .on_drop(cx.listener(Self::drop_block))
                .child(self.render_body(_window, cx));
        }
        if self.bare {
            return field
                .w_full()
                .overflow_hidden()
                .when(!self.large, |d| d.line_height(px(26.)))
                .child(TextElement { input: cx.entity() });
        }
        let ring = t.accent;
        field
            .tab_index(0)
            .rounded(t.round(8.))
            .bg(t.canvas)
            .border_1()
            .border_color(t.line_strong)
            .focus(move |style| style.border_color(ring))
            .line_height(px(24.))
            .text_size(px(14.))
            .child(
                div()
                    .h(px(34.))
                    .w_full()
                    .py(px(5.))
                    .px(px(10.))
                    .text_color(t.text)
                    .overflow_hidden()
                    .child(TextElement { input: cx.entity() }),
            )
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// «secondary» es ⌘ en macOS y Ctrl en el resto.
pub fn shortcut(key: &str) -> &'static str {
    let secondary = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    // GPUI pide `'static`; se llama una vez por atajo, al arrancar.
    key.replace("secondary", secondary).leak()
}

pub fn bind(cx: &mut App) {
    cx.bind_keys(bindings());
}

fn bindings() -> Vec<KeyBinding> {
    let mut all = Vec::new();
    macro_rules! keys {
        ($($key:literal => $action:expr),* $(,)?) => {
            all.extend([$(KeyBinding::new(shortcut($key), $action, Some("TextInput"))),*])
        };
    }
    keys! {
        "backspace" => Backspace, "shift-backspace" => Backspace, "delete" => Delete,
        "left" => Left, "right" => Right,
        "shift-left" => SelectLeft, "shift-right" => SelectRight,
        "home" => Home, "end" => End,
        "shift-home" => SelectHome, "shift-end" => SelectEnd,
        "ctrl-cmd-space" => ShowCharacterPalette,
        "secondary-a" => SelectAll, "secondary-v" => Paste,
        "secondary-c" => Copy, "secondary-x" => Cut,
        "secondary-z" => Undo, "secondary-shift-z" => Redo,
        "secondary-b" => Bold, "secondary-i" => Italic,
        "secondary-shift-s" => Strike, "secondary-e" => InlineCode,
        "secondary-shift-k" => AddLink, "secondary-d" => Duplicate,
        "alt-shift-up" => MoveUp, "alt-shift-down" => MoveDown,
    }
    if cfg!(target_os = "macos") {
        keys! {
            "alt-left" => WordLeft, "alt-right" => WordRight,
            "alt-shift-left" => SelectWordLeft, "alt-shift-right" => SelectWordRight,
            "cmd-left" => Home, "cmd-right" => End,
            "cmd-shift-left" => SelectHome, "cmd-shift-right" => SelectEnd,
            "cmd-up" => Top, "cmd-down" => Bottom,
            "cmd-shift-up" => SelectTop, "cmd-shift-down" => SelectBottom,
            "alt-backspace" => DeleteWord, "cmd-backspace" => DeleteLine,
        }
    } else {
        keys! {
            "ctrl-left" => WordLeft, "ctrl-right" => WordRight,
            "ctrl-shift-left" => SelectWordLeft, "ctrl-shift-right" => SelectWordRight,
            "ctrl-home" => Top, "ctrl-end" => Bottom,
            "ctrl-shift-home" => SelectTop, "ctrl-shift-end" => SelectBottom,
            "ctrl-backspace" => DeleteWord, "ctrl-y" => Redo,
        }
    }
    all
}

pub fn menu() -> Vec<gpui::MenuItem> {
    use gpui::{MenuItem, OsAction};
    vec![
        MenuItem::os_action("Deshacer", Undo, OsAction::Undo),
        MenuItem::os_action("Rehacer", Redo, OsAction::Redo),
        MenuItem::separator(),
        MenuItem::os_action("Cortar", Cut, OsAction::Cut),
        MenuItem::os_action("Copiar", Copy, OsAction::Copy),
        MenuItem::os_action("Pegar", Paste, OsAction::Paste),
        MenuItem::os_action("Seleccionar todo", SelectAll, OsAction::SelectAll),
        MenuItem::separator(),
        MenuItem::action("Negrita", Bold),
        MenuItem::action("Cursiva", Italic),
        MenuItem::action("Tachado", Strike),
        MenuItem::action("Código", InlineCode),
        MenuItem::action("Enlace", AddLink),
        MenuItem::separator(),
        MenuItem::action("Duplicar bloque", Duplicate),
        MenuItem::action("Subir bloque", MoveUp),
        MenuItem::action("Bajar bloque", MoveDown),
    ]
}

/// Ajuste: las notas se abren en Markdown puro en vez de en el editor por bloques.
pub const RAW: &str = "raw_markdown";

pub fn raw_default() -> bool {
    crate::storage::setting(RAW)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub fn set_raw_default(on: bool, cx: &mut gpui::App) {
    crate::storage::remember(cx, RAW, on.into());
    cx.refresh_windows();
}

/// Si al pasar a Markdown puro se abre sola la vista previa, o solo con su botón.
pub const PREVIEW: &str = "raw_preview";

pub fn preview_default() -> bool {
    crate::storage::setting(PREVIEW)
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

pub fn set_preview_default(on: bool, cx: &mut gpui::App) {
    crate::storage::remember(cx, PREVIEW, on.into());
    cx.refresh_windows();
}

/// La vista previa de un `[[enlace]]` sale solo con ⌘/Ctrl pulsado, en vez de tras una pausa.
pub const PEEK_KEY: &str = "link_peek_with_key";

pub fn peek_with_key() -> bool {
    crate::storage::setting(PEEK_KEY)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub fn set_peek_with_key(on: bool, cx: &mut gpui::App) {
    crate::storage::remember(cx, PEEK_KEY, on.into());
    cx.refresh_windows();
}

pub fn new(cx: &mut Context<TextInput>) -> TextInput {
    with_name(cx, String::new())
}

pub fn with_name(cx: &mut Context<TextInput>, name: String) -> TextInput {
    TextInput {
        selected_range: 0..name.len(),
        focus_handle: cx.focus_handle(),
        content: name.into(),
        placeholder: "Nombre de la rama".into(),
        typewriter: false,

        selection_reversed: false,
        marked_range: None,
        last_layout: None,
        last_bounds: None,
        body: None,
        is_selecting: false,
        undo: vec![],
        redo: vec![],
        typed: None,
        bare: false,
        large: false,
        claim: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::{bindings, word_boundary};

    // Un atajo mal escrito solo falla al arrancar.
    #[test]
    fn every_shortcut_parses() {
        let shortcuts = bindings();
        let platform_specific = if cfg!(target_os = "macos") { 14 } else { 10 };
        assert_eq!(shortcuts.len(), 26 + platform_specific);
        assert!(shortcuts.iter().all(|b| !b.keystrokes().is_empty()));
    }

    #[test]
    fn words_skip_spaces_and_punctuation() {
        let text = "Día uno, «dos»";
        assert_eq!(word_boundary(text, 0, true), "Día".len());
        assert_eq!(word_boundary(text, "Día".len(), true), "Día uno".len());
        assert_eq!(
            word_boundary(text, text.len(), false),
            text.find("dos").unwrap()
        );
        assert_eq!(word_boundary(text, "Día ".len(), false), 0);
        assert_eq!(word_boundary(text, text.len(), true), text.len());
    }
}
