//! La interfaz que describe un plugin: un árbol de componentes en JSON que Yggdrasil
//! dibuja con su propio aspecto. Un tipo desconocido no rompe el árbol.

use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    #[default]
    Body,
    Muted,
    Title,
    Mono,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonKind {
    #[default]
    Plain,
    Primary,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TreeNode {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub leaf: bool,
    #[serde(default)]
    pub children: Vec<TreeNode>,
}

/// Un color del tema, por su nombre: así el dibujo encaja en claro y en oscuro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paint {
    Accent,
    #[default]
    Text,
    Muted,
    Faint,
    Line,
    Code,
    Danger,
    Raised,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shape {
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        #[serde(default)]
        fill: Option<Paint>,
        #[serde(default)]
        stroke: Option<Paint>,
    },
    Line {
        from: [f32; 2],
        to: [f32; 2],
        #[serde(default)]
        stroke: Paint,
    },
    Circle {
        x: f32,
        y: f32,
        radius: f32,
        #[serde(default)]
        fill: Option<Paint>,
        #[serde(default)]
        stroke: Option<Paint>,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        #[serde(default)]
        color: Paint,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Node {
    Text {
        text: String,
        #[serde(default)]
        style: TextStyle,
    },
    Button {
        id: String,
        label: String,
        #[serde(default)]
        icon: Option<String>,
        #[serde(default)]
        kind: ButtonKind,
    },
    Field {
        id: String,
        #[serde(default)]
        value: String,
        #[serde(default)]
        placeholder: String,
        #[serde(default)]
        secret: bool,
    },
    Select {
        id: String,
        options: Vec<String>,
        #[serde(default)]
        value: Option<String>,
    },
    Check {
        id: String,
        label: String,
        #[serde(default)]
        value: bool,
    },
    Form {
        id: String,
        children: Vec<Node>,
        submit: String,
    },
    List {
        children: Vec<Node>,
    },
    Tree {
        nodes: Vec<TreeNode>,
    },
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<Value>>,
    },
    Code {
        text: String,
        #[serde(default)]
        language: Option<String>,
    },
    Chart {
        kind: String,
        labels: Vec<String>,
        series: Vec<(String, Vec<f64>)>,
    },
    Canvas {
        width: f32,
        height: f32,
        shapes: Vec<Shape>,
    },
    Stack {
        #[serde(default)]
        row: bool,
        children: Vec<Node>,
    },
    #[serde(other)]
    Unknown,
}

pub struct Limits;

impl Limits {
    pub const DEPTH: usize = 32;
    pub const NODES: usize = 5_000;
    pub const ROWS: usize = 10_000;
}

/// Lee un árbol. Lo que pasa de los límites se rechaza con el límite en el mensaje.
pub fn parse(value: &Value) -> Result<Node, String> {
    let mut nodes = 0;
    measure(value, 1, &mut nodes)?;
    serde_json::from_value(value.clone())
        .map_err(|e| format!("La interfaz del plugin no es válida: {e}"))
}

/// Cuenta nodos y profundidad antes de leer nada, para no construir un árbol enorme.
fn measure(value: &Value, depth: usize, nodes: &mut usize) -> Result<(), String> {
    if depth > Limits::DEPTH {
        return Err(format!(
            "La interfaz del plugin pasa de {} niveles.",
            Limits::DEPTH
        ));
    }
    *nodes += 1;
    if *nodes > Limits::NODES {
        return Err(format!(
            "La interfaz del plugin pasa de {} componentes.",
            Limits::NODES
        ));
    }
    if value["rows"]
        .as_array()
        .is_some_and(|rows| rows.len() > Limits::ROWS)
    {
        return Err(format!(
            "Una tabla del plugin pasa de {} filas.",
            Limits::ROWS
        ));
    }
    for key in ["children", "nodes"] {
        for child in value[key].as_array().into_iter().flatten() {
            measure(child, depth + 1, nodes)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_every_component() {
        let tree = json!({ "type": "stack", "children": [
            { "type": "text", "text": "Hola", "style": "title" },
            { "type": "button", "id": "b", "label": "Pulsar", "kind": "primary" },
            { "type": "field", "id": "f", "placeholder": "Nombre" },
            { "type": "select", "id": "s", "options": ["a", "b"], "value": "a" },
            { "type": "check", "id": "c", "label": "Activo", "value": true },
            { "type": "form", "id": "fo", "submit": "Guardar", "children": [
                { "type": "field", "id": "x", "secret": true } ] },
            { "type": "list", "children": [ { "type": "text", "text": "uno" } ] },
            { "type": "tree", "nodes": [ { "id": "n", "label": "Raíz", "children": [
                { "id": "h", "label": "Hoja", "leaf": true } ] } ] },
            { "type": "table", "columns": ["a", "b"], "rows": [[1, "dos"]] },
            { "type": "code", "text": "select 1;", "language": "sql" },
            { "type": "chart", "kind": "bar", "labels": ["l"], "series": [["s", [1.0]]] },
            { "type": "canvas", "width": 100, "height": 50, "shapes": [
                { "type": "rect", "x": 0, "y": 0, "width": 10, "height": 10, "fill": "accent" },
                { "type": "line", "from": [0, 0], "to": [10, 10] },
                { "type": "circle", "x": 5, "y": 5, "radius": 3, "stroke": "line" },
                { "type": "text", "x": 1, "y": 1, "text": "t", "color": "muted" } ] }
        ]});
        let Node::Stack { children, row } = parse(&tree).unwrap() else {
            panic!("no es un stack");
        };
        assert!(!row);
        assert_eq!(children.len(), 12);
        assert!(children.iter().all(|c| *c != Node::Unknown));
        assert!(matches!(
            children[0],
            Node::Text {
                style: TextStyle::Title,
                ..
            }
        ));
    }

    #[test]
    fn unknown_components_do_not_break_the_tree() {
        let tree = json!({ "type": "list", "children": [
            { "type": "text", "text": "antes" },
            { "type": "globe", "spin": true },
            { "type": "text", "text": "después" } ] });
        let Node::List { children } = parse(&tree).unwrap() else {
            panic!("no es una lista");
        };
        assert_eq!(children.len(), 3);
        assert_eq!(children[1], Node::Unknown);
        assert!(matches!(&children[2], Node::Text { text, .. } if text == "después"));
    }

    #[test]
    fn limits_cut_huge_trees() {
        let many: Vec<_> = (0..Limits::NODES + 1)
            .map(|n| json!({ "type": "text", "text": n.to_string() }))
            .collect();
        let error = parse(&json!({ "type": "list", "children": many })).unwrap_err();
        assert!(error.contains("5000"), "{error}");

        let mut deep = json!({ "type": "text", "text": "fondo" });
        for _ in 0..Limits::DEPTH + 1 {
            deep = json!({ "type": "stack", "children": [deep] });
        }
        let error = parse(&deep).unwrap_err();
        assert!(error.contains("32"), "{error}");

        let rows: Vec<_> = (0..Limits::ROWS + 1).map(|n| json!([n])).collect();
        let table = json!({ "type": "table", "columns": ["n"], "rows": rows });
        assert!(parse(&table).unwrap_err().contains("10000"));
    }

    #[test]
    fn canvas_colors_come_from_the_theme() {
        let bad = json!({ "type": "canvas", "width": 10, "height": 10, "shapes": [
            { "type": "rect", "x": 0, "y": 0, "width": 1, "height": 1, "fill": "#ff0000" } ] });
        assert!(parse(&bad).is_err());
        let good = json!({ "type": "canvas", "width": 10, "height": 10, "shapes": [
            { "type": "rect", "x": 0, "y": 0, "width": 1, "height": 1, "fill": "danger" } ] });
        assert!(parse(&good).is_ok());
    }
}
