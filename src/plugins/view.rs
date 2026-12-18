//! Dibuja con GPUI el árbol de componentes de un plugin, con el aspecto de la app.

use super::ui::{ButtonKind, Node, Paint, Shape, TextStyle, TreeNode};
use crate::{chart, theme::Theme, ui::mono};
use gpui::{
    AnyElement, App, Bounds, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, PathBuilder, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, fill, point, prelude::FluentBuilder, px, size, svg,
};
use serde_json::{Map, Value, json};
use std::rc::Rc;

/// Lo que el usuario hizo en un componente: su id y el valor nuevo.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginEvent {
    pub id: String,
    pub value: Value,
}

pub type On = Rc<dyn Fn(PluginEvent, &mut Window, &mut App)>;

/// Alto de los gráficos de los plugins.
const CHART: f32 = 220.;

pub fn render(node: &Node, t: &'static Theme, on: On, cx: &App) -> AnyElement {
    draw(node, t, &on, cx, &mut 0)
}

fn paint(p: Paint, t: &Theme) -> Hsla {
    match p {
        Paint::Accent => t.accent,
        Paint::Text => t.text,
        Paint::Muted => t.muted,
        Paint::Faint => t.faint,
        Paint::Line => t.line_strong,
        Paint::Code => t.code,
        Paint::Danger => t.danger,
        Paint::Raised => t.raised,
    }
}

/// Un id de elemento único dentro del árbol.
fn key(n: &mut usize, id: &str) -> ElementId {
    *n += 1;
    ElementId::Name(SharedString::from(format!("plugin-{n}-{id}")))
}

fn icon(name: &str, color: Hsla) -> impl IntoElement {
    let name = if crate::assets::exists(name) {
        name
    } else {
        "spark"
    };
    svg()
        .path(SharedString::from(name.to_owned()))
        .size(px(15.))
        .flex_none()
        .text_color(color)
}

fn emit(
    on: &On,
    id: &str,
    value: Value,
) -> impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + use<> {
    let (on, id) = (on.clone(), id.to_owned());
    move |_, window, cx| {
        cx.stop_propagation();
        on(
            PluginEvent {
                id: id.clone(),
                value: value.clone(),
            },
            window,
            cx,
        )
    }
}

fn cell(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Los valores de los campos de un formulario, por su id.
fn values(children: &[Node], out: &mut Map<String, Value>) {
    for child in children {
        match child {
            Node::Field { id, value, .. } => {
                out.insert(id.clone(), value.clone().into());
            }
            Node::Select { id, value, .. } => {
                out.insert(id.clone(), json!(value));
            }
            Node::Check { id, value, .. } => {
                out.insert(id.clone(), (*value).into());
            }
            Node::Stack { children, .. } | Node::List { children } => values(children, out),
            _ => {}
        }
    }
}

fn button(
    n: &mut usize,
    id: &str,
    label: &str,
    kind: ButtonKind,
    t: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let (bg, ink) = match kind {
        ButtonKind::Primary => (t.accent, t.on_accent),
        ButtonKind::Plain => (t.hover, t.text),
        ButtonKind::Danger => (t.danger_fill, gpui::white()),
    };
    div()
        .id(key(n, id))
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(30.))
        .px(px(12.))
        .rounded(t.round(8.))
        .bg(bg)
        .text_color(ink)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .active(|s| s.opacity(0.76))
        .child(label.to_owned())
}

fn draw(node: &Node, t: &'static Theme, on: &On, cx: &App, n: &mut usize) -> AnyElement {
    match node {
        Node::Text { text, style } => {
            let base = div().text_color(t.text).text_size(px(13.5));
            match style {
                TextStyle::Body => base,
                TextStyle::Muted => base.text_color(t.muted),
                TextStyle::Title => base.text_size(px(16.)).font_weight(FontWeight::SEMIBOLD),
                TextStyle::Mono => base.font_family(mono()),
            }
            .child(text.clone())
            .into_any_element()
        }
        Node::Button {
            id,
            label,
            icon: glyph,
            kind,
        } => {
            let ink = if *kind == ButtonKind::Plain {
                t.muted
            } else {
                t.on_accent
            };
            button(n, id, label, *kind, t)
                .when_some(glyph.as_deref(), |d, g| d.child(icon(g, ink)))
                .on_mouse_down(MouseButton::Left, emit(on, id, Value::Null))
                .into_any_element()
        }
        Node::Field {
            value,
            placeholder,
            secret,
            ..
        } => {
            let shown = if value.is_empty() {
                placeholder.clone()
            } else if *secret {
                "•".repeat(value.chars().count().min(24))
            } else {
                value.clone()
            };
            div()
                .h(px(30.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(t.round(6.))
                .border_1()
                .border_color(t.line_strong)
                .bg(t.raised)
                .text_size(px(13.))
                .text_color(if value.is_empty() { t.faint } else { t.text })
                .child(shown)
                .into_any_element()
        }
        Node::Select { id, options, value } => div()
            .flex()
            .flex_wrap()
            .gap_1()
            .children(options.iter().map(|option| {
                let chosen = value.as_deref() == Some(option.as_str());
                div()
                    .id(key(n, id))
                    .px(px(10.))
                    .py(px(3.))
                    .rounded(t.round(6.))
                    .text_size(px(12.5))
                    .cursor_pointer()
                    .bg(if chosen { t.accent_soft } else { t.hover })
                    .text_color(if chosen { t.accent_text } else { t.text })
                    .child(option.clone())
                    .on_mouse_down(MouseButton::Left, emit(on, id, option.clone().into()))
            }))
            .into_any_element(),
        Node::Check { id, label, value } => div()
            .id(key(n, id))
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(t.text)
            .child(
                div()
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(t.round(4.))
                    .border_1()
                    .border_color(if *value { t.accent } else { t.line_strong })
                    .when(*value, |d| d.bg(t.accent).child(icon("check", t.on_accent))),
            )
            .child(label.clone())
            .on_mouse_down(MouseButton::Left, emit(on, id, (!*value).into()))
            .into_any_element(),
        Node::Form {
            id,
            children,
            submit,
        } => {
            let mut fields = Map::new();
            values(children, &mut fields);
            div()
                .flex()
                .flex_col()
                .gap_2()
                .children(children.iter().map(|c| draw(c, t, on, cx, n)))
                .child(
                    button(n, id, submit, ButtonKind::Primary, t)
                        .on_mouse_down(MouseButton::Left, emit(on, id, Value::Object(fields))),
                )
                .into_any_element()
        }
        Node::List { children } => div()
            .flex()
            .flex_col()
            .gap_1()
            .children(children.iter().map(|c| draw(c, t, on, cx, n)))
            .into_any_element(),
        Node::Tree { nodes } => div()
            .flex()
            .flex_col()
            .children(nodes.iter().map(|node| tree(node, 0, t, on, n)))
            .into_any_element(),
        Node::Table { columns, rows } => {
            let row = |cells: Vec<String>, head: bool| {
                div()
                    .flex()
                    .border_b_1()
                    .border_color(t.line)
                    .children(cells.into_iter().map(move |text| {
                        div()
                            .w(px(140.))
                            .flex_none()
                            .px(px(8.))
                            .py(px(5.))
                            .text_size(px(13.))
                            .text_color(if head { t.muted } else { t.text })
                            .when(head, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(text)
                    }))
            };
            div()
                .id(key(n, "tabla"))
                .overflow_x_scroll()
                .flex()
                .flex_col()
                .border_1()
                .border_color(t.line)
                .rounded(t.round(6.))
                .child(row(columns.clone(), true))
                .children(
                    rows.iter()
                        .map(|r| row(r.iter().map(cell).collect(), false)),
                )
                .into_any_element()
        }
        Node::Code { text, .. } => div()
            .px(px(10.))
            .py(px(8.))
            .rounded(t.round(6.))
            .bg(t.hover)
            .font_family(mono())
            .text_size(px(12.5))
            .text_color(t.code)
            .child(text.clone())
            .into_any_element(),
        Node::Chart {
            kind,
            labels,
            series,
        } => {
            let kind = match kind.as_str() {
                "line" | "lines" => chart::Kind::Lines,
                "area" | "areas" => chart::Kind::Areas,
                "pie" => chart::Kind::Pie,
                _ => chart::Kind::Bars,
            };
            let data = chart::Data {
                labels: labels.clone(),
                series: series
                    .iter()
                    .map(|(name, values)| chart::Series {
                        name: name.clone(),
                        values: values.iter().map(|v| Some(*v)).collect(),
                        unit: chart::Unit::default(),
                    })
                    .collect(),
            };
            div()
                .child(crate::drawing::view(
                    CHART,
                    move |w, h| chart::scene(kind, &data, w, h),
                    cx,
                ))
                .into_any_element()
        }
        Node::Canvas {
            width,
            height,
            shapes,
        } => {
            let drawn = shapes.clone();
            let texts = shapes.iter().filter_map(|s| match s {
                Shape::Text { x, y, text, color } => Some(
                    div()
                        .absolute()
                        .left(px(*x))
                        .top(px(*y))
                        .text_size(px(12.))
                        .text_color(paint(*color, t))
                        .child(text.clone()),
                ),
                _ => None,
            });
            div()
                .relative()
                .w(px(*width))
                .h(px(*height))
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            for shape in &drawn {
                                paint_shape(shape, bounds, t, window);
                            }
                        },
                    )
                    .size_full(),
                )
                .children(texts)
                .into_any_element()
        }
        Node::Stack { row, children } => div()
            .flex()
            .when(!*row, |d| d.flex_col())
            .when(*row, |d| d.items_center().flex_wrap())
            .gap_2()
            .children(children.iter().map(|c| draw(c, t, on, cx, n)))
            .into_any_element(),
        Node::Unknown => div()
            .px(px(10.))
            .py(px(6.))
            .rounded(t.round(6.))
            .bg(t.faint.opacity(0.18))
            .text_size(px(12.5))
            .text_color(t.muted)
            .child("Componente no compatible con esta versión")
            .into_any_element(),
    }
}

fn tree(node: &TreeNode, depth: usize, t: &'static Theme, on: &On, n: &mut usize) -> AnyElement {
    let glyph = node
        .icon
        .clone()
        .unwrap_or_else(|| if node.leaf { "note" } else { "folder" }.into());
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .id(key(n, &node.id))
                .flex()
                .items_center()
                .gap_2()
                .h(px(26.))
                .pl(px(8. + depth as f32 * 14.))
                .rounded(t.round(6.))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .text_size(px(13.))
                .text_color(t.text)
                .child(icon(&glyph, t.muted))
                .child(node.label.clone())
                .on_mouse_down(MouseButton::Left, emit(on, &node.id, "open".into())),
        )
        .children(node.children.iter().map(|c| tree(c, depth + 1, t, on, n)))
        .into_any_element()
}

fn paint_shape(shape: &Shape, bounds: Bounds<gpui::Pixels>, t: &Theme, window: &mut Window) {
    let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
    let boxed = |rect: Bounds<gpui::Pixels>,
                 fill_with: Option<Paint>,
                 stroke: Option<Paint>,
                 radius: f32| {
        let mut quad = fill(
            rect,
            fill_with.map_or(gpui::transparent_black(), |p| paint(p, t)),
        )
        .corner_radii(px(radius));
        if let Some(stroke) = stroke {
            quad = quad.border_widths(px(1.)).border_color(paint(stroke, t));
        }
        quad
    };
    match shape {
        Shape::Rect {
            x,
            y,
            width,
            height,
            fill: inside,
            stroke,
        } => {
            let rect = Bounds::new(at(*x, *y), size(px(*width), px(*height)));
            window.paint_quad(boxed(rect, *inside, *stroke, 3.));
        }
        Shape::Circle {
            x,
            y,
            radius,
            fill: inside,
            stroke,
        } => {
            let rect = Bounds::new(
                at(x - radius, y - radius),
                size(px(radius * 2.), px(radius * 2.)),
            );
            window.paint_quad(boxed(rect, *inside, *stroke, *radius));
        }
        Shape::Line { from, to, stroke } => {
            let mut path = PathBuilder::stroke(px(1.5));
            path.move_to(at(from[0], from[1]));
            path.line_to(at(to[0], to[1]));
            if let Ok(path) = path.build() {
                window.paint_path(path, paint(*stroke, t));
            }
        }
        Shape::Text { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_send_the_values_of_their_fields() {
        let children = vec![
            Node::Field {
                id: "nombre".into(),
                value: "Ana".into(),
                placeholder: String::new(),
                secret: false,
            },
            Node::Stack {
                row: true,
                children: vec![Node::Check {
                    id: "activo".into(),
                    label: "Activo".into(),
                    value: true,
                }],
            },
        ];
        let mut out = Map::new();
        values(&children, &mut out);
        assert_eq!(
            Value::Object(out),
            json!({ "nombre": "Ana", "activo": true })
        );
    }
}
