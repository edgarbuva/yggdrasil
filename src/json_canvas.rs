//! JSON Canvas (`.canvas`), el formato abierto de los tableros de Obsidian
//! (<https://jsoncanvas.org>), de ida y vuelta con los `.ycanvas` de Yggdrasil.
//!
//! Los `.ycanvas` siguen siendo los que se editan y se comparten en vivo: un `.canvas` se
//! importa a uno y un tablero se exporta a `.canvas`. Lo que un formato no tiene en el otro
//! se cuenta en `dropped` en vez de perderse en silencio:
//!
//! - De `.canvas`: las tarjetas de texto, de archivo (`file`) y de enlace (`link`) son
//!   rectángulos con su texto (la ruta o la dirección); guardan `file` o `url` para volver
//!   igual. Los grupos son rectángulos sin relleno, debajo de lo demás, con `group: true`.
//!   Las aristas son flechas con su etiqueta. Se pierden los lados (`fromSide`, `toSide`).
//! - A `.canvas`: cada forma con o sin texto es una tarjeta de texto (la forma se pierde),
//!   una «Escena» es un grupo y cada línea unida por los dos extremos es una arista. No
//!   tienen equivalente, y se cuentan: dibujos a mano, imágenes adjuntas y líneas sueltas.
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// Lo más grande que se lee de un tablero.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
/// Las líneas del tablero: con `start` y `end` son las aristas de JSON Canvas.
const LINES: [&str; 4] = ["Flecha", "Línea", "Angular", "Curva"];
/// Los seis colores con número de JSON Canvas, como los pinta Obsidian.
const PRESETS: [&str; 6] = [
    "#fb464c", "#e9973f", "#e0de71", "#44cf6e", "#53dfdd", "#a882ff",
];
/// Transparencia del relleno de una tarjeta con color, como el tinte de Obsidian.
const TINT: &str = "26";

pub fn is_json_canvas(path: &std::path::Path) -> bool {
    path.extension().is_some_and(|x| x == "canvas")
}

/// Una tarjeta del tablero que lleva a una nota o archivo de la bóveda (`file`, la ruta
/// desde la raíz, como en JSON Canvas). Enseña el nombre; el tablero web pone el icono y
/// el aspecto de tarjeta.
pub fn file_card(file: &str) -> Value {
    let name = file.rsplit('/').next().unwrap_or(file);
    let title = name.strip_suffix(".md").unwrap_or(name);
    json!({ "type": "Rectángulo", "file": file, "text": title, "w": 260, "h": 72, "size": 1 })
}

/// Una tarjeta que lleva a una web.
pub fn link_card(url: &str) -> Value {
    let shown = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest)
        .trim_end_matches('/');
    json!({ "type": "Rectángulo", "url": url, "text": shown, "w": 320, "h": 72, "size": 1 })
}

/// Si una dirección es una web que una tarjeta puede abrir.
pub fn is_web(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://")) && lower.len() > 8
}

/// La ruta de disco de la tarjeta `file`, sin salir de la bóveda ni por un enlace: un
/// archivo que existe dentro de `root`.
pub fn vault_file(root: &std::path::Path, file: &str) -> Result<std::path::PathBuf, String> {
    let parts: Vec<&str> = file.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    if parts.is_empty()
        || parts
            .iter()
            .any(|p| matches!(*p, "." | "..") || p.contains(':'))
    {
        return Err(format!("«{file}» no es una ruta de la bóveda."));
    }
    let path = parts
        .iter()
        .fold(root.to_owned(), |dir, part| dir.join(part));
    let missing = || format!("No existe «{file}» en la bóveda.");
    let real = path.canonicalize().map_err(|_| missing())?;
    let base = root.canonicalize().map_err(|_| missing())?;
    if !real.starts_with(&base) || !real.is_file() {
        return Err(missing());
    }
    Ok(path)
}

/// Un tablero convertido y cuántas piezas no tenían equivalente.
#[derive(Debug)]
pub struct Converted {
    pub text: String,
    pub dropped: usize,
}

/// `#rrggbb` en minúsculas, o nada si no es un color así.
fn hex(color: &str) -> Option<String> {
    let color = color.trim();
    let digits = color.strip_prefix('#')?;
    let digits = match digits.len() {
        6 | 8 => &digits[..6],
        3 => {
            return hex(&format!(
                "#{}",
                digits.chars().flat_map(|c| [c, c]).collect::<String>()
            ));
        }
        _ => return None,
    };
    digits
        .chars()
        .all(|c| c.is_ascii_hexdigit())
        .then(|| format!("#{}", digits.to_lowercase()))
}

/// El color de un nodo o arista de JSON Canvas («1»…«6» o `#hex`) como `#rrggbb`.
fn canvas_color(value: &Value) -> Option<String> {
    let color = value.as_str()?;
    match color.parse::<usize>() {
        Ok(n @ 1..=6) => Some(PRESETS[n - 1].to_owned()),
        _ => hex(color),
    }
}

/// Un id que el tablero admite como clave (como `canvas_server::valid_key`); si no, se
/// pone uno nuevo.
fn usable(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && !matches!(id, "__proto__" | "constructor" | "prototype")
}

/// Un número de JSON Canvas (entero, pero se aceptan decimales).
fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|v| v.is_finite())
}

/// De `.canvas` a `.ycanvas`.
pub fn to_ycanvas(text: &str) -> Result<Converted, String> {
    if text.len() > MAX_BYTES {
        return Err("El tablero es demasiado grande.".into());
    }
    let doc: Value =
        serde_json::from_str(text).map_err(|e| format!("No es un JSON Canvas válido: {e}"))?;
    if !doc.is_object() {
        return Err("No es un JSON Canvas válido: falta el objeto de arriba.".into());
    }
    let empty = Vec::new();
    let nodes = doc["nodes"].as_array().unwrap_or(&empty);
    let edges = doc["edges"].as_array().unwrap_or(&empty);
    let mut objects = Map::new();
    let mut ids: HashMap<String, String> = HashMap::new();
    let mut dropped = 0;
    // Los grupos van debajo, aunque el archivo los ponga después.
    let groups = nodes.iter().filter(|n| n["type"] == "group").count();
    let (mut under, mut over) = (0, groups);
    for node in nodes {
        let kind = node["type"].as_str().unwrap_or_default();
        let (Some(x), Some(y)) = (number(&node["x"]), number(&node["y"])) else {
            dropped += 1;
            continue;
        };
        let w = number(&node["width"]).unwrap_or(250.).abs().max(8.);
        let h = number(&node["height"]).unwrap_or(60.).abs().max(8.);
        let mut object = json!({
            "type": "Rectángulo", "x": x, "y": y, "w": w, "h": h, "size": 1,
        });
        let text = match kind {
            "text" => node["text"].as_str().unwrap_or_default().to_owned(),
            "file" => {
                let Some(file) = node["file"].as_str() else {
                    dropped += 1;
                    continue;
                };
                object["file"] = file.into();
                // Como una tarjeta hecha aquí: el nombre, sin carpetas ni «.md».
                let name = file.rsplit('/').next().unwrap_or(file);
                let title = name.strip_suffix(".md").unwrap_or(name);
                match node["subpath"].as_str() {
                    Some(sub) => {
                        object["subpath"] = sub.into();
                        format!("{title}{sub}")
                    }
                    None => title.to_owned(),
                }
            }
            "link" => {
                let Some(url) = node["url"].as_str() else {
                    dropped += 1;
                    continue;
                };
                object["url"] = url.into();
                url.to_owned()
            }
            "group" => {
                object["group"] = true.into();
                node["label"].as_str().unwrap_or_default().to_owned()
            }
            _ => {
                dropped += 1;
                continue;
            }
        };
        if !text.is_empty() {
            object["text"] = text.into();
        }
        if let Some(color) = canvas_color(&node["color"]) {
            if kind != "group" {
                object["fill"] = format!("{color}{TINT}").into();
            }
            object["color"] = color.into();
        }
        let z = if kind == "group" {
            under += 1;
            under
        } else {
            over += 1;
            over
        };
        object["z"] = z.into();
        let id = node["id"]
            .as_str()
            .filter(|id| usable(id) && !objects.contains_key(*id))
            .map_or_else(|| uuid::Uuid::new_v4().to_string(), str::to_owned);
        if let Some(original) = node["id"].as_str() {
            ids.entry(original.to_owned()).or_insert_with(|| id.clone());
        }
        objects.insert(id, object);
    }
    let mut z = over;
    for edge in edges {
        let end = |key: &str| edge[key].as_str().and_then(|id| ids.get(id)).cloned();
        let (Some(start), Some(finish)) = (end("fromNode"), end("toNode")) else {
            dropped += 1;
            continue;
        };
        let from = edge["fromEnd"].as_str() == Some("arrow");
        let to = edge["toEnd"].as_str() != Some("none");
        let arrows = match (from, to) {
            (false, true) => None,
            (true, true) => Some("ambos"),
            (true, false) => Some("inicio"),
            (false, false) => Some("ninguno"),
        };
        z += 1;
        let mut object = json!({
            "type": "Flecha", "x": 0, "y": 0, "w": 1, "h": 1, "z": z, "size": 1,
            "start": start, "end": finish,
        });
        if let Some(arrows) = arrows {
            object["arrows"] = arrows.into();
        }
        if let Some(label) = edge["label"].as_str().filter(|l| !l.is_empty()) {
            object["text"] = label.into();
        }
        if let Some(color) = canvas_color(&edge["color"]) {
            object["color"] = color.into();
        }
        let id = edge["id"]
            .as_str()
            .filter(|id| usable(id) && !objects.contains_key(*id))
            .map_or_else(|| uuid::Uuid::new_v4().to_string(), str::to_owned);
        objects.insert(id, object);
    }
    Ok(Converted {
        text: json!({ "version": 1, "objects": objects }).to_string(),
        dropped,
    })
}

/// Un número redondeado a entero, como pide JSON Canvas.
fn whole(value: f64) -> i64 {
    value.round() as i64
}

/// De `.ycanvas` a `.canvas`.
pub fn from_ycanvas(text: &str) -> Result<Converted, String> {
    if text.len() > MAX_BYTES {
        return Err("El tablero es demasiado grande.".into());
    }
    let doc: Value = serde_json::from_str(text).map_err(|e| format!("Tablero ilegible: {e}"))?;
    let objects = doc["objects"]
        .as_object()
        .ok_or("Tablero ilegible: faltan los objetos.")?;
    let mut ordered: Vec<(&String, &Value)> = objects.iter().collect();
    ordered.sort_by(|a, b| {
        let z = |o: &Value| o["z"].as_f64().unwrap_or(0.);
        z(a.1).total_cmp(&z(b.1)).then_with(|| a.0.cmp(b.0))
    });
    let mut nodes = Vec::new();
    let mut kept = HashSet::new();
    let mut dropped = 0;
    for (id, o) in &ordered {
        let kind = o["type"].as_str().unwrap_or_default();
        if LINES.contains(&kind) {
            continue;
        }
        // Dibujos a mano e imágenes adjuntas no tienen tarjeta en JSON Canvas.
        if o["points"].is_array() || o["data"].is_string() || kind.is_empty() {
            dropped += 1;
            continue;
        }
        let (Some(x), Some(y)) = (number(&o["x"]), number(&o["y"])) else {
            dropped += 1;
            continue;
        };
        let w = number(&o["w"]).unwrap_or(160.);
        let h = number(&o["h"]).unwrap_or(90.);
        let text = o["text"].as_str().unwrap_or_default();
        let mut node = json!({
            "id": id,
            "x": whole(x.min(x + w)),
            "y": whole(y.min(y + h)),
            "width": whole(w.abs()).max(1),
            "height": whole(h.abs()).max(1),
        });
        let group = o["group"] == true || kind == "Escena";
        if group {
            node["type"] = "group".into();
            if !text.is_empty() {
                node["label"] = text.into();
            }
        } else if let Some(file) = o["file"].as_str() {
            node["type"] = "file".into();
            node["file"] = file.into();
            if let Some(sub) = o["subpath"].as_str() {
                node["subpath"] = sub.into();
            }
        } else if let Some(url) = o["url"].as_str() {
            node["type"] = "link".into();
            node["url"] = url.into();
        } else {
            node["type"] = "text".into();
            node["text"] = text.into();
        }
        let color = o["color"]
            .as_str()
            .and_then(hex)
            .or_else(|| o["fill"].as_str().and_then(hex))
            .or_else(|| (kind == "Nota").then(|| PRESETS[2].to_owned()));
        if let Some(color) = color {
            node["color"] = match PRESETS.iter().position(|p| *p == color) {
                Some(n) => (n + 1).to_string().into(),
                None => color.into(),
            };
        }
        kept.insert(id.as_str());
        nodes.push(node);
    }
    let mut edges = Vec::new();
    for (id, o) in &ordered {
        let kind = o["type"].as_str().unwrap_or_default();
        if !LINES.contains(&kind) {
            continue;
        }
        let ends = (o["start"].as_str(), o["end"].as_str());
        let (Some(start), Some(end)) = ends else {
            dropped += 1;
            continue;
        };
        if !kept.contains(start) || !kept.contains(end) {
            dropped += 1;
            continue;
        }
        let default = if kind == "Línea" { "ninguno" } else { "fin" };
        let arrows = o["arrows"].as_str().unwrap_or(default);
        let mut edge = json!({ "id": id, "fromNode": start, "toNode": end });
        if matches!(arrows, "inicio" | "ambos") {
            edge["fromEnd"] = "arrow".into();
        }
        if matches!(arrows, "inicio" | "ninguno") {
            edge["toEnd"] = "none".into();
        }
        if let Some(label) = o["text"].as_str().filter(|l| !l.is_empty()) {
            edge["label"] = label.into();
        }
        if let Some(color) = o["color"].as_str().and_then(hex) {
            edge["color"] = color.into();
        }
        edges.push(edge);
    }
    let text = serde_json::to_string_pretty(&json!({ "nodes": nodes, "edges": edges }))
        .map_err(|e| e.to_string())?;
    Ok(Converted { text, dropped })
}

/// Cómo decir lo que no pasó de un formato a otro, o nada si pasó todo.
pub fn dropped_note(dropped: usize) -> Option<String> {
    match dropped {
        0 => None,
        1 => Some("1 elemento no tiene equivalente y se quedó fuera.".into()),
        n => Some(format!(
            "{n} elementos no tienen equivalente y se quedaron fuera."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OBSIDIAN: &str = r##"{
        "nodes": [
            {"id":"a","type":"text","text":"# Idea\n**ñu**","x":-10,"y":20,"width":250,"height":60,"color":"1"},
            {"id":"g","type":"group","label":"Grupo","x":-50,"y":-50,"width":600,"height":400},
            {"id":"f","type":"file","file":"Notas/Año.md","subpath":"#Título","x":300,"y":20,"width":400,"height":300},
            {"id":"l","type":"link","url":"https://jsoncanvas.org","x":0,"y":200,"width":300,"height":80,"color":"#00AA88"},
            {"id":"raro","type":"vídeo","x":0,"y":0},
            {"id":"sin","type":"text","text":"sin x"}
        ],
        "edges": [
            {"id":"e1","fromNode":"a","fromSide":"right","toNode":"f","label":"lleva a"},
            {"id":"e2","fromNode":"a","toNode":"l","fromEnd":"arrow","toEnd":"none","color":"4"},
            {"id":"e3","fromNode":"a","toNode":"nadie"}
        ]
    }"##;

    #[test]
    fn an_obsidian_canvas_becomes_a_board() {
        let board = to_ycanvas(OBSIDIAN).unwrap();
        // El nodo de tipo desconocido, el que no tiene x y la arista a ninguna parte.
        assert_eq!(board.dropped, 3);
        let doc: Value = serde_json::from_str(&board.text).unwrap();
        let o = &doc["objects"];
        assert_eq!(o["a"]["text"], "# Idea\n**ñu**");
        assert_eq!(o["a"]["color"], "#fb464c");
        assert_eq!(o["a"]["fill"], "#fb464c26");
        assert_eq!(
            (o["g"]["group"].clone(), o["g"]["z"].clone()),
            (json!(true), json!(1))
        );
        assert!(o["a"]["z"].as_u64() > o["g"]["z"].as_u64());
        assert!(o["g"]["fill"].is_null());
        assert_eq!(o["f"]["file"], "Notas/Año.md");
        assert_eq!(o["f"]["text"], "Año#Título");
        assert_eq!(o["l"]["url"], "https://jsoncanvas.org");
        assert_eq!(o["l"]["color"], "#00aa88");
        assert_eq!(o["e1"]["start"], "a");
        assert_eq!(o["e1"]["text"], "lleva a");
        assert!(o["e1"]["arrows"].is_null());
        assert_eq!(o["e2"]["arrows"], "inicio");
        assert!(o["e3"].is_null());
    }

    #[test]
    fn an_imported_board_opens_in_the_live_canvas() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Obsidian.ycanvas");
        std::fs::write(&path, to_ycanvas(OBSIDIAN).unwrap().text).unwrap();
        assert!(yggdrasil::canvas_server::CanvasServer::open(&path).is_ok());
    }

    #[test]
    fn a_board_goes_to_json_canvas_and_back() {
        let board = to_ycanvas(OBSIDIAN).unwrap();
        let back = from_ycanvas(&board.text).unwrap();
        assert_eq!(back.dropped, 0);
        let doc: Value = serde_json::from_str(&back.text).unwrap();
        let nodes = doc["nodes"].as_array().unwrap();
        // El grupo, debajo, va primero.
        assert_eq!(nodes[0]["type"], "group");
        assert_eq!(nodes[0]["label"], "Grupo");
        let a = nodes.iter().find(|n| n["id"] == "a").unwrap();
        assert_eq!(
            a,
            &json!({"id":"a","type":"text","text":"# Idea\n**ñu**","x":-10,"y":20,"width":250,"height":60,"color":"1"})
        );
        let f = nodes.iter().find(|n| n["id"] == "f").unwrap();
        assert_eq!(
            (f["type"].clone(), f["subpath"].clone()),
            (json!("file"), json!("#Título"))
        );
        let l = nodes.iter().find(|n| n["id"] == "l").unwrap();
        assert_eq!(
            (l["url"].clone(), l["color"].clone()),
            (json!("https://jsoncanvas.org"), json!("#00aa88"))
        );
        let edges = doc["edges"].as_array().unwrap();
        let e1 = edges.iter().find(|e| e["id"] == "e1").unwrap();
        assert_eq!(
            e1,
            &json!({"id":"e1","fromNode":"a","toNode":"f","label":"lleva a"})
        );
        let e2 = edges.iter().find(|e| e["id"] == "e2").unwrap();
        assert_eq!(
            (e2["fromEnd"].clone(), e2["toEnd"].clone()),
            (json!("arrow"), json!("none"))
        );
        assert_eq!(e2["color"], "#44cf6e");
    }

    #[test]
    fn cards_point_inside_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Ñu")).unwrap();
        std::fs::write(dir.path().join("Ñu/Año.md"), "").unwrap();
        assert!(vault_file(dir.path(), "Ñu/Año.md").is_ok());
        for bad in ["", "Ñu", "../x.md", "Ñu/../../x", "C:/x.md", "Ñu/Nada.md"] {
            assert!(vault_file(dir.path(), bad).is_err(), "{bad}");
        }
        assert_eq!(file_card("Ñu/Año.md")["text"], "Año");
        assert_eq!(file_card("doc.pdf")["text"], "doc.pdf");
        assert_eq!(
            link_card("https://jsoncanvas.org/")["text"],
            "jsoncanvas.org"
        );
        assert!(is_web("HTTPS://a.b") && !is_web("javascript:alert(1)") && !is_web("https://"));
    }

    #[test]
    fn shapes_without_a_card_are_counted() {
        let board = r##"{"version":1,"objects":{
            "n":{"type":"Nota","x":10,"y":10,"w":-100,"h":50,"z":2},
            "o":{"type":"Óvalo","text":"Óvalo","x":0,"y":0,"w":10.6,"h":10,"z":1,"fill":"#abc"},
            "d":{"type":"Lápiz","points":[[0,0,1]],"x":0,"y":0,"w":1,"h":1,"z":3},
            "i":{"type":"Rectángulo","data":"data:image/png;base64,AA==","x":0,"y":0,"w":1,"h":1,"z":4},
            "s":{"type":"Flecha","start":"n","end":null,"x":0,"y":0,"w":1,"h":1,"z":5},
            "t":{"type":"Línea","start":"n","end":"o","x":0,"y":0,"w":1,"h":1,"z":6},
            "u":{"type":"Curva","start":"n","end":"i","x":0,"y":0,"w":1,"h":1,"z":7}
        }}"##;
        let out = from_ycanvas(board).unwrap();
        // Dibujo, imagen, flecha suelta y la curva que llega a la imagen.
        assert_eq!(out.dropped, 4);
        let doc: Value = serde_json::from_str(&out.text).unwrap();
        let nodes = doc["nodes"].as_array().unwrap();
        assert_eq!(nodes[0]["id"], "o");
        assert_eq!(nodes[0]["width"], 11);
        assert_eq!(nodes[0]["color"], "#aabbcc");
        // La nota sin relleno es amarilla; con ancho negativo, empieza a la izquierda.
        assert_eq!(
            (nodes[1]["x"].clone(), nodes[1]["width"].clone()),
            (json!(-90), json!(100))
        );
        assert_eq!(nodes[1]["color"], "3");
        assert_eq!(doc["edges"][0]["toEnd"], "none");
        assert_eq!(
            dropped_note(out.dropped).unwrap(),
            "4 elementos no tienen equivalente y se quedaron fuera."
        );
        assert!(to_ycanvas("[]").is_err());
        assert!(to_ycanvas("{").is_err());
        assert!(from_ycanvas("{}").is_err());
        assert_eq!(to_ycanvas("{}").unwrap().dropped, 0);
        // Un id que el tablero no admite se cambia, y la arista lo sigue.
        let odd = to_ycanvas(r#"{"nodes":[{"id":"__proto__","type":"text","text":"x","x":0,"y":0}],"edges":[{"id":"e","fromNode":"__proto__","toNode":"__proto__"}]}"#).unwrap();
        let doc: Value = serde_json::from_str(&odd.text).unwrap();
        let objects = doc["objects"].as_object().unwrap();
        assert!(!objects.contains_key("__proto__"));
        let node = objects.iter().find(|(_, o)| o["text"] == "x").unwrap().0;
        assert_eq!(&objects["e"]["start"], node.as_str());
    }
}
