//! Moverse por la app solo con el teclado. F6 (y Mayús+F6) pasa entre el árbol de notas, las
//! pestañas, las propiedades y la nota, y ⌘/Ctrl+0 va directo al árbol. En el árbol, las flechas eligen, abren
//! y pliegan; en las pestañas, cambian de una a otra. Tab recorre los botones y Mayús+F10 abre
//! el menú de la fila elegida, que se recorre con las flechas. En la vista avanzada, el árbol
//! no se ve: el mismo F6 y ⌘/Ctrl+0 llevan a la lista de hojas, que se recorre igual.
use super::*;
use std::time::{Duration, Instant};

/// Alto de una fila del árbol, para mantener a la vista la que se elige.
const ROW: f32 = 31.;
/// Letras escritas con menos pausa que esto se juntan para saltar a una fila por su nombre.
const TYPED: Duration = Duration::from_millis(900);

/// La parte de la ventana que manejan las flechas, cuando no es la nota.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum Region {
    #[default]
    None,
    Tree,
    /// La lista de hojas de la vista avanzada.
    List,
    Tabs,
}

#[derive(Default)]
pub(super) struct Keys {
    pub region: Region,
    /// La fila del árbol elegida con el teclado.
    pub cursor: Option<PathBuf>,
    /// La región tenía el foco en el último cuadro: se pinta marcada.
    pub lit: Region,
    pub scroll: ScrollHandle,
    /// El punto de entrada de los menús que se recorren con las flechas. Hay uno solo
    /// abierto a la vez; se crea en el primer cuadro.
    pub menu: Option<FocusHandle>,
    /// El de las propiedades de la nota activa: F6 llega a ellas entre las pestañas y la nota.
    pub props: Option<FocusHandle>,
    /// Letras escritas seguidas para saltar a una fila por su nombre, y cuándo llegó la última.
    typed: (String, Option<Instant>),
}

/// Una fila visible del árbol.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub path: PathBuf,
    pub folder: bool,
    pub parent: Option<PathBuf>,
}

/// Las filas que se ven, en orden: las de cada carpeta abierta, bajo ella.
pub(super) fn rows<'a>(
    entries: &'a [Entry],
    open: &dyn Fn(&Path) -> Option<&'a [Entry]>,
    parent: Option<&Path>,
    out: &mut Vec<Row>,
) {
    for entry in entries {
        out.push(Row {
            path: entry.path.clone(),
            folder: entry.folder,
            parent: parent.map(Path::to_owned),
        });
        if entry.folder
            && let Some(children) = open(&entry.path)
        {
            rows(children, open, Some(&entry.path), out);
        }
    }
}

/// A dónde lleva una tecla de movimiento desde `at` en una lista de `count` filas.
pub(super) fn step(key: &str, at: usize, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match key {
        "down" => (at + 1).min(last),
        "up" => at.saturating_sub(1),
        "home" => 0,
        "end" => last,
        "pagedown" => (at + 10).min(last),
        "pageup" => at.saturating_sub(10),
        _ => return None,
    })
}

/// La siguiente fila, desde la de después de `at` y dando la vuelta, cuyo nombre empieza
/// por `typed` (sin tildes ni mayúsculas).
pub(super) fn find_typed(names: &[String], at: usize, typed: &str, again: bool) -> Option<usize> {
    let typed: String = typed.chars().map(palette::fold).collect();
    let count = names.len();
    // Con una sola letra repetida se pasa a la siguiente; con varias, se sigue en la misma.
    let start = if again { at + 1 } else { at };
    (0..count).map(|i| (start + i) % count).find(|&i| {
        names[i]
            .chars()
            .map(palette::fold)
            .collect::<String>()
            .starts_with(&typed)
    })
}

impl Workspace {
    fn visible_rows(&self) -> Vec<Row> {
        let open = |path: &Path| match self.branches.get(path) {
            Some(Branch::Open(children)) if !self.closing(path) => Some(children.as_slice()),
            _ => None,
        };
        let mut out = Vec::new();
        rows(&self.entries, &open, None, &mut out);
        out
    }

    /// Marca la región que tiene el foco, para pintarla. Se llama en cada cuadro.
    pub(super) fn light_region(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.keys.menu.is_none() {
            self.keys.menu = Some(cx.focus_handle());
            self.keys.props = Some(cx.focus_handle());
        }
        self.keys.lit = if self.focus.is_focused(window) {
            self.keys.region
        } else {
            Region::None
        };
    }

    /// Lleva el teclado al árbol de notas, a la nota abierta o a la primera fila.
    pub(super) fn focus_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.collapsed {
            self.run(palette::Command::Sidebar, window, cx);
        }
        if theme::advanced(cx) {
            self.focus_list(window, cx);
            return;
        }
        let rows = self.visible_rows();
        let active = self.panes.current().shown().map(Path::to_owned);
        let keep = self
            .keys
            .cursor
            .clone()
            .filter(|cursor| rows.iter().any(|row| &row.path == cursor));
        self.keys.cursor = keep
            .or(active.filter(|path| rows.iter().any(|row| &row.path == path)))
            .or_else(|| rows.first().map(|row| row.path.clone()));
        self.keys.region = Region::Tree;
        window.focus(&self.focus, cx);
        self.reveal_cursor(&rows);
        cx.notify();
    }

    /// Lleva el teclado a la lista de hojas de la vista avanzada: a la abierta, si está, o a la
    /// primera.
    fn focus_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.listed_rows();
        let active = self.panes.current().shown().map(Path::to_owned);
        let keep = self
            .keys
            .cursor
            .clone()
            .filter(|cursor| rows.iter().any(|(path, _)| path == cursor));
        self.keys.cursor = keep
            .or(active.filter(|path| rows.iter().any(|(row, _)| row == path)))
            .or_else(|| rows.first().map(|(path, _)| path.clone()));
        self.keys.region = Region::List;
        window.focus(&self.focus, cx);
        self.reveal_listed(&rows);
        cx.notify();
    }

    fn reveal_listed(&self, rows: &[(PathBuf, bool)]) {
        if let Some(at) = self
            .keys
            .cursor
            .as_ref()
            .and_then(|cursor| rows.iter().position(|(path, _)| path == cursor))
        {
            self.advanced.reveal(at);
        }
    }

    fn list_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let rows = self.listed_rows();
        if rows.is_empty() {
            return false;
        }
        let at = self
            .keys
            .cursor
            .as_ref()
            .and_then(|cursor| rows.iter().position(|(path, _)| path == cursor))
            .unwrap_or(0);
        let (path, folder) = rows[at].clone();
        let command = key.modifiers.secondary(cx);
        let mut go = |view: &mut Self, to: usize| {
            view.keys.cursor = Some(rows[to].0.clone());
            view.reveal_listed(&rows);
            cx.notify();
        };
        match key.key.as_str() {
            name if !command && step(name, at, rows.len()).is_some() => {
                go(self, step(name, at, rows.len()).unwrap_or(at));
            }
            // Las de otra rama solo se abren: lo demás se hace desde la suya.
            "f2" | "delete" | "backspace" | "f10" | "menu" | "contextmenu" | "apps"
                if !self.listed_here(&path) =>
            {
                self.announce("Esa hoja es de otra rama: ábrela antes.", cx);
            }
            "right" | "left" if folder => {
                let open = self.advanced.unfolded(&path);
                if open != (key.key == "right") {
                    self.fold_group(&path, cx);
                }
            }
            "enter" | "space" if folder => self.fold_group(&path, cx),
            "enter" if command && self.listed_here(&path) => self.open_in_tab(path, window, cx),
            "enter" | "right" => {
                self.keys.region = Region::None;
                self.open_listed(path, window, cx);
                self.focus_editor(window, cx);
            }
            // Espacio abre la hoja sin dejar la lista, para ir mirando.
            "space" => {
                self.open_listed(path, window, cx);
                window.focus(&self.focus, cx);
            }
            "f2" => self.rename_entry(path, folder, window, cx),
            "delete" => self.trash_entry(path, folder, window, cx),
            "backspace" if command => self.trash_entry(path, folder, window, cx),
            "f10" if key.modifiers.shift => self.list_menu(path, folder, at, window, cx),
            "menu" | "contextmenu" | "apps" => self.list_menu(path, folder, at, window, cx),
            typed
                if !command
                    && !key.modifiers.control
                    && typed.chars().count() == 1
                    && key.key_char.is_some() =>
            {
                let names: Vec<String> = (rows.iter())
                    .map(|(path, folder)| match folder {
                        true => label(path),
                        false => self.shown_name(path),
                    })
                    .collect();
                if let Some(to) = self.typed_jump(typed, &names, at) {
                    go(self, to);
                }
            }
            _ => return false,
        }
        true
    }

    /// Las letras escritas seguidas saltan a la fila cuyo nombre empieza por ellas.
    fn typed_jump(&mut self, typed: &str, names: &[String], at: usize) -> Option<usize> {
        let now = Instant::now();
        let fresh = self.keys.typed.1.is_none_or(|last| now - last > TYPED);
        if fresh {
            self.keys.typed.0.clear();
        }
        let again = self.keys.typed.0 == typed || self.keys.typed.0.is_empty();
        self.keys.typed.0.push_str(typed);
        self.keys.typed.1 = Some(now);
        // «aa» sigue pasando por las que empiezan por «a».
        let wanted = if self.keys.typed.0.chars().all(|c| typed.starts_with(c)) {
            typed.to_owned()
        } else {
            self.keys.typed.0.clone()
        };
        find_typed(names, at, &wanted, again)
    }

    /// Mayús+F10 en la lista: el menú de la hoja elegida, junto a ella.
    fn list_menu(
        &mut self,
        path: PathBuf,
        folder: bool,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pos = self.advanced.row_point(at);
        self.show_context(path, folder, pos, window, cx);
        window.focus(&self.focus, cx);
    }

    fn focus_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keys.region = Region::Tabs;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn leave_region(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keys.region = Region::None;
        self.focus_editor(window, cx);
        cx.notify();
    }

    /// Lleva el teclado a las propiedades de la nota: ahí las flechas pasan de una a otra e
    /// Intro la edita. Devuelve si había alguna.
    fn focus_props(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(props) = self.keys.props.clone() else {
            return false;
        };
        self.keys.region = Region::None;
        window.focus(&props, cx);
        window.focus_next(cx);
        cx.notify();
        props.contains_focused(window, cx) && !props.is_focused(window)
    }

    /// F6 hacia delante y Mayús+F6 hacia atrás: árbol, pestañas, propiedades y nota.
    fn cycle_region(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let props = self.keys.props.as_ref();
        let in_props = props.is_some_and(|p| p.contains_focused(window, cx));
        let tabs = self.focus.is_focused(window) && self.keys.region == Region::Tabs;
        let note = !in_props && !self.focus.is_focused(window);
        // Una nota sin propiedades a la vista se salta esta parada.
        if (tabs && !back || note && back) && self.focus_props(window, cx) {
            return;
        }
        if in_props && back {
            self.focus_tabs(window, cx);
            return;
        }
        if in_props || tabs && !back {
            self.leave_region(window, cx);
            return;
        }
        if note && back {
            self.focus_tabs(window, cx);
            return;
        }
        let here = if self.focus.is_focused(window) {
            self.keys.region
        } else {
            Region::None
        };
        let side = if theme::advanced(cx) {
            Region::List
        } else {
            Region::Tree
        };
        let order = [side, Region::Tabs, Region::None];
        let at = order.iter().position(|r| *r == here).unwrap_or(2);
        let next = order[(at + if back { 2 } else { 1 }) % 3];
        match next {
            Region::Tree | Region::List => self.focus_tree(window, cx),
            Region::Tabs => self.focus_tabs(window, cx),
            Region::None => self.leave_region(window, cx),
        }
    }

    /// Las teclas de moverse por la ventana. Devuelve si la tecla se usó.
    pub(super) fn keyboard_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.search_key(key, window, cx) {
            return true;
        }
        let command = key.modifiers.secondary(cx);
        if key.key == "f6" && !command && !key.modifiers.alt && !self.blocked() {
            self.cycle_region(key.modifiers.shift, window, cx);
            return true;
        }
        if key.key == "0" && command && !key.modifiers.shift && !self.blocked() {
            self.focus_tree(window, cx);
            return true;
        }
        // En las propiedades, las flechas pasan de una a otra; Escape vuelve a la nota.
        if self.editing.prop.is_none()
            && let Some(props) = self.keys.props.clone()
            && props.contains_focused(window, cx)
        {
            match key.key.as_str() {
                "down" | "up" => ui::walk(&props, key.key == "down", window, cx),
                "escape" => self.leave_region(window, cx),
                _ => return false,
            }
            return true;
        }
        // Con un menú abierto, las flechas pasan por sus opciones; Intro pulsa la elegida.
        if (self.explorer.context.is_some()
            || self.explorer.vaults.is_some()
            || self.menu.is_some()
            || self.tab_menu.is_some())
            && matches!(key.key.as_str(), "down" | "up")
        {
            // Desde fuera del menú, la primera flecha entra en su primera opción.
            if let Some(menu) = self.keys.menu.clone() {
                ui::walk(&menu, key.key == "down", window, cx);
            }
            return true;
        }
        if self.keys.region == Region::None || self.blocked() {
            return false;
        }
        if !self.focus.is_focused(window) {
            self.keys.region = Region::None;
            return false;
        }
        if key.key == "escape" {
            self.leave_region(window, cx);
            return true;
        }
        match self.keys.region {
            Region::Tree => self.tree_key(key, window, cx),
            Region::List => self.list_key(key, window, cx),
            Region::Tabs => self.tabs_key(key, window, cx),
            Region::None => false,
        }
    }

    fn tree_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let rows = self.visible_rows();
        if rows.is_empty() {
            return false;
        }
        let at = self
            .keys
            .cursor
            .as_ref()
            .and_then(|cursor| rows.iter().position(|row| &row.path == cursor))
            .unwrap_or(0);
        let row = rows[at].clone();
        let command = key.modifiers.secondary(cx);
        let open = matches!(self.branches.get(&row.path), Some(Branch::Open(_)))
            && !self.closing(&row.path);
        let mut go = |view: &mut Self, to: usize| {
            view.keys.cursor = Some(rows[to].path.clone());
            view.reveal_cursor(&rows);
            cx.notify();
        };
        match key.key.as_str() {
            name if !command && step(name, at, rows.len()).is_some() => {
                go(self, step(name, at, rows.len()).unwrap_or(at));
            }
            "right" if row.folder && !open => self.toggle(row.path, cx),
            "right" if row.folder => {
                if rows
                    .get(at + 1)
                    .is_some_and(|next| next.parent == Some(row.path.clone()))
                {
                    go(self, at + 1);
                }
            }
            "left" if row.folder && open => self.toggle(row.path, cx),
            "left" => {
                if let Some(parent) = rows
                    .iter()
                    .position(|r| Some(&r.path) == row.parent.as_ref())
                {
                    go(self, parent);
                }
            }
            "enter" | "space" if row.folder => self.toggle(row.path, cx),
            "enter" if command => self.open_in_tab(row.path, window, cx),
            "enter" => {
                self.keys.region = Region::None;
                self.clear_selection(cx);
                self.navigate(Navigation::Open(row.path), window, cx);
                self.focus_editor(window, cx);
            }
            // Espacio abre la nota sin dejar el árbol, para ir mirando.
            "space" => {
                self.navigate(Navigation::Open(row.path), window, cx);
                window.focus(&self.focus, cx);
            }
            "f2" => self.rename_entry(row.path, row.folder, window, cx),
            "delete" => self.trash_entry(row.path, row.folder, window, cx),
            "backspace" if command => self.trash_entry(row.path, row.folder, window, cx),
            "f10" if key.modifiers.shift => self.row_menu(&row, at, window, cx),
            "menu" | "contextmenu" | "apps" => self.row_menu(&row, at, window, cx),
            typed
                if !command
                    && !key.modifiers.control
                    && typed.chars().count() == 1
                    && key.key_char.is_some() =>
            {
                let names: Vec<String> = rows
                    .iter()
                    .map(|row| {
                        if row.folder {
                            label(&row.path)
                        } else {
                            self.shown_name(&row.path)
                        }
                    })
                    .collect();
                if let Some(to) = self.typed_jump(typed, &names, at) {
                    go(self, to);
                }
            }
            _ => return false,
        }
        true
    }

    /// Mayús+F10: el menú de la fila elegida, junto a ella.
    fn row_menu(&mut self, row: &Row, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let top = self.keys.scroll.bounds().top() + self.keys.scroll.offset().y;
        let pos = point(px(48.), top + px(at as f32 * ROW + ROW));
        self.show_context(row.path.clone(), row.folder, pos, window, cx);
        // La primera flecha abajo entra en el menú.
        window.focus(&self.focus, cx);
    }

    fn reveal_cursor(&self, rows: &[Row]) {
        let Some(at) = self
            .keys
            .cursor
            .as_ref()
            .and_then(|cursor| rows.iter().position(|row| &row.path == cursor))
        else {
            return;
        };
        let scroll = &self.keys.scroll;
        let view = f32::from(scroll.bounds().size.height);
        if view <= 0. {
            return;
        }
        let top = at as f32 * ROW;
        let shown = -f32::from(scroll.offset().y);
        let y = if top < shown {
            top
        } else if top + ROW > shown + view {
            top + ROW - view
        } else {
            return;
        };
        scroll.set_offset(point(scroll.offset().x, px(-y.max(0.))));
    }

    fn tabs_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let pane = &self.panes.items[&self.panes.active];
        let (count, current) = (pane.tabs.len(), pane.current);
        match key.key.as_str() {
            "right" => self.show_tab((current + 1) % count, window, cx),
            "left" => self.show_tab((current + count - 1) % count, window, cx),
            "home" => self.show_tab(0, window, cx),
            "end" => self.show_tab(count - 1, window, cx),
            "enter" | "down" => {
                self.leave_region(window, cx);
                return true;
            }
            "delete" => {
                let pane = self.panes.active;
                self.navigate(Navigation::Close(pane, current), window, cx);
            }
            _ => return false,
        }
        // `show_tab` lleva el foco a la nota: las flechas siguen en las pestañas.
        if self.keys.region == Region::Tabs {
            window.focus(&self.focus, cx);
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    // Sin `super::*`: traería el `test` de GPUI en lugar del de siempre.
    use super::{Entry, find_typed, rows, step};
    use std::path::{Path, PathBuf};

    fn entry(path: &str, folder: bool) -> Entry {
        Entry {
            path: PathBuf::from(path),
            folder,
            icon: None,
        }
    }

    #[test]
    fn rows_follow_open_folders_in_order() {
        let entries = vec![entry("/v/A", true), entry("/v/b.md", false)];
        let children = vec![entry("/v/A/c.md", false), entry("/v/A/D", true)];
        let open = |path: &Path| (path == Path::new("/v/A")).then_some(children.as_slice());
        let mut out = Vec::new();
        rows(&entries, &open, None, &mut out);
        let paths: Vec<_> = out.iter().map(|r| r.path.to_str().unwrap()).collect();
        assert_eq!(paths, ["/v/A", "/v/A/c.md", "/v/A/D", "/v/b.md"]);
        assert_eq!(out[1].parent.as_deref(), Some(Path::new("/v/A")));
        assert_eq!(out[3].parent, None);
    }

    #[test]
    fn steps_stay_inside_the_list() {
        assert_eq!(step("down", 2, 3), Some(2));
        assert_eq!(step("up", 0, 3), Some(0));
        assert_eq!(step("end", 0, 3), Some(2));
        assert_eq!(step("pagedown", 1, 30), Some(11));
        assert_eq!(step("pageup", 4, 30), Some(0));
        assert_eq!(step("down", 0, 0), None);
        assert_eq!(step("left", 0, 3), None);
    }

    #[test]
    fn typing_jumps_to_names_without_accents() {
        let names: Vec<String> = ["Árbol", "casa", "Avión", "ñu", "Ácido"]
            .map(String::from)
            .into();
        assert_eq!(find_typed(&names, 0, "a", true), Some(2));
        assert_eq!(find_typed(&names, 2, "a", true), Some(4));
        assert_eq!(find_typed(&names, 4, "a", true), Some(0));
        assert_eq!(find_typed(&names, 0, "av", false), Some(2));
        assert_eq!(find_typed(&names, 0, "ñ", true), Some(3));
        assert_eq!(find_typed(&names, 0, "z", true), None);
    }
}
