//! Menú de la tarjeta y editor de columna del diagrama SQL. Es un submódulo de
//! `schema_map.rs` para tocar sus campos privados.
use super::*;
use crate::input::TextInput;
use crate::sql::edit::ColumnSpec;

/// Ancho, en unidades del diagrama, del botón `more` a la derecha de la cabecera.
const MENU_W: f32 = 28.;

/// Tipos que se sugieren al escribir el de una columna.
const TYPES: [&str; 8] = [
    "int",
    "bigint",
    "varchar(255)",
    "text",
    "boolean",
    "date",
    "timestamp",
    "decimal(10,2)",
];

/// La tabla cuyo botón `more` está bajo el punto. Gana la tarjeta de encima.
pub(super) fn hit_menu(cards: &[(String, Card, usize)], at: (f32, f32)) -> Option<String> {
    let (name, c, _) = cards.iter().rev().find(|(_, c, columns)| {
        at.0 >= c.x && at.0 <= c.x + c.w && at.1 >= c.y && at.1 <= c.y + card_height(*columns)
    })?;
    (at.0 >= c.x + c.w - MENU_W && at.1 <= c.y + HEAD).then(|| name.clone())
}

/// Los tipos que empiezan por lo escrito, sin el que ya está escrito entero.
pub(super) fn suggestions(typed: &str) -> Vec<&'static str> {
    let typed = typed.trim().to_lowercase();
    TYPES
        .into_iter()
        .filter(|t| t.starts_with(&typed) && *t != typed)
        .collect()
}

/// Lo que se ve encima del diagrama, junto a una tabla.
pub(super) enum Popover {
    Menu(String),
    Rename {
        table: String,
        field: Entity<TextInput>,
    },
    /// Pide confirmación antes de borrar la tabla.
    Drop(String),
    Column(ColumnForm),
}

pub(super) struct ColumnForm {
    table: String,
    /// El nombre que tenía al abrir el editor.
    original: String,
    name: Entity<TextInput>,
    ty: Entity<TextInput>,
    primary: bool,
    nullable: bool,
}

impl Popover {
    fn table(&self) -> &str {
        match self {
            Popover::Menu(table) | Popover::Drop(table) => table,
            Popover::Rename { table, .. } => table,
            Popover::Column(form) => &form.table,
        }
    }
}

fn field(text: &str, placeholder: &'static str, cx: &mut Context<SchemaMap>) -> Entity<TextInput> {
    let field = cx.new(|cx| {
        let mut field = input::with_name(cx, text.to_owned());
        field.placeholder = placeholder.into();
        field
    });
    cx.observe(&field, |_, _, cx| cx.notify()).detach();
    field
}

impl SchemaMap {
    pub(super) fn open_menu(&mut self, table: String, cx: &mut Context<Self>) {
        self.popover = Some(Popover::Menu(table));
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.popover = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn start_rename(&mut self, table: String, window: &mut Window, cx: &mut Context<Self>) {
        let field = field(&table, "Nombre de la tabla", cx);
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.popover = Some(Popover::Rename { table, field });
        cx.notify();
    }

    fn add_column(&mut self, table: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.schema.tables.iter().find(|t| t.name == table) else {
            return;
        };
        let name = free_name(
            |n| t.columns.iter().any(|c| c.name.eq_ignore_ascii_case(n)),
            "columna",
        );
        let edit = SchemaEdit::AddColumn {
            table,
            column: ColumnSpec {
                name,
                ty: "text".into(),
                primary: false,
                nullable: true,
            },
        };
        self.send(edit, cx);
        self.close(window, cx);
    }

    /// Abre el editor de la columna `row` de `table` (doble clic).
    pub(super) fn open_column(
        &mut self,
        table: String,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(column) = self
            .schema
            .tables
            .iter()
            .find(|t| t.name == table)
            .and_then(|t| t.columns.get(row))
            .cloned()
        else {
            return;
        };
        let name = field(&column.name, "Nombre de la columna", cx);
        let ty = field(&column.ty, "Tipo", cx);
        window.focus(&name.read(cx).focus_handle(cx), cx);
        self.popover = Some(Popover::Column(ColumnForm {
            table,
            original: column.name,
            name,
            ty,
            primary: column.primary,
            nullable: column.nullable,
        }));
        cx.notify();
    }

    /// Intro confirma y Escape cierra. Devuelve si la tecla era para el popover.
    pub(super) fn popover_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.popover.is_none() {
            return false;
        }
        match key.key.as_str() {
            "escape" => self.close(window, cx),
            "enter" => self.confirm(window, cx),
            _ => return false,
        }
        true
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let edit = match &self.popover {
            Some(Popover::Rename { table, field }) => {
                let to = field.read(cx).content.trim().to_owned();
                (!to.is_empty() && to != *table).then(|| SchemaEdit::RenameTable {
                    from: table.clone(),
                    to,
                })
            }
            Some(Popover::Drop(table)) => Some(SchemaEdit::DropTable {
                name: table.clone(),
            }),
            Some(Popover::Column(form)) => {
                let name = form.name.read(cx).content.trim().to_owned();
                let ty = form.ty.read(cx).content.trim().to_owned();
                if name.is_empty() || ty.is_empty() {
                    return;
                }
                Some(SchemaEdit::AlterColumn {
                    table: form.table.clone(),
                    name: form.original.clone(),
                    column: ColumnSpec {
                        name,
                        ty,
                        primary: form.primary,
                        nullable: form.nullable,
                    },
                })
            }
            Some(Popover::Menu(_)) | None => None,
        };
        if let Some(edit) = edit {
            self.send(edit, cx);
        }
        self.close(window, cx);
    }

    fn drop_column(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Popover::Column(form)) = &self.popover {
            let edit = SchemaEdit::DropColumn {
                table: form.table.clone(),
                name: form.original.clone(),
            };
            self.send(edit, cx);
        }
        self.close(window, cx);
    }

    fn flip(&mut self, primary: bool, cx: &mut Context<Self>) {
        if let Some(Popover::Column(form)) = &mut self.popover {
            if primary {
                form.primary = !form.primary;
            } else {
                form.nullable = !form.nullable;
            }
            cx.notify();
        }
    }

    fn set_type(&mut self, ty: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Popover::Column(form)) = &self.popover {
            let field = form.ty.clone();
            field.update(cx, |f, cx| f.replace_all(ty.into(), window, cx));
            window.focus(&field.read(cx).focus_handle(cx), cx);
        }
    }

    /// El popover abierto, junto a su tabla. Si la tabla ya no existe, nada.
    pub(super) fn popover_view(&self, cx: &Context<Self>) -> Option<Div> {
        let popover = self.popover.as_ref()?;
        let t = theme::of(cx);
        let index = self
            .schema
            .tables
            .iter()
            .position(|table| table.name == popover.table())?;
        let (x, y) = self.position(index);
        let (sx, sy) = self.to_screen(x + CARD_W, y);
        let size = self.bounds.get().size;
        let width = if matches!(popover, Popover::Menu(_)) {
            210.
        } else {
            300.
        };
        let left = (sx + 8.).min(f32::from(size.width) - width - 12.).max(12.);
        let top = sy.clamp(12., (f32::from(size.height) - 120.).max(12.));
        let body = match popover {
            Popover::Menu(table) => self.menu_view(table, t, cx),
            Popover::Rename { field, .. } => self.form(
                "Renombrar tabla",
                div().child(field.clone()),
                ui::button("schema-rename-save", "Guardar", ui::Kind::Primary, true, t)
                    .on_click(cx.listener(|v, _, w, cx| v.confirm(w, cx))),
                None,
                t,
            ),
            Popover::Drop(table) => self.form(
                "Borrar tabla",
                div()
                    .text_color(t.muted)
                    .child(format!("Se borran «{table}» y sus relaciones.")),
                ui::button("schema-drop-yes", "Borrar", ui::Kind::Danger, true, t)
                    .on_click(cx.listener(|v, _, w, cx| v.confirm(w, cx))),
                Some(
                    ui::button("schema-drop-no", "Cancelar", ui::Kind::Plain, true, t)
                        .on_click(cx.listener(|v, _, w, cx| v.close(w, cx))),
                ),
                t,
            ),
            Popover::Column(form) => self.column_view(form, t, cx),
        };
        Some(
            div()
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(width))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .child(body),
        )
    }

    fn menu_view(&self, table: &str, t: &Theme, cx: &Context<Self>) -> Div {
        let (a, b, c) = (table.to_owned(), table.to_owned(), table.to_owned());
        ui::menu(t)
            .child(
                ui::menu_item("schema-menu-rename", "pencil", "Renombrar", t)
                    .on_click(cx.listener(move |v, _, w, cx| v.start_rename(a.clone(), w, cx))),
            )
            .child(
                ui::menu_item("schema-menu-column", "plus", "Añadir columna", t)
                    .on_click(cx.listener(move |v, _, w, cx| v.add_column(b.clone(), w, cx))),
            )
            .child(ui::separator(t))
            .child(
                ui::menu_item("schema-menu-drop", "trash", "Borrar tabla", t).on_click(
                    cx.listener(move |v, _, _, cx| {
                        v.popover = Some(Popover::Drop(c.clone()));
                        cx.notify();
                    }),
                ),
            )
            .children(self.plugin_items(
                crate::plugins::manifest::Target::Table,
                serde_json::json!({ "table": table }),
                t,
                cx,
            ))
    }

    /// Entradas que los plugins añaden a este menú. Al pulsarlas, el diagrama avisa a
    /// la app con `value` (la tabla o la columna).
    fn plugin_items(
        &self,
        target: crate::plugins::manifest::Target,
        value: serde_json::Value,
        t: &Theme,
        cx: &Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let items = cx
            .try_global::<crate::plugins::registry::Registry>()
            .map(|r| r.context(target))
            .unwrap_or_default();
        items
            .into_iter()
            .enumerate()
            .map(|(n, (plugin, item))| {
                let value = value.clone();
                let id = item.id.clone();
                ui::menu_item(
                    SharedString::from(format!("schema-plugin-{n}")),
                    "spark",
                    item.label,
                    t,
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.popover = None;
                    cx.emit(SchemaEvent::Plugin {
                        plugin: plugin.clone(),
                        id: id.clone(),
                        value: value.clone(),
                    });
                    cx.notify();
                }))
            })
            .collect()
    }

    fn form(
        &self,
        title: &'static str,
        body: Div,
        primary: Stateful<Div>,
        secondary: Option<Stateful<Div>>,
        t: &Theme,
    ) -> Div {
        ui::surface(t)
            .occlude()
            .p(px(14.))
            .rounded(t.round(8.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .text_size(px(13.))
            .text_color(t.text)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(body)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .children(secondary)
                    .child(primary),
            )
    }

    fn column_view(&self, form: &ColumnForm, t: &Theme, cx: &Context<Self>) -> Div {
        let typed = form.ty.read(cx).content.to_string();
        let chips = suggestions(&typed).into_iter().map(|ty| {
            div()
                .id(SharedString::from(format!("schema-type-{ty}")))
                .px(px(7.))
                .py(px(2.))
                .rounded(t.round(6.))
                .bg(t.hover)
                .font_family(ui::mono())
                .text_size(px(12.))
                .text_color(t.muted)
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |v, _, w, cx| v.set_type(ty, w, cx)))
                .child(ty)
        });
        let switch = |id: &'static str, label: &'static str, on: bool, primary: bool| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(label)
                .child(
                    crate::settings::switch(id, label, on, t)
                        .on_click(cx.listener(move |v, _, _, cx| v.flip(primary, cx))),
                )
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(form.name.clone())
            .child(form.ty.clone())
            .child(div().flex().flex_wrap().gap(px(4.)).children(chips))
            .child(switch(
                "schema-col-pk",
                "Clave primaria",
                form.primary,
                true,
            ))
            .child(switch(
                "schema-col-null",
                "Admite nulos",
                form.nullable,
                false,
            ))
            .children(self.plugin_items(
                crate::plugins::manifest::Target::Column,
                serde_json::json!({ "table": form.table, "column": form.original }),
                t,
                cx,
            ));
        self.form(
            "Columna",
            body,
            ui::button("schema-col-save", "Guardar", ui::Kind::Primary, true, t)
                .on_click(cx.listener(|v, _, w, cx| v.confirm(w, cx))),
            Some(
                ui::button("schema-col-drop", "Quitar", ui::Kind::Danger, true, t)
                    .on_click(cx.listener(|v, _, w, cx| v.drop_column(w, cx))),
            ),
            t,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{CARD_W, Card, HEAD, hit_menu, suggestions};

    #[test]
    fn the_more_button_opens_the_card_menu() {
        let card = Card {
            x: 100.,
            y: 50.,
            w: CARD_W,
            row_y: 0.,
        };
        let cards = vec![("clientes".to_string(), card, 3)];
        let button = (100. + CARD_W - 12., 50. + HEAD / 2.);
        assert_eq!(hit_menu(&cards, button), Some("clientes".into()));
        assert_eq!(
            hit_menu(&cards, (130., 50. + HEAD / 2.)),
            None,
            "el nombre no"
        );
        assert_eq!(
            hit_menu(&cards, (100. + CARD_W - 12., 50. + HEAD + 10.)),
            None
        );
    }

    #[test]
    fn type_suggestions_follow_what_is_typed() {
        assert_eq!(suggestions("").len(), 8);
        assert_eq!(suggestions("VAR"), vec!["varchar(255)"]);
        assert_eq!(suggestions("t"), vec!["text", "timestamp"]);
        assert!(suggestions("text").is_empty(), "ya está escrito entero");
    }
}
