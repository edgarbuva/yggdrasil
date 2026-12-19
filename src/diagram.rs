//! Diagramas Mermaid dibujados sin navegador: diagramas de flujo, de secuencia y
//! circulares. Se leen con un analizador propio y se colocan en la escena común, así que
//! se ven en pantalla y se exportan igual. Lo que no se entiende se queda como código.
use crate::chart;
use crate::scene::{Anchor, Paint, Scene, Shape, estimate};
use std::collections::HashMap;
use std::rc::Rc;

/// Más nodos que estos no caben en una nota de forma legible.
pub const MAX_NODES: usize = 150;
const MAX_EDGES: usize = 400;
const FONT: f32 = 13.;
const LINE: f32 = 17.;
const MARGIN: f32 = 8.;

#[derive(Clone, Debug, PartialEq)]
pub enum Diagram {
    Flow(Flow),
    Sequence(Sequence),
    Pie {
        title: Option<String>,
        data: chart::Data,
    },
}

/// Lee un diagrama. El error explica, en una frase, por qué no se dibuja.
pub fn parse(text: &str) -> Result<Diagram, String> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("%%"));
    let Some(head) = lines.next() else {
        return Err("El diagrama está vacío".into());
    };
    // `graph TD; A-->B`: lo que sigue al primer `;` ya es el diagrama.
    let (head, after) = head.split_once(';').unwrap_or((head, ""));
    let mut words = head.split_whitespace();
    let kind = words.next().unwrap_or_default();
    let rest: Vec<&str> = std::iter::once(after.trim())
        .filter(|s| !s.is_empty())
        .chain(lines)
        .collect();
    match kind {
        "flowchart" | "graph" => flow(words.next(), &rest).map(Diagram::Flow),
        "sequenceDiagram" => sequence(&rest).map(Diagram::Sequence),
        "pie" => pie(head, &rest),
        "" => Err("El diagrama está vacío".into()),
        other => Err(format!("Los diagramas «{other}» aún no se dibujan")),
    }
}

/// El diagrama ya colocado, a su tamaño natural.
pub fn scene(diagram: &Diagram) -> Scene {
    match diagram {
        Diagram::Flow(flow) => flow_scene(flow),
        Diagram::Sequence(seq) => sequence_scene(seq),
        Diagram::Pie { title, data } => {
            let top = if title.is_some() { 30. } else { 0. };
            let mut scene = chart::scene(chart::Kind::Pie, data, 560., 240.);
            scene.shift(0., top);
            scene.height += top;
            if let Some(title) = title {
                scene
                    .shapes
                    .push(text(title, 8., 18., 15., Anchor::Start, Paint::Text, true));
            }
            scene
        }
    }
}

/// Un diagrama ya colocado, o por qué no se puede dibujar.
pub type Made = Rc<Result<Scene, String>>;

thread_local! {
    static CACHE: std::cell::RefCell<Vec<(u64, Made)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Olvida lo leído: se vuelve a leer la próxima vez que se pida.
pub fn forget() {
    CACHE.with(|cache| *cache.borrow_mut() = Vec::new());
}

/// Lee y coloca. Guarda los últimos resultados: la vista se vuelve a pintar a menudo y
/// el texto del diagrama casi nunca cambia entre dos pintadas.
pub fn cached(source: &str) -> Made {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    let key = hasher.finish();
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(at) = cache.iter().position(|(k, _)| *k == key) {
            let hit = cache.remove(at);
            cache.push(hit.clone());
            return hit.1;
        }
        let made = Rc::new(parse(source).map(|d| scene(&d)));
        if cache.len() >= 16 {
            cache.remove(0);
        }
        cache.push((key, made.clone()));
        made
    })
}

fn text(s: &str, x: f32, y: f32, size: f32, anchor: Anchor, paint: Paint, bold: bool) -> Shape {
    Shape::Text {
        x,
        y,
        text: s.to_owned(),
        size,
        anchor,
        paint,
        bold,
    }
}

/// Texto de una etiqueta: sin comillas, con `<br>` como salto y sin marcas de Markdown.
fn label(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some(inner) = s.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        s = inner;
    }
    let s = s.trim_matches('`');
    let mut out = s
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("\\n", "\n")
        .replace("#quot;", "\"")
        .replace("#amp;", "&")
        .replace("#lt;", "<")
        .replace("#gt;", ">");
    out.retain(|c| !matches!(c, '*' | '`'));
    // Las líneas muy largas se parten en palabras.
    out.lines()
        .flat_map(|line| wrap(line, 28))
        .collect::<Vec<_>>()
        .join("\n")
}

fn wrap(line: &str, width: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in line.split_whitespace() {
        let last = out.last_mut().unwrap();
        if !last.is_empty() && last.chars().count() + 1 + word.chars().count() > width {
            out.push(word.to_owned());
        } else {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(word);
        }
    }
    out
}

fn text_size(label: &str) -> (f32, f32) {
    let lines: Vec<&str> = label.split('\n').collect();
    let w = lines.iter().map(|l| estimate(l, FONT)).fold(0., f32::max);
    (w, lines.len() as f32 * LINE)
}

/// Las líneas de un texto, centradas en `(cx, cy)`.
fn centered(out: &mut Vec<Shape>, label: &str, cx: f32, cy: f32, size: f32, paint: Paint) {
    let lines: Vec<&str> = label.split('\n').collect();
    let line = size * LINE / FONT;
    let top = cy - lines.len() as f32 * line / 2.;
    for (k, l) in lines.iter().enumerate() {
        let baseline = top + line * k as f32 + line * 0.73;
        out.push(text(l, cx, baseline, size, Anchor::Middle, paint, false));
    }
}

/// Una línea discontinua hecha de trozos.
fn dashes(out: &mut Vec<Shape>, points: &[(f32, f32)], width: f32, paint: Paint) {
    let (dash, gap) = (5., 4.);
    for pair in points.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        if len < 0.01 {
            continue;
        }
        let (dx, dy) = ((x1 - x0) / len, (y1 - y0) / len);
        let mut at = 0.;
        while at < len {
            let end = (at + dash).min(len);
            out.push(Shape::Line {
                points: vec![(x0 + dx * at, y0 + dy * at), (x0 + dx * end, y0 + dy * end)],
                width,
                paint,
            });
            at += dash + gap;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Head {
    None,
    Arrow,
    Circle,
    Cross,
}

/// Punta en el extremo `to`, llegando desde `from`. Devuelve dónde acaba la línea.
fn head(
    out: &mut Vec<Shape>,
    from: (f32, f32),
    to: (f32, f32),
    kind: Head,
    paint: Paint,
) -> (f32, f32) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let len = (dx * dx + dy * dy).sqrt().max(0.01);
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy, ux);
    match kind {
        Head::None => to,
        Head::Arrow => {
            let base = (to.0 - ux * 9., to.1 - uy * 9.);
            out.push(Shape::Polygon {
                points: vec![
                    to,
                    (base.0 + nx * 4.5, base.1 + ny * 4.5),
                    (base.0 - nx * 4.5, base.1 - ny * 4.5),
                ],
                paint,
                opacity: 1.,
            });
            (to.0 - ux * 7., to.1 - uy * 7.)
        }
        Head::Circle => {
            let c = (to.0 - ux * 4., to.1 - uy * 4.);
            out.push(Shape::Rect {
                x: c.0 - 4.,
                y: c.1 - 4.,
                w: 8.,
                h: 8.,
                radius: 4.,
                paint,
            });
            (to.0 - ux * 8., to.1 - uy * 8.)
        }
        Head::Cross => {
            let c = (to.0 - ux * 5., to.1 - uy * 5.);
            for s in [1., -1.] {
                out.push(Shape::Line {
                    points: vec![
                        (c.0 + (ux + nx * s) * 4., c.1 + (uy + ny * s) * 4.),
                        (c.0 - (ux + nx * s) * 4., c.1 - (uy + ny * s) * 4.),
                    ],
                    width: 1.5,
                    paint,
                });
            }
            c
        }
    }
}

// --- Diagramas de flujo ----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    Down,
    Up,
    Right,
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeShape {
    Rect,
    Round,
    Stadium,
    Circle,
    Diamond,
    Hexagon,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub shape: NodeShape,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    Solid,
    Dotted,
    Thick,
    Invisible,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
    pub stroke: Stroke,
    pub head: Head,
    pub tail: Head,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    pub direction: Direction,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// Parte una línea en sentencias por `;`, sin cortar dentro de etiquetas.
fn statements(line: &str) -> Vec<&str> {
    let (mut out, mut depth, mut quoted, mut start) = (Vec::new(), 0i32, false, 0);
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '[' | '(' | '{' if !quoted => depth += 1,
            ']' | ')' | '}' if !quoted => depth -= 1,
            ';' if !quoted && depth <= 0 => {
                out.push(&line[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&line[start..]);
    out.into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

struct Reader<'a> {
    s: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.at..]
    }
    fn skip_space(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start().len();
    }
    fn eat(&mut self, prefix: &str) -> bool {
        if self.rest().starts_with(prefix) {
            self.at += prefix.len();
            true
        } else {
            false
        }
    }
    fn done(&self) -> bool {
        self.rest().trim().is_empty()
    }
}

fn is_id(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '$')
}

const SHAPES: &[(&str, &str, NodeShape)] = &[
    ("(((", ")))", NodeShape::Circle),
    ("((", "))", NodeShape::Circle),
    ("([", "])", NodeShape::Stadium),
    ("[[", "]]", NodeShape::Rect),
    ("[(", ")]", NodeShape::Round),
    ("{{", "}}", NodeShape::Hexagon),
    ("[/", "/]", NodeShape::Rect),
    ("[/", "\\]", NodeShape::Rect),
    ("[\\", "\\]", NodeShape::Rect),
    ("[\\", "/]", NodeShape::Rect),
    ("[", "]", NodeShape::Rect),
    ("(", ")", NodeShape::Round),
    ("{", "}", NodeShape::Diamond),
    (">", "]", NodeShape::Rect),
];

/// Un nodo: `id`, con forma y etiqueta opcionales.
fn node(r: &mut Reader) -> Option<(String, Option<(String, NodeShape)>)> {
    r.skip_space();
    let id: String = r.rest().chars().take_while(|c| is_id(*c)).collect();
    // Un guion dentro del nombre se admite si no empieza una flecha.
    if id.is_empty() {
        return None;
    }
    r.at += id.len();
    let mut shaped = None;
    for (open, close, shape) in SHAPES {
        if !r.rest().starts_with(open) {
            continue;
        }
        let body = &r.rest()[open.len()..];
        // Con comillas, la etiqueta acaba en la comilla que cierra.
        let end = if body.trim_start().starts_with('"') {
            let quote = body.find('"')?;
            let close_quote = body[quote + 1..].find('"')? + quote + 1;
            body[close_quote..].find(close)? + close_quote
        } else {
            body.find(close)?
        };
        shaped = Some((label(&body[..end]), *shape));
        r.at += open.len() + end + close.len();
        break;
    }
    // Clases como `A:::rojo`: no cambian el dibujo.
    if r.eat(":::") {
        let class: String = r
            .rest()
            .chars()
            .take_while(|c| is_id(*c) || *c == '-')
            .collect();
        r.at += class.len();
    }
    Some((id, shaped))
}

/// Una flecha: `-->`, `-.->`, `==>`, `---`, `--o`, `<-->`, `-- texto -->`, `-->|texto|`.
fn edge(r: &mut Reader) -> Option<(Stroke, Head, Head, Option<String>)> {
    r.skip_space();
    let tail = if r.eat("<") { Head::Arrow } else { Head::None };
    let run = |r: &mut Reader| {
        let len: usize = r
            .rest()
            .chars()
            .take_while(|c| matches!(c, '-' | '=' | '.' | '~'))
            .map(char::len_utf8)
            .sum();
        let s = r.rest()[..len].to_owned();
        r.at += len;
        s
    };
    let head = |r: &mut Reader| {
        if r.eat(">") {
            Head::Arrow
        } else {
            let next = r.rest().chars().nth(1);
            let free = next.is_none_or(|c| c.is_whitespace());
            if free && r.eat("o") {
                Head::Circle
            } else if free && r.eat("x") {
                Head::Cross
            } else {
                Head::None
            }
        }
    };
    let mut stroke = run(r);
    if stroke.chars().count() < 2 {
        return None;
    }
    let mut end = head(r);
    let mut text = None;
    // `-- texto -->`: el texto va entre dos trozos de flecha.
    if end == Head::None
        && matches!(stroke.as_str(), "--" | "-." | "==")
        && r.rest().starts_with(' ')
    {
        let rest = r.rest();
        let close = ["-->", "---", ".->", "-.-", "==>", "===", "--o", "--x"]
            .iter()
            .filter_map(|c| rest.find(c))
            .min()?;
        text = Some(label(&rest[..close]));
        r.at += close;
        stroke.push_str(&run(r));
        end = head(r);
    }
    r.skip_space();
    if r.eat("|") {
        let close = r.rest().find('|')?;
        text = Some(label(&r.rest()[..close]));
        r.at += close + 1;
    }
    let kind = if stroke.contains('~') {
        Stroke::Invisible
    } else if stroke.contains('.') {
        Stroke::Dotted
    } else if stroke.contains('=') {
        Stroke::Thick
    } else {
        Stroke::Solid
    };
    Some((kind, end, tail, text.filter(|t| !t.is_empty())))
}

fn flow(direction: Option<&str>, lines: &[&str]) -> Result<Flow, String> {
    let direction = match direction.unwrap_or("TD") {
        "TD" | "TB" => Direction::Down,
        "BT" => Direction::Up,
        "LR" => Direction::Right,
        "RL" => Direction::Left,
        other => return Err(format!("No se entiende la dirección «{other}»")),
    };
    let mut flow = Flow {
        direction,
        nodes: Vec::new(),
        edges: Vec::new(),
    };
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut add = |flow: &mut Flow, (id, shaped): (String, Option<(String, NodeShape)>)| {
        let i = *ids.entry(id.clone()).or_insert_with(|| {
            flow.nodes.push(Node {
                label: id.clone(),
                id,
                shape: NodeShape::Rect,
            });
            flow.nodes.len() - 1
        });
        if let Some((label, shape)) = shaped {
            flow.nodes[i].label = label;
            flow.nodes[i].shape = shape;
        }
        i
    };
    const SKIP: &[&str] = &[
        "classDef",
        "class",
        "style",
        "linkStyle",
        "click",
        "subgraph",
        "end",
        "direction",
    ];
    for (n, line) in lines.iter().enumerate() {
        for statement in statements(line) {
            let first = statement.split_whitespace().next().unwrap_or_default();
            if SKIP.contains(&first) {
                continue;
            }
            let wrong = || format!("No se entiende la línea {}: «{}»", n + 2, statement);
            let mut r = Reader {
                s: statement,
                at: 0,
            };
            let mut groups: Vec<Vec<usize>> = Vec::new();
            let mut links = Vec::new();
            loop {
                let mut group = vec![add(&mut flow, node(&mut r).ok_or_else(wrong)?)];
                loop {
                    r.skip_space();
                    if !r.eat("&") {
                        break;
                    }
                    group.push(add(&mut flow, node(&mut r).ok_or_else(wrong)?));
                }
                groups.push(group);
                if r.done() {
                    break;
                }
                links.push(edge(&mut r).ok_or_else(wrong)?);
            }
            for (k, (stroke, end, tail, label)) in links.into_iter().enumerate() {
                for &from in &groups[k] {
                    for &to in &groups[k + 1] {
                        flow.edges.push(Edge {
                            from,
                            to,
                            label: label.clone(),
                            stroke,
                            head: end,
                            tail,
                        });
                    }
                }
            }
            if flow.nodes.len() > MAX_NODES {
                return Err(format!("Tiene más de {MAX_NODES} nodos"));
            }
            if flow.edges.len() > MAX_EDGES {
                return Err(format!("Tiene más de {MAX_EDGES} flechas"));
            }
        }
    }
    if flow.nodes.is_empty() {
        return Err("El diagrama no tiene nodos".into());
    }
    Ok(flow)
}

fn node_size(node: &Node) -> (f32, f32) {
    let (tw, th) = text_size(&node.label);
    match node.shape {
        NodeShape::Diamond => {
            let w = (tw + 28.) * 1.45;
            let h = ((th + 20.) * 1.45).max(w * 0.5);
            (w, h)
        }
        NodeShape::Circle => {
            let d = (tw + 24.).max(th + 24.).max(48.);
            (d, d)
        }
        NodeShape::Hexagon => (tw + 48., th + 20.),
        _ => ((tw + 28.).max(64.), th + 20.),
    }
}

/// Punto del borde del nodo en la recta hacia `toward`.
fn clip(
    center: (f32, f32),
    (w, h): (f32, f32),
    shape: NodeShape,
    toward: (f32, f32),
) -> (f32, f32) {
    let (dx, dy) = (toward.0 - center.0, toward.1 - center.1);
    if dx.abs() < 0.01 && dy.abs() < 0.01 {
        return center;
    }
    let (hw, hh) = (w / 2., h / 2.);
    let t = match shape {
        NodeShape::Diamond => 1. / (dx.abs() / hw + dy.abs() / hh),
        NodeShape::Circle => hw / (dx * dx + dy * dy).sqrt(),
        _ => (hw / dx.abs().max(0.001)).min(hh / dy.abs().max(0.001)),
    };
    let t = t.min(1.);
    (center.0 + dx * t, center.1 + dy * t)
}

/// Colocación por capas: niveles, orden para cruzar poco y posiciones.
struct Layout {
    /// Centro y tamaño de cada vértice; los primeros son los nodos.
    pos: Vec<(f32, f32)>,
    size: Vec<(f32, f32)>,
    /// Recorrido de cada flecha, del origen al destino.
    paths: Vec<Vec<usize>>,
    width: f32,
    height: f32,
}

fn layout(flow: &Flow) -> Layout {
    let n = flow.nodes.len();
    let across = matches!(flow.direction, Direction::Right | Direction::Left);
    // En horizontal se coloca como en vertical, con ancho y alto cambiados.
    let mut size: Vec<(f32, f32)> = flow
        .nodes
        .iter()
        .map(|node| {
            let (w, h) = node_size(node);
            if across { (h, w) } else { (w, h) }
        })
        .collect();
    // Ciclos: las flechas que vuelven atrás se dan la vuelta solo para colocar.
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (k, e) in flow.edges.iter().enumerate() {
        if e.from != e.to {
            out[e.from].push(k);
        }
    }
    let mut reversed = vec![false; flow.edges.len()];
    let mut state = vec![0u8; n];
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        let mut stack = vec![(root, 0usize)];
        state[root] = 1;
        while let Some((v, i)) = stack.pop() {
            if let Some(&k) = out[v].get(i) {
                stack.push((v, i + 1));
                let w = flow.edges[k].to;
                match state[w] {
                    0 => {
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    1 => reversed[k] = true,
                    _ => {}
                }
            } else {
                state[v] = 2;
            }
        }
    }
    let links: Vec<(usize, usize, usize)> = flow
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| e.from != e.to)
        .map(|(k, e)| {
            if reversed[k] {
                (e.to, e.from, k)
            } else {
                (e.from, e.to, k)
            }
        })
        .collect();
    // Nivel: el camino más largo desde las raíces.
    let mut level = vec![0usize; n];
    let mut indegree = vec![0usize; n];
    for &(_, v, _) in &links {
        indegree[v] += 1;
    }
    let mut queue: Vec<usize> = (0..n).filter(|v| indegree[*v] == 0).collect();
    let mut head = 0;
    while head < queue.len() {
        let u = queue[head];
        head += 1;
        for &(a, b, _) in &links {
            if a == u {
                level[b] = level[b].max(level[u] + 1);
                indegree[b] -= 1;
                if indegree[b] == 0 {
                    queue.push(b);
                }
            }
        }
    }
    // Las flechas largas pasan por vértices de paso, uno por nivel.
    let mut layer_of = level.clone();
    let mut paths = vec![Vec::new(); flow.edges.len()];
    let mut adjacent: Vec<(usize, usize)> = Vec::new();
    for &(a, b, k) in &links {
        let mut path = vec![a];
        for l in level[a] + 1..level[b] {
            size.push((0., 0.));
            layer_of.push(l);
            path.push(size.len() - 1);
        }
        path.push(b);
        for pair in path.windows(2) {
            adjacent.push((pair[0], pair[1]));
        }
        if reversed[k] {
            path.reverse();
        }
        paths[k] = path;
    }
    for (k, e) in flow.edges.iter().enumerate() {
        if e.from == e.to {
            paths[k] = vec![e.from];
        }
    }
    let total = size.len();
    let depth = layer_of.iter().max().map_or(1, |m| m + 1);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); depth];
    for v in 0..total {
        layers[layer_of[v]].push(v);
    }
    let mut ups: Vec<Vec<usize>> = vec![Vec::new(); total];
    let mut downs: Vec<Vec<usize>> = vec![Vec::new(); total];
    for &(a, b) in &adjacent {
        downs[a].push(b);
        ups[b].push(a);
    }
    // Orden: baricentros, bajando y subiendo, y se queda el que menos cruza.
    let crossings = |layers: &Vec<Vec<usize>>| {
        let mut place = vec![0usize; total];
        for layer in layers {
            for (i, v) in layer.iter().enumerate() {
                place[*v] = i;
            }
        }
        let mut count = 0;
        for layer in layers {
            let pairs: Vec<(usize, usize)> = layer
                .iter()
                .flat_map(|a| downs[*a].iter().map(|b| (place[*a], place[*b])))
                .collect();
            for (i, p) in pairs.iter().enumerate() {
                for q in &pairs[i + 1..] {
                    if (p.0 < q.0 && p.1 > q.1) || (p.0 > q.0 && p.1 < q.1) {
                        count += 1;
                    }
                }
            }
        }
        count
    };
    let mut best = layers.clone();
    let mut fewest = crossings(&layers);
    for round in 0..8 {
        let down = round % 2 == 0;
        let order: Vec<usize> = if down {
            (1..depth).collect()
        } else {
            (0..depth.saturating_sub(1)).rev().collect()
        };
        for l in order {
            let other = if down { l - 1 } else { l + 1 };
            let mut place = vec![0f32; total];
            for (i, v) in layers[other].iter().enumerate() {
                place[*v] = i as f32;
            }
            let keys: Vec<(usize, f32)> = layers[l]
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let near = if down { &ups[*v] } else { &downs[*v] };
                    let key = if near.is_empty() {
                        i as f32
                    } else {
                        near.iter().map(|u| place[*u]).sum::<f32>() / near.len() as f32
                    };
                    (*v, key)
                })
                .collect();
            let mut sorted = keys;
            sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
            layers[l] = sorted.into_iter().map(|(v, _)| v).collect();
        }
        let now = crossings(&layers);
        if now < fewest {
            fewest = now;
            best = layers.clone();
        }
    }
    let layers = best;
    // Posición a lo ancho: cerca de los vecinos y sin pisarse.
    let gap = |a: usize, b: usize| {
        let dummy = |v: usize| v >= n;
        let sep = if dummy(a) || dummy(b) { 16. } else { 30. };
        (size[a].0 + size[b].0) / 2. + sep
    };
    let mut x = vec![0f32; total];
    for layer in &layers {
        let mut at = 0.;
        for (i, v) in layer.iter().enumerate() {
            if i > 0 {
                at += gap(layer[i - 1], *v);
            }
            x[*v] = at;
        }
    }
    for round in 0..10 {
        for layer in &layers {
            let mut want: Vec<f32> = layer
                .iter()
                .map(|v| {
                    let near: Vec<usize> = match round % 3 {
                        0 => ups[*v].clone(),
                        1 => downs[*v].clone(),
                        _ => ups[*v].iter().chain(&downs[*v]).copied().collect(),
                    };
                    if near.is_empty() {
                        x[*v]
                    } else {
                        near.iter().map(|u| x[*u]).sum::<f32>() / near.len() as f32
                    }
                })
                .collect();
            for i in 1..layer.len() {
                want[i] = want[i].max(want[i - 1] + gap(layer[i - 1], layer[i]));
            }
            for i in (0..layer.len().saturating_sub(1)).rev() {
                want[i] = want[i].min(want[i + 1] - gap(layer[i], layer[i + 1]));
            }
            for (i, v) in layer.iter().enumerate() {
                x[*v] = want[i];
            }
        }
    }
    let left = (0..total)
        .map(|v| x[v] - size[v].0 / 2.)
        .fold(f32::INFINITY, f32::min);
    let right = (0..total)
        .map(|v| x[v] + size[v].0 / 2.)
        .fold(f32::NEG_INFINITY, f32::max);
    // A lo largo: cada nivel tan alto como su nodo más alto.
    let labelled = flow.edges.iter().any(|e| e.label.is_some());
    let step = if labelled { 64. } else { 48. };
    let mut y = vec![0f32; total];
    let mut at = MARGIN;
    for layer in &layers {
        let tall = layer.iter().map(|v| size[*v].1).fold(0., f32::max);
        for v in layer {
            y[*v] = at + tall / 2.;
        }
        at += tall + step;
    }
    let (mut width, mut height) = (right - left + MARGIN * 2., at - step + MARGIN);
    let mut pos: Vec<(f32, f32)> = (0..total).map(|v| (x[v] - left + MARGIN, y[v])).collect();
    // Bucles sobre el mismo nodo: sitio a la derecha.
    if flow.edges.iter().any(|e| e.from == e.to) {
        if across {
            height += 28.;
        } else {
            width += 28.;
        }
    }
    if across {
        for (p, s) in pos.iter_mut().zip(size.iter_mut()) {
            *p = (p.1, p.0);
            *s = (s.1, s.0);
        }
        (width, height) = (height, width);
    }
    for p in &mut pos {
        match flow.direction {
            Direction::Up => p.1 = height - p.1,
            Direction::Left => p.0 = width - p.0,
            _ => {}
        }
    }
    Layout {
        pos,
        size,
        paths,
        width,
        height,
    }
}

fn flow_scene(flow: &Flow) -> Scene {
    let at = layout(flow);
    let mut shapes = Vec::new();
    let mut labels = Vec::new();
    let across = matches!(flow.direction, Direction::Right | Direction::Left);
    // Flechas entre los mismos dos nodos: una al lado de otra, no encima.
    let pair = |k: usize| {
        let path = &at.paths[k];
        (path.len() == 2).then(|| (path[0].min(path[1]), path[0].max(path[1])))
    };
    let mut siblings: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (k, edge) in flow.edges.iter().enumerate() {
        if let (Some(key), false) = (pair(k), edge.stroke == Stroke::Invisible) {
            siblings.entry(key).or_default().push(k);
        }
    }
    for (k, edge) in flow.edges.iter().enumerate() {
        if edge.stroke == Stroke::Invisible {
            continue;
        }
        let path = &at.paths[k];
        let mut points: Vec<(f32, f32)> = path.iter().map(|v| at.pos[*v]).collect();
        let mut centers = points.clone();
        // Lado hacia el que se aparta, para dejar allí también la etiqueta.
        let mut aside = None;
        if let Some(key) = pair(k) {
            let group = &siblings[&key];
            if group.len() > 1 {
                let place = group.iter().position(|j| *j == k).unwrap_or(0) as f32;
                let off = (place - (group.len() - 1) as f32 / 2.) * 18.;
                let (a, b) = (at.pos[key.0], at.pos[key.1]);
                let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt().max(0.01);
                let (nx, ny) = (-(b.1 - a.1) / len, (b.0 - a.0) / len);
                for p in &mut points {
                    *p = (p.0 + nx * off, p.1 + ny * off);
                }
                if off != 0. {
                    aside = Some((nx * off.signum(), ny * off.signum()));
                }
                centers = points.clone();
            }
        }
        let node = |v: usize| (at.pos[v], at.size[v], flow.nodes[v].shape);
        if path.len() == 1 {
            // Bucle: sale por un lado y vuelve.
            let ((cx, cy), (w, h), _) = node(path[0]);
            points = if across {
                let b = cy + h / 2.;
                vec![
                    (cx - 8., b),
                    (cx - 8., b + 20.),
                    (cx + 8., b + 20.),
                    (cx + 8., b),
                ]
            } else {
                let r = cx + w / 2.;
                vec![
                    (r, cy - 8.),
                    (r + 20., cy - 8.),
                    (r + 20., cy + 8.),
                    (r, cy + 8.),
                ]
            };
        } else {
            let (_, s, shape) = node(path[0]);
            points[0] = clip(centers[0], s, shape, points[1]);
            let last = points.len() - 1;
            let (_, s, shape) = node(path[last]);
            points[last] = clip(centers[last], s, shape, points[last - 1]);
        }
        let paint = Paint::Muted;
        let last = points.len() - 1;
        let end = head(
            &mut shapes,
            points[last - 1],
            points[last],
            edge.head,
            paint,
        );
        points[last] = end;
        let start = head(&mut shapes, points[1], points[0], edge.tail, paint);
        points[0] = start;
        let width = if edge.stroke == Stroke::Thick {
            3.
        } else {
            1.5
        };
        if edge.stroke == Stroke::Dotted {
            dashes(&mut shapes, &points, width, paint);
        } else {
            shapes.push(Shape::Line {
                points: points.clone(),
                width,
                paint,
            });
        }
        if let Some(text) = &edge.label {
            // A mitad de recorrido, sobre un fondo que tapa la línea.
            let lengths: Vec<f32> = points
                .windows(2)
                .map(|p| ((p[1].0 - p[0].0).powi(2) + (p[1].1 - p[0].1).powi(2)).sqrt())
                .collect();
            let mut half = lengths.iter().sum::<f32>() / 2.;
            let mut mid = points[0];
            for (i, len) in lengths.iter().enumerate() {
                if half <= *len {
                    let t = if *len > 0. { half / len } else { 0. };
                    let (a, b) = (points[i], points[i + 1]);
                    mid = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                    break;
                }
                half -= len;
            }
            let (tw, th) = text_size(text);
            let size = 12.;
            let (tw, th) = (tw * size / FONT, th * size / FONT);
            if let Some((nx, ny)) = aside {
                let reach = nx.abs() * tw / 2. + ny.abs() * th / 2. + 5.;
                mid = (mid.0 + nx * reach, mid.1 + ny * reach);
            }
            labels.push(Shape::Rect {
                x: mid.0 - tw / 2. - 4.,
                y: mid.1 - th / 2. - 2.,
                w: tw + 8.,
                h: th + 4.,
                radius: 3.,
                paint: Paint::Surface,
            });
            centered(&mut labels, text, mid.0, mid.1, size, Paint::Muted);
        }
    }
    shapes.extend(labels);
    for (v, node) in flow.nodes.iter().enumerate() {
        let ((cx, cy), (w, h)) = (at.pos[v], at.size[v]);
        let (x, y) = (cx - w / 2., cy - h / 2.);
        let b = 1.25;
        match node.shape {
            NodeShape::Diamond | NodeShape::Hexagon => {
                let corners = |inset: f32| -> Vec<(f32, f32)> {
                    let (hw, hh) = (w / 2. - inset, h / 2. - inset);
                    if node.shape == NodeShape::Diamond {
                        vec![(cx, cy - hh), (cx + hw, cy), (cx, cy + hh), (cx - hw, cy)]
                    } else {
                        let k = (h / 2.).min(w / 4.) - inset * 0.4;
                        vec![
                            (cx - hw, cy),
                            (cx - hw + k, cy - hh),
                            (cx + hw - k, cy - hh),
                            (cx + hw, cy),
                            (cx + hw - k, cy + hh),
                            (cx - hw + k, cy + hh),
                        ]
                    }
                };
                shapes.push(Shape::Polygon {
                    points: corners(0.),
                    paint: Paint::Border,
                    opacity: 1.,
                });
                shapes.push(Shape::Polygon {
                    points: corners(b * 1.6),
                    paint: Paint::Node,
                    opacity: 1.,
                });
            }
            shape => {
                let radius = match shape {
                    NodeShape::Round => 10.,
                    NodeShape::Stadium | NodeShape::Circle => h / 2.,
                    _ => 4.,
                };
                shapes.push(Shape::Rect {
                    x,
                    y,
                    w,
                    h,
                    radius,
                    paint: Paint::Border,
                });
                shapes.push(Shape::Rect {
                    x: x + b,
                    y: y + b,
                    w: w - b * 2.,
                    h: h - b * 2.,
                    radius: (radius - b).max(0.),
                    paint: Paint::Node,
                });
            }
        }
        centered(&mut shapes, &node.label, cx, cy, FONT, Paint::Text);
    }
    Scene {
        width: at.width,
        height: at.height,
        shapes,
    }
}

// --- Diagramas de secuencia ------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Message {
        from: usize,
        to: usize,
        text: String,
        dashed: bool,
        head: Head,
    },
    Note {
        first: usize,
        last: usize,
        side: Side,
        text: String,
    },
    Open {
        kind: String,
        text: String,
        drawn: bool,
    },
    Else(String),
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Left,
    Right,
    Over,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sequence {
    pub actors: Vec<(String, String)>,
    pub steps: Vec<Step>,
    pub numbered: bool,
}

const ARROWS: &[(&str, bool, Head)] = &[
    ("<<-->>", true, Head::Arrow),
    ("<<->>", false, Head::Arrow),
    ("-->>", true, Head::Arrow),
    ("->>", false, Head::Arrow),
    ("--x", true, Head::Cross),
    ("-x", false, Head::Cross),
    ("--)", true, Head::Arrow),
    ("-)", false, Head::Arrow),
    ("-->", true, Head::None),
    ("->", false, Head::None),
];

fn sequence(lines: &[&str]) -> Result<Sequence, String> {
    let mut seq = Sequence::default();
    let actor = |seq: &mut Sequence, id: &str| -> usize {
        let id = id.trim();
        if let Some(i) = seq.actors.iter().position(|(a, _)| a == id) {
            return i;
        }
        seq.actors.push((id.to_owned(), id.to_owned()));
        seq.actors.len() - 1
    };
    let mut open = 0usize;
    for (n, line) in lines.iter().enumerate() {
        let wrong = || format!("No se entiende la línea {}: «{}»", n + 2, line);
        let (first, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match first.to_lowercase().as_str() {
            "participant" | "actor" => {
                let (id, name) = match rest.split_once(" as ") {
                    Some((id, name)) => (id.trim(), label(name)),
                    None => (rest, label(rest)),
                };
                let i = actor(&mut seq, id);
                seq.actors[i].1 = name;
                continue;
            }
            "autonumber" => {
                seq.numbered = true;
                continue;
            }
            "activate" | "deactivate" | "title" | "create" | "destroy" | "links" | "link" => {
                continue;
            }
            "note" => {
                let (place, text) = rest.split_once(':').ok_or_else(wrong)?;
                let place = place.trim();
                let lower = place.to_lowercase();
                let (side, who) = if let Some(who) = lower.strip_prefix("left of") {
                    (Side::Left, &place[place.len() - who.len()..])
                } else if let Some(who) = lower.strip_prefix("right of") {
                    (Side::Right, &place[place.len() - who.len()..])
                } else if let Some(who) = lower.strip_prefix("over") {
                    (Side::Over, &place[place.len() - who.len()..])
                } else {
                    return Err(wrong());
                };
                let mut who = who.split(',').map(|a| actor(&mut seq, a));
                let a = who.next().ok_or_else(wrong)?;
                let b = who.next().unwrap_or(a);
                seq.steps.push(Step::Note {
                    first: a.min(b),
                    last: a.max(b),
                    side,
                    text: label(text),
                });
                continue;
            }
            kind @ ("loop" | "alt" | "opt" | "par" | "critical" | "break" | "rect" | "box") => {
                open += 1;
                seq.steps.push(Step::Open {
                    kind: kind.to_owned(),
                    text: if matches!(kind, "rect" | "box") {
                        String::new()
                    } else {
                        label(rest)
                    },
                    drawn: !matches!(kind, "rect" | "box"),
                });
                continue;
            }
            "else" | "and" | "option" => {
                if open == 0 {
                    return Err(wrong());
                }
                seq.steps.push(Step::Else(label(rest)));
                continue;
            }
            "end" => {
                if open == 0 {
                    return Err(wrong());
                }
                open -= 1;
                seq.steps.push(Step::End);
                continue;
            }
            _ => {}
        }
        // Un mensaje: `A->>B: texto`.
        let found = (0..line.len())
            .filter(|i| line.is_char_boundary(*i))
            .find_map(|i| {
                ARROWS
                    .iter()
                    .find(|(arrow, ..)| line[i..].starts_with(arrow))
                    .map(|found| (i, found))
            });
        let Some((i, (arrow, dashed, head))) = found else {
            return Err(wrong());
        };
        let from = line[..i].trim();
        let after = &line[i + arrow.len()..];
        let (to, text) = after.split_once(':').unwrap_or((after, ""));
        let to = to.trim().trim_start_matches(['+', '-']).trim();
        if from.is_empty() || to.is_empty() {
            return Err(wrong());
        }
        let (from, to) = (actor(&mut seq, from), actor(&mut seq, to));
        seq.steps.push(Step::Message {
            from,
            to,
            text: label(text),
            dashed: *dashed,
            head: *head,
        });
        if seq.actors.len() > 40 {
            return Err("Tiene más de 40 participantes".into());
        }
    }
    if open > 0 {
        return Err("Falta un «end»".into());
    }
    if seq.actors.is_empty() {
        return Err("El diagrama no tiene participantes".into());
    }
    Ok(seq)
}

fn sequence_scene(seq: &Sequence) -> Scene {
    let mut shapes = Vec::new();
    let small = 12.;
    let width = |s: &str| text_size(s).0 * small / FONT;
    let boxes: Vec<f32> = seq
        .actors
        .iter()
        .map(|(_, name)| (text_size(name).0 + 28.).max(90.))
        .collect();
    let box_h = seq
        .actors
        .iter()
        .map(|(_, name)| text_size(name).1 + 16.)
        .fold(34., f32::max);
    // Columnas: separadas lo bastante para los mensajes entre ellas.
    let mut x: Vec<f32> = Vec::new();
    for (i, w) in boxes.iter().enumerate() {
        let at = match i {
            0 => MARGIN + w / 2.,
            _ => x[i - 1] + (boxes[i - 1] + w) / 2. + 30.,
        };
        x.push(at);
    }
    let mut number = 0;
    let numbered = |n: &mut usize, text: &str| {
        if seq.numbered {
            *n += 1;
            format!("{n}. {text}")
        } else {
            text.to_owned()
        }
    };
    let mut extra_right: f32 = 0.;
    let mut needs: Vec<(usize, usize, f32)> = Vec::new();
    {
        let mut n = 0;
        for step in &seq.steps {
            match step {
                Step::Message { from, to, text, .. } => {
                    let need = width(&numbered(&mut n, text)) + 30.;
                    if from == to {
                        if *from + 1 < x.len() {
                            needs.push((*from, *from + 1, need + 30.));
                        } else {
                            extra_right = extra_right.max(need + 30.);
                        }
                    } else {
                        needs.push(((*from).min(*to), (*from).max(*to), need));
                    }
                }
                Step::Note {
                    first,
                    last,
                    side,
                    text,
                } => {
                    let need = width(text) + 24.;
                    match side {
                        Side::Over if first != last => needs.push((*first, *last, need - 20.)),
                        Side::Right if *first + 1 < x.len() => {
                            needs.push((*first, *first + 1, need + 16.))
                        }
                        Side::Left if *first > 0 => needs.push((*first - 1, *first, need + 16.)),
                        Side::Right => extra_right = extra_right.max(need + 10.),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
    needs.sort_by_key(|(_, b, _)| *b);
    for (a, b, need) in needs {
        let now = x[b] - x[a];
        if now < need {
            for c in &mut x[b..] {
                *c += need - now;
            }
        }
    }
    // Las notas a la izquierda de la primera columna necesitan margen.
    let left_room = seq
        .steps
        .iter()
        .filter_map(|s| match s {
            Step::Note {
                first: 0,
                side: Side::Left,
                text,
                ..
            } => Some(width(text) + 34.),
            _ => None,
        })
        .fold(0., f32::max);
    let shift = (left_room - (x[0] - MARGIN)).max(0.);
    x.iter_mut().for_each(|c| *c += shift);
    let actor_box = |shapes: &mut Vec<Shape>, i: usize, top: f32| {
        let (w, cx) = (boxes[i], x[i]);
        shapes.push(Shape::Rect {
            x: cx - w / 2.,
            y: top,
            w,
            h: box_h,
            radius: 5.,
            paint: Paint::Border,
        });
        shapes.push(Shape::Rect {
            x: cx - w / 2. + 1.25,
            y: top + 1.25,
            w: w - 2.5,
            h: box_h - 2.5,
            radius: 3.75,
            paint: Paint::Node,
        });
        centered(
            shapes,
            &seq.actors[i].1,
            cx,
            top + box_h / 2.,
            FONT,
            Paint::Text,
        );
    };
    let mut y = box_h + 20.;
    let mut lines = Vec::new();
    // Marcos abiertos: tipo, texto, dónde empieza, columnas que toca y sus «else».
    struct Frame {
        kind: String,
        text: String,
        top: f32,
        span: Option<(usize, usize)>,
        breaks: Vec<(f32, String)>,
        drawn: bool,
        /// Hasta dónde llega lo de dentro por la derecha.
        reach: f32,
    }
    let mut frames: Vec<Frame> = Vec::new();
    let touch = |frames: &mut Vec<Frame>, a: usize, b: usize| {
        for f in frames.iter_mut() {
            f.span = Some(match f.span {
                Some((lo, hi)) => (lo.min(a), hi.max(b)),
                None => (a, b),
            });
        }
    };
    for step in &seq.steps {
        match step {
            Step::Message {
                from,
                to,
                text,
                dashed,
                head: kind,
            } => {
                let text = numbered(&mut number, text);
                touch(&mut frames, (*from).min(*to), (*from).max(*to));
                let paint = Paint::Text;
                if from == to {
                    let cx = x[*from];
                    lines.push(text_at(&text, cx + 8., y + 12., small, Anchor::Start));
                    let reach = cx + 8. + width(&text) + 8.;
                    frames.iter_mut().for_each(|f| f.reach = f.reach.max(reach));
                    let mut points = vec![
                        (cx, y + 20.),
                        (cx + 30., y + 20.),
                        (cx + 30., y + 36.),
                        (cx, y + 36.),
                    ];
                    let end = head(&mut lines, points[2], points[3], *kind, paint);
                    points[3] = end;
                    if *dashed {
                        dashes(&mut lines, &points, 1.25, paint);
                    } else {
                        lines.push(Shape::Line {
                            points,
                            width: 1.25,
                            paint,
                        });
                    }
                    y += 52.;
                } else {
                    let (a, b) = (x[*from], x[*to]);
                    lines.push(text_at(&text, (a + b) / 2., y + 12., small, Anchor::Middle));
                    let line_y = y + 22.;
                    let end = head(&mut lines, (a, line_y), (b, line_y), *kind, paint);
                    let points = vec![(a, line_y), end];
                    if *dashed {
                        dashes(&mut lines, &points, 1.25, paint);
                    } else {
                        lines.push(Shape::Line {
                            points,
                            width: 1.25,
                            paint,
                        });
                    }
                    y += 38.;
                }
            }
            Step::Note {
                first,
                last,
                side,
                text,
            } => {
                touch(&mut frames, *first, *last);
                let (tw, th) = text_size(text);
                let (tw, th) = (tw * small / FONT, th * small / FONT);
                let w = tw + 20.;
                let (left, w) = match side {
                    Side::Over if first != last => {
                        let (a, b) = (x[*first] - 24., x[*last] + 24.);
                        (a, (b - a).max(w))
                    }
                    Side::Over => (x[*first] - w / 2., w),
                    Side::Right => (x[*first] + 10., w),
                    Side::Left => (x[*first] - 10. - w, w),
                };
                let h = th + 12.;
                let top = y + 4.;
                lines.push(Shape::Polygon {
                    points: vec![
                        (left, top),
                        (left + w, top),
                        (left + w, top + h),
                        (left, top + h),
                    ],
                    paint: Paint::Series(5),
                    opacity: 0.22,
                });
                centered(
                    &mut lines,
                    text,
                    left + w / 2.,
                    top + h / 2.,
                    small,
                    Paint::Text,
                );
                y += h + 16.;
            }
            Step::Open { kind, text, drawn } => {
                frames.push(Frame {
                    kind: kind.clone(),
                    text: text.clone(),
                    top: y + 4.,
                    span: None,
                    breaks: Vec::new(),
                    drawn: *drawn,
                    reach: 0.,
                });
                y += if *drawn { 30. } else { 8. };
            }
            Step::Else(text) => {
                if let Some(f) = frames.last_mut() {
                    f.breaks.push((y + 4., text.clone()));
                }
                y += 26.;
            }
            Step::End => {
                let Some(f) = frames.pop() else { continue };
                let bottom = y + 4.;
                y += 14.;
                if !f.drawn {
                    continue;
                }
                let depth = frames.len() as f32 * 6.;
                let (lo, hi) = f.span.unwrap_or((0, x.len() - 1));
                let left = x[lo] - boxes[lo] / 2. - 4. + depth;
                let right = (x[hi] + boxes[hi] / 2. + 4.).max(f.reach) - depth;
                let paint = Paint::Border;
                lines.push(Shape::Line {
                    points: vec![
                        (left, f.top),
                        (right, f.top),
                        (right, bottom),
                        (left, bottom),
                        (left, f.top),
                    ],
                    width: 1.,
                    paint,
                });
                lines.push(Shape::Rect {
                    x: left,
                    y: f.top,
                    w: estimate(&f.kind, 11.) + 14.,
                    h: 18.,
                    radius: 0.,
                    paint: Paint::Node,
                });
                lines.push(text(
                    &f.kind,
                    left + 7.,
                    f.top + 13.,
                    11.,
                    Anchor::Start,
                    Paint::Text,
                    true,
                ));
                if !f.text.is_empty() {
                    let at = left + estimate(&f.kind, 11.) + 22.;
                    lines.push(text(
                        &format!("[{}]", f.text.replace('\n', " ")),
                        at,
                        f.top + 13.,
                        11.,
                        Anchor::Start,
                        Paint::Muted,
                        false,
                    ));
                }
                for (at, label) in f.breaks {
                    dashes(&mut lines, &[(left, at), (right, at)], 1., paint);
                    if !label.is_empty() {
                        lines.push(text(
                            &format!("[{}]", label.replace('\n', " ")),
                            left + 8.,
                            at + 14.,
                            11.,
                            Anchor::Start,
                            Paint::Muted,
                            false,
                        ));
                    }
                }
            }
        }
    }
    let bottom = y + 8.;
    for (i, cx) in x.iter().enumerate() {
        dashes(
            &mut shapes,
            &[(*cx, box_h), (*cx, bottom)],
            1.,
            Paint::Border,
        );
        actor_box(&mut shapes, i, 0.);
        actor_box(&mut shapes, i, bottom);
    }
    shapes.extend(lines);
    let last = x.len() - 1;
    let width = (x[last] + boxes[last] / 2.).max(x[last] + extra_right) + MARGIN;
    Scene {
        width,
        height: bottom + box_h + 2.,
        shapes,
    }
}

fn text_at(s: &str, x: f32, y: f32, size: f32, anchor: Anchor) -> Shape {
    text(
        &s.replace('\n', " "),
        x,
        y,
        size,
        anchor,
        Paint::Text,
        false,
    )
}

// --- Circulares ------------------------------------------------------------------------

fn pie(head: &str, lines: &[&str]) -> Result<Diagram, String> {
    let mut title = head
        .split_once("title")
        .map(|(_, t)| label(t))
        .filter(|t| !t.is_empty());
    let mut data = chart::Data {
        labels: Vec::new(),
        series: vec![chart::Series {
            name: String::new(),
            values: Vec::new(),
            unit: chart::Unit::default(),
        }],
    };
    for (n, line) in lines.iter().enumerate() {
        if let Some(t) = line.strip_prefix("title") {
            title = Some(label(t));
            continue;
        }
        if *line == "showData" {
            continue;
        }
        let wrong = || format!("No se entiende la línea {}: «{}»", n + 2, line);
        let (name, value) = line.rsplit_once(':').ok_or_else(wrong)?;
        let value = value.trim().parse::<f64>().map_err(|_| wrong())?;
        if value < 0. {
            return Err(wrong());
        }
        data.labels.push(label(name));
        data.series[0].values.push(Some(value));
    }
    if data.labels.is_empty() {
        return Err("El diagrama no tiene porciones".into());
    }
    Ok(Diagram::Pie { title, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow_of(text: &str) -> Flow {
        match parse(text) {
            Ok(Diagram::Flow(flow)) => flow,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn flowcharts_read_nodes_shapes_and_arrows() {
        let flow = flow_of(
            "flowchart LR\n  A[Inicio] --> B{¿Sigue?}\n  B -- sí --> C((Fin))\n  B -.->|no| A\n  C ==> D([Otra]) & E\n  %% comentario\n  classDef rojo fill:#f00;\n  E --- F[\"con «comillas»\"]",
        );
        assert_eq!(flow.direction, Direction::Right);
        let names: Vec<_> = flow.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(names, ["A", "B", "C", "D", "E", "F"]);
        assert_eq!(flow.nodes[1].shape, NodeShape::Diamond);
        assert_eq!(flow.nodes[2].shape, NodeShape::Circle);
        assert_eq!(flow.nodes[3].shape, NodeShape::Stadium);
        assert_eq!(flow.nodes[5].label, "con «comillas»");
        assert_eq!(flow.edges.len(), 6);
        assert_eq!(flow.edges[1].label.as_deref(), Some("sí"));
        assert_eq!(flow.edges[2].stroke, Stroke::Dotted);
        assert_eq!(flow.edges[2].label.as_deref(), Some("no"));
        assert_eq!((flow.edges[3].stroke, flow.edges[4].to), (Stroke::Thick, 4));
        assert_eq!(flow.edges[5].head, Head::None);
    }

    #[test]
    fn statements_split_by_semicolons_and_chains() {
        let flow = flow_of("graph TD; A-->B; B-->C-->D");
        assert_eq!(flow.nodes.len(), 4);
        assert_eq!(flow.edges.len(), 3);
        let flow = flow_of("graph TD\nA --o B\nA --x C\nA <--> D");
        let heads: Vec<_> = flow.edges.iter().map(|e| (e.head, e.tail)).collect();
        assert_eq!(
            heads,
            [
                (Head::Circle, Head::None),
                (Head::Cross, Head::None),
                (Head::Arrow, Head::Arrow)
            ]
        );
    }

    #[test]
    fn what_is_not_understood_is_an_error() {
        assert!(parse("").is_err());
        assert!(
            parse("classDiagram\nA <|-- B")
                .unwrap_err()
                .contains("classDiagram")
        );
        assert!(parse("graph XY\nA-->B").is_err());
        assert!(parse("graph TD\nA -->").unwrap_err().contains("línea 2"));
        assert!(
            parse("sequenceDiagram\nloop siempre\nA->>B: hola")
                .unwrap_err()
                .contains("end")
        );
        assert!(parse("pie\n\"a\" : x").is_err());
        let many: String = (0..=MAX_NODES)
            .map(|i| format!("n{i} --> n{}\n", i + 1))
            .collect();
        assert!(
            parse(&format!("graph TD\n{many}"))
                .unwrap_err()
                .contains("nodos")
        );
    }

    fn overlaps(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
        a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
    }

    #[test]
    fn the_layout_keeps_nodes_apart_and_inside() {
        for dir in ["TD", "LR", "BT", "RL"] {
            let flow = flow_of(&format!(
                "flowchart {dir}\nA-->B & C & D\nB-->E\nC-->E\nD-->F-->A\nE-->F\nA-->F\nG"
            ));
            let at = layout(&flow);
            let boxes: Vec<_> = (0..flow.nodes.len())
                .map(|v| {
                    let ((cx, cy), (w, h)) = (at.pos[v], at.size[v]);
                    (cx - w / 2., cy - h / 2., w, h)
                })
                .collect();
            for (i, a) in boxes.iter().enumerate() {
                assert!(a.0 >= -0.5 && a.1 >= -0.5, "{dir} {a:?}");
                assert!(
                    a.0 + a.2 <= at.width + 0.5 && a.1 + a.3 <= at.height + 0.5,
                    "{dir}"
                );
                for b in &boxes[i + 1..] {
                    assert!(!overlaps(*a, *b), "{dir} {a:?} {b:?}");
                }
            }
            // Sin ciclos, cada flecha baja de nivel en la dirección pedida.
            let (a, b) = (at.pos[1], at.pos[4]);
            match dir {
                "TD" => assert!(a.1 < b.1),
                "BT" => assert!(a.1 > b.1),
                "LR" => assert!(a.0 < b.0),
                _ => assert!(a.0 > b.0),
            }
        }
    }

    #[test]
    fn sequences_read_messages_notes_and_blocks() {
        let text = "sequenceDiagram\n  autonumber\n  participant A as Ana\n  actor B\n  A->>B: Hola\n  B-->>A: Adiós\n  A->>A: Pienso\n  Note over A,B: Juntos\n  Note right of B: Solo\n  loop Cada día\n    A-xB: Falla\n  else\n    A-)C: Nuevo\n  end";
        let Ok(Diagram::Sequence(seq)) = parse(text) else {
            panic!()
        };
        assert!(seq.numbered);
        assert_eq!(seq.actors[0], ("A".into(), "Ana".into()));
        assert_eq!(seq.actors.len(), 3);
        assert!(matches!(
            &seq.steps[1],
            Step::Message {
                dashed: true,
                head: Head::Arrow,
                ..
            }
        ));
        assert!(matches!(
            &seq.steps[3],
            Step::Note {
                first: 0,
                last: 1,
                side: Side::Over,
                ..
            }
        ));
        assert!(matches!(
            &seq.steps[6],
            Step::Message {
                head: Head::Cross,
                ..
            }
        ));
        let scene = scene(&Diagram::Sequence(seq));
        assert!(scene.width > 200. && scene.height > 200.);
        let texts: Vec<_> = scene
            .shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            texts.contains(&"1. Hola") && texts.contains(&"loop") && texts.contains(&"[Cada día]")
        );
    }

    #[test]
    fn pies_read_titles_and_slices() {
        let Ok(Diagram::Pie { title, data }) =
            parse("pie showData title Mascotas\n  \"Perros\" : 386\n  \"Gatos\" : 85.5")
        else {
            panic!()
        };
        assert_eq!(title.as_deref(), Some("Mascotas"));
        assert_eq!(data.labels, ["Perros", "Gatos"]);
        assert_eq!(data.series[0].values, [Some(386.), Some(85.5)]);
    }

    #[test]
    fn every_scene_stays_inside_its_size() {
        let samples = [
            "graph TD\nA[Un texto bastante largo que se parte en varias líneas] --> B\nB --> B\nB -->|vuelve| A",
            "flowchart LR\nA --> B --> C\nA --> C\nC -.-> A",
            "sequenceDiagram\nNote left of A: Al margen\nA->>B: Mensaje muy largo entre dos columnas\nB->>B: Yo",
            "pie title Uno\n\"a\": 1",
        ];
        for sample in samples {
            let scene = render_ok(sample);
            for shape in &scene.shapes {
                let points: Vec<(f32, f32)> = match shape {
                    Shape::Rect { x, y, w, h, .. } => vec![(*x, *y), (x + w, y + h)],
                    Shape::Line { points, .. } | Shape::Polygon { points, .. } => points.clone(),
                    Shape::Text { x, y, .. } => vec![(*x, *y)],
                };
                for (x, y) in points {
                    assert!(x.is_finite() && y.is_finite());
                    assert!(
                        (-1.0..=scene.width + 1.).contains(&x),
                        "{sample}: x {x} de {}",
                        scene.width
                    );
                    assert!(
                        (-1.0..=scene.height + 1.).contains(&y),
                        "{sample}: y {y} de {}",
                        scene.height
                    );
                }
            }
        }
    }

    fn render_ok(text: &str) -> Scene {
        cached(text).as_ref().clone().unwrap()
    }

    #[test]
    fn scenes_shrink_to_fit_but_never_grow() {
        let scene = render_ok("graph LR\nA-->B-->C-->D-->E-->F-->G-->H");
        let wide = scene.width;
        let fitted = scene.clone().fit(wide / 2.);
        assert!((fitted.width - wide / 2.).abs() < 0.01);
        assert_eq!(scene.clone().fit(wide * 2.).width, wide);
    }
}
