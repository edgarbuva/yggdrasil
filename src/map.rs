//! Mapa de nodos: las notas, sus enlaces y dónde ponerlas. Aquí solo hay lógica; la vista
//! está en `workspace/mapping.rs`.
//!
//! La colocación es por fuerzas: los enlaces atraen, las notas cercanas se repelen y todo
//! tiende suavemente al centro. La repulsión solo mira las notas de las celdas vecinas de una
//! rejilla, así que no compara todas con todas. La energía baja en cada paso hasta que se
//! detiene: sin movimiento no se gasta procesador.
use crate::links::{self, Graph, Id};
use crate::workspace::palette::fold;
use std::{collections::HashMap, sync::Arc};

/// Largo de reposo de un enlace.
const LINK: f32 = 46.;
/// Repulsión entre notas: negativa empuja.
const CHARGE: f32 = -110.;
/// Más allá de esta distancia dos notas ya no se repelen. También es el lado de la celda.
const REACH: f32 = 160.;
/// Atracción hacia el centro, para que los grupos sueltos no se alejen.
const GRAVITY: f32 = 0.03;
/// Parte de la velocidad que se pierde en cada paso.
const FRICTION: f32 = 0.4;
/// Con esta energía se da por quieto. Con `DECAY` se llega en unos 300 pasos.
const ALPHA_MIN: f32 = 0.001;
const DECAY: f32 = 0.0228;

pub type Point = [f32; 2];

/// Notas y enlaces numerados, listos para colocar y dibujar.
#[derive(Default)]
pub struct Model {
    /// Ordenadas, para buscar por nombre de ruta.
    pub ids: Vec<Id>,
    /// Carpeta de primer nivel de cada nota, como índice en `folders`.
    pub folder: Vec<u16>,
    /// «» es la raíz de la bóveda. Ordenadas.
    pub folders: Vec<Arc<str>>,
    /// Color de cada nota: el de su carpeta en la bóveda entera, para que no cambie al filtrar.
    pub tint: Vec<u16>,
    /// Sin dirección: cada pareja una vez, con el menor primero.
    pub edges: Vec<(u32, u32)>,
    pub degree: Vec<u32>,
    /// Vecinos de cada nota: `adjacent[start[i]..start[i + 1]]`.
    start: Vec<u32>,
    adjacent: Vec<u32>,
}

/// Radio de una nota en pantalla: crece con los enlaces y algo con el acercamiento.
pub fn radius(degree: u32, zoom: f32) -> f32 {
    let base = (2.5 + (degree as f32).sqrt() * 1.3).min(11.);
    base * zoom.sqrt().clamp(0.45, 1.6)
}

/// Carpeta de primer nivel de una nota. Las etiquetas van todas juntas, en «#».
pub fn top(id: &str) -> &str {
    if is_tag(id) {
        return "#";
    }
    id.split_once('/').map_or("", |(first, _)| first)
}

/// Los nodos de etiqueta se llaman como ella, con la almohadilla: ninguna nota empieza así.
pub fn is_tag(id: &str) -> bool {
    id.starts_with('#')
}

impl Model {
    pub fn build(graph: &Graph) -> Model {
        let mut ids: Vec<Id> = graph.ids().cloned().collect();
        // Cada etiqueta es un nodo más, unido a las notas que la llevan.
        let mut tags: HashMap<String, Id> = HashMap::new();
        let mut edges = graph.edges();
        for id in graph.ids() {
            for tag in graph.tags_of(id) {
                let node = tags
                    .entry(tag.to_lowercase())
                    .or_insert_with(|| Id::from(format!("#{tag}")))
                    .clone();
                edges.push((id.clone(), node));
            }
        }
        ids.extend(tags.into_values());
        ids.sort_unstable();
        let index: HashMap<&str, u32> = ids
            .iter()
            .enumerate()
            .map(|(n, id)| (&**id, n as u32))
            .collect();
        let pairs = edges
            .iter()
            .filter_map(|(a, b)| {
                let (a, b) = (*index.get(&**a)?, *index.get(&**b)?);
                Some((a.min(b), a.max(b)))
            })
            .collect();
        drop(index);
        Self::from_parts(ids, pairs)
    }

    pub(crate) fn from_parts(ids: Vec<Id>, mut edges: Vec<(u32, u32)>) -> Model {
        edges.retain(|(a, b)| a != b);
        edges.sort_unstable();
        edges.dedup();
        let mut folders: Vec<Arc<str>> = ids.iter().map(|id| Arc::from(top(id))).collect();
        folders.sort_unstable();
        folders.dedup();
        let folder: Vec<u16> = ids
            .iter()
            .map(|id| {
                folders
                    .binary_search_by(|f| (**f).cmp(top(id)))
                    .unwrap_or(0) as u16
            })
            .collect();
        let mut degree = vec![0u32; ids.len()];
        for &(a, b) in &edges {
            degree[a as usize] += 1;
            degree[b as usize] += 1;
        }
        let mut start = Vec::with_capacity(ids.len() + 1);
        let mut total = 0;
        start.push(0);
        for d in &degree {
            total += d;
            start.push(total);
        }
        let mut fill = start.clone();
        let mut adjacent = vec![0u32; total as usize];
        for &(a, b) in &edges {
            for (from, to) in [(a, b), (b, a)] {
                adjacent[fill[from as usize] as usize] = to;
                fill[from as usize] += 1;
            }
        }
        Model {
            ids,
            tint: folder.clone(),
            folder,
            folders,
            edges,
            degree,
            start,
            adjacent,
        }
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn find(&self, id: &str) -> Option<u32> {
        self.ids
            .binary_search_by(|other| (**other).cmp(id))
            .ok()
            .map(|n| n as u32)
    }

    pub fn neighbors(&self, node: u32) -> &[u32] {
        let n = node as usize;
        &self.adjacent[self.start[n] as usize..self.start[n + 1] as usize]
    }

    /// Solo las notas que cumplen `keep`, con los enlaces entre ellas.
    pub fn subset(&self, keep: impl Fn(u32) -> bool) -> Model {
        let mut map = vec![u32::MAX; self.len()];
        let (mut ids, mut tint) = (vec![], vec![]);
        for n in 0..self.len() as u32 {
            if keep(n) {
                map[n as usize] = ids.len() as u32;
                ids.push(self.ids[n as usize].clone());
                tint.push(self.tint[n as usize]);
            }
        }
        let edges = self
            .edges
            .iter()
            .filter_map(|&(a, b)| {
                let (a, b) = (map[a as usize], map[b as usize]);
                (a != u32::MAX && b != u32::MAX).then_some((a, b))
            })
            .collect();
        Model {
            tint,
            ..Self::from_parts(ids, edges)
        }
    }

    /// La nota y las que enlazan con ella o a las que enlaza.
    pub fn around(&self, center: u32) -> Vec<bool> {
        let mut keep = vec![false; self.len()];
        keep[center as usize] = true;
        for &n in self.neighbors(center) {
            keep[n as usize] = true;
        }
        keep
    }

    /// Notas cuyo nombre contiene `query`, sin distinguir mayúsculas ni tildes. Las que
    /// empiezan así van primero.
    pub fn search(&self, query: &str) -> Vec<u32> {
        let query: String = query
            .trim()
            .chars()
            .flat_map(char::to_lowercase)
            .map(fold)
            .collect();
        if query.is_empty() {
            return vec![];
        }
        let mut hits: Vec<(bool, u32)> = self
            .ids
            .iter()
            .enumerate()
            .filter_map(|(n, id)| {
                let name: String = links::name(id)
                    .chars()
                    .flat_map(char::to_lowercase)
                    .map(fold)
                    .collect();
                let at = name.find(&query)?;
                Some((at != 0, n as u32))
            })
            .collect();
        hits.sort_by_key(|&(later, n)| (later, self.ids[n as usize].len(), n));
        hits.into_iter().map(|(_, n)| n).collect()
    }
}

/// Posiciones y velocidades de cada nota mientras se colocan.
pub struct Sim {
    pub model: Arc<Model>,
    pub pos: Vec<Point>,
    vel: Vec<Point>,
    pinned: Vec<bool>,
    /// Al arrastrar una nota, solo ella y sus vecinas se mueven; el resto se queda quieto.
    awake: Option<(u32, Vec<bool>)>,
    alpha: f32,
    target: f32,
    /// Rejilla reutilizada entre pasos: celda de cada nota y notas ordenadas por celda.
    keys: Vec<(i32, i32)>,
    order: Vec<u32>,
    cells: HashMap<(i32, i32), (u32, u32)>,
    push: Vec<Point>,
}

/// Punto de partida en espiral: reparte sin amontonar y siempre igual.
fn spiral(n: usize) -> Point {
    let r = 12. * (0.5 + n as f32).sqrt();
    let a = n as f32 * std::f32::consts::PI * (3. - 5f32.sqrt());
    [r * a.cos(), r * a.sin()]
}

/// Un empujón pequeño y siempre igual para separar dos notas en el mismo punto.
fn nudge(a: usize, b: usize) -> Point {
    let h = (a.wrapping_mul(7919) ^ b.wrapping_mul(104_729)) % 1000;
    let angle = h as f32 / 1000. * std::f32::consts::TAU;
    [angle.cos() * 0.5, angle.sin() * 0.5]
}

impl Sim {
    /// `known` da la posición de una nota que ya estaba colocada. Si casi todas lo estaban,
    /// empieza con poca energía: solo se acomodan las nuevas.
    pub fn new(model: Arc<Model>, known: impl Fn(&str) -> Option<Point>) -> Sim {
        let len = model.len();
        let mut pos: Vec<Option<Point>> = model.ids.iter().map(|id| known(id)).collect();
        let found = pos.iter().filter(|p| p.is_some()).count();
        // Las nuevas nacen junto a un vecino ya colocado, si tienen.
        for n in 0..len {
            if pos[n].is_none()
                && let Some(near) = model
                    .neighbors(n as u32)
                    .iter()
                    .find_map(|&m| pos[m as usize])
            {
                let [dx, dy] = nudge(n, 0);
                pos[n] = Some([near[0] + dx * 40., near[1] + dy * 40.]);
            }
        }
        let pos: Vec<Point> = pos
            .into_iter()
            .enumerate()
            .map(|(n, p)| p.unwrap_or_else(|| spiral(n)))
            .collect();
        let alpha = if len > 0 && found * 10 >= len * 9 {
            0.3
        } else {
            1.
        };
        Sim {
            model,
            pos,
            vel: vec![[0.; 2]; len],
            pinned: vec![false; len],
            awake: None,
            alpha,
            target: 0.,
            keys: vec![],
            order: vec![],
            cells: HashMap::new(),
            push: vec![],
        }
    }

    pub fn stable(&self) -> bool {
        self.target == 0. && self.alpha < ALPHA_MIN
    }

    /// Mantiene viva la colocación mientras se arrastra una nota.
    pub fn heat(&mut self, on: bool) {
        self.target = if on { 0.3 } else { 0. };
        self.alpha = self.alpha.max(self.target).max(if on { 0. } else { 0.1 });
    }

    /// Fija una nota en un punto, o la suelta con `None`.
    pub fn pin(&mut self, node: u32, at: Option<Point>) {
        let n = node as usize;
        if n >= self.pos.len() {
            return;
        }
        self.pinned[n] = at.is_some();
        if at.is_some() && self.awake.as_ref().is_none_or(|(held, _)| *held != node) {
            self.awake = Some((node, self.model.around(node)));
        }
        if let Some(at) = at {
            self.pos[n] = at;
            self.vel[n] = [0.; 2];
        }
    }

    fn cell(p: Point) -> (i32, i32) {
        ((p[0] / REACH).floor() as i32, (p[1] / REACH).floor() as i32)
    }

    pub fn step(&mut self) {
        let alpha = self.alpha;
        let model = &*self.model;
        let (pos, vel) = (&self.pos, &mut self.vel);
        // Enlaces: cada pareja tira hacia su largo de reposo. La nota con menos enlaces se
        // mueve más, así los nodos muy enlazados no salen disparados.
        for &(s, t) in &model.edges {
            let (s, t) = (s as usize, t as usize);
            let mut dx = pos[t][0] + vel[t][0] - pos[s][0] - vel[s][0];
            let mut dy = pos[t][1] + vel[t][1] - pos[s][1] - vel[s][1];
            if dx == 0. && dy == 0. {
                [dx, dy] = nudge(s, t);
            }
            let l = (dx * dx + dy * dy).sqrt();
            let (ds, dt) = (model.degree[s] as f32, model.degree[t] as f32);
            let strength = 1. / ds.min(dt);
            let k = (l - LINK) / l * alpha * strength;
            let bias = ds / (ds + dt);
            vel[t][0] -= dx * k * bias;
            vel[t][1] -= dy * k * bias;
            vel[s][0] += dx * k * (1. - bias);
            vel[s][1] += dy * k * (1. - bias);
        }
        // Repulsión solo entre notas de celdas vecinas.
        self.keys.clear();
        self.keys.extend(pos.iter().map(|&p| Self::cell(p)));
        let keys = &self.keys;
        self.order.clear();
        self.order.extend(0..pos.len() as u32);
        self.order.sort_unstable_by_key(|&n| keys[n as usize]);
        self.cells.clear();
        let mut from = 0;
        while from < self.order.len() {
            let key = keys[self.order[from] as usize];
            let mut to = from + 1;
            while to < self.order.len() && keys[self.order[to] as usize] == key {
                to += 1;
            }
            self.cells.insert(key, (from as u32, to as u32));
            from = to;
        }
        let (order, cells) = (&self.order, &self.cells);
        let push = |i: usize| -> Point {
            let (cx, cy) = keys[i];
            let (mut ax, mut ay) = (0., 0.);
            let (px, py) = (pos[i][0], pos[i][1]);
            for gx in cx - 1..=cx + 1 {
                for gy in cy - 1..=cy + 1 {
                    let Some(&(a, b)) = cells.get(&(gx, gy)) else {
                        continue;
                    };
                    for &j in &order[a as usize..b as usize] {
                        let j = j as usize;
                        let mut dx = pos[j][0] - px;
                        let mut dy = pos[j][1] - py;
                        let mut l2 = dx * dx + dy * dy;
                        if l2 >= REACH * REACH || j == i {
                            continue;
                        }
                        if l2 == 0. {
                            [dx, dy] = nudge(i, j);
                            l2 = 0.5;
                        }
                        let w = CHARGE * alpha / l2.max(1.);
                        ax += dx * w;
                        ay += dy * w;
                    }
                }
            }
            [ax - px * GRAVITY * alpha, ay - py * GRAVITY * alpha]
        };
        // Cada nota calcula su empuje sola, así que el trabajo se reparte entre núcleos.
        let threads = if pos.len() < 2_000 {
            1
        } else {
            std::thread::available_parallelism().map_or(1, |n| n.get().min(8))
        };
        self.push.clear();
        self.push.resize(pos.len(), [0.; 2]);
        let chunk = pos.len().div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            for (part, out) in self.push.chunks_mut(chunk).enumerate() {
                let push = &push;
                scope.spawn(move || {
                    for (k, slot) in out.iter_mut().enumerate() {
                        *slot = push(part * chunk + k);
                    }
                });
            }
        });
        for (v, a) in vel.iter_mut().zip(&self.push) {
            v[0] += a[0];
            v[1] += a[1];
        }
        let awake = self.awake.as_ref().map(|(_, awake)| awake);
        for n in 0..self.pos.len() {
            if self.pinned[n] || awake.is_some_and(|awake| !awake[n]) {
                self.vel[n] = [0.; 2];
                continue;
            }
            let v = &mut self.vel[n];
            v[0] *= 1. - FRICTION;
            v[1] *= 1. - FRICTION;
            // Un paso enorme solo puede ser un error de números; se recorta.
            v[0] = v[0].clamp(-REACH, REACH);
            v[1] = v[1].clamp(-REACH, REACH);
            self.pos[n][0] += v[0];
            self.pos[n][1] += v[1];
        }
        self.alpha += (self.target - self.alpha) * DECAY;
        if self.stable() {
            // Ya asentada tras soltar: la próxima colocación vuelve a mover todo.
            self.awake = None;
        }
    }

    /// Esquinas del rectángulo que ocupan las notas.
    pub fn bounds(pos: &[Point]) -> Option<(Point, Point)> {
        let first = *pos.first()?;
        Some(pos.iter().fold((first, first), |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io, time::Instant};

    fn model(names: &[&str], edges: &[(u32, u32)]) -> Model {
        Model::from_parts(names.iter().map(|n| Id::from(*n)).collect(), edges.to_vec())
    }

    fn settle(sim: &mut Sim) -> usize {
        let mut steps = 0;
        while !sim.stable() {
            sim.step();
            steps += 1;
            assert!(steps < 2000, "no se detiene");
        }
        steps
    }

    fn distance(a: Point, b: Point) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
    }

    #[test]
    fn reads_notes_and_links_from_the_vault() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        fs::create_dir(root.path().join("Ideas"))?;
        fs::write(
            root.path().join("Inicio.md"),
            "Ver [[Plan]] y [[Ideas/Bosque]] y [[Falta]]",
        )?;
        fs::write(
            root.path().join("Plan.md"),
            "Vuelve a [[Inicio]] y a [[Plan]]",
        )?;
        fs::write(root.path().join("Ideas/Bosque.md"), "Sin enlaces")?;
        let model = Model::build(&Graph::scan(root.path(), None));
        let names: Vec<&str> = model.ids.iter().map(|id| &**id).collect();
        assert_eq!(names, ["Ideas/Bosque", "Inicio", "Plan"]);
        // Inicio→Plan y Plan→Inicio son una sola línea; el enlace a sí misma y el roto no cuentan.
        assert_eq!(model.edges, [(0, 1), (1, 2)]);
        assert_eq!(model.degree, [1, 2, 1]);
        assert_eq!(&*model.folders[model.folder[0] as usize], "Ideas");
        assert_eq!(&*model.folders[model.folder[1] as usize], "");
        assert_eq!(model.neighbors(1), [0, 2]);
        Ok(())
    }

    #[test]
    fn subsets_keep_only_their_links() {
        let m = model(&["a", "b", "c", "d"], &[(0, 1), (1, 2), (2, 3)]);
        let local = m.subset(|n| m.around(1)[n as usize]);
        let names: Vec<&str> = local.ids.iter().map(|id| &**id).collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert_eq!(local.edges, [(0, 1), (1, 2)]);
        let folders = model(&["x/a", "y/b", "y/c"], &[]);
        let only_y = folders.subset(|n| n > 0);
        assert_eq!(only_y.folder, [0, 0]);
        assert_eq!(
            only_y.tint,
            [1, 1],
            "el color sigue siendo el de la bóveda entera"
        );
        let none = m.subset(|_| false);
        assert!(none.is_empty() && none.edges.is_empty());
    }

    #[test]
    fn search_ignores_case_and_accents_and_ranks_prefixes_first() {
        let m = model(&["Notas/Árbol", "Otra", "Raíces del árbol"], &[]);
        assert_eq!(m.search("arbol"), [0, 2]);
        assert_eq!(m.search("  "), Vec::<u32>::new());
        assert_eq!(m.find("Otra"), Some(1));
        assert_eq!(m.find("Nada"), None);
    }

    #[test]
    fn layout_settles_and_stops_moving() {
        // Dos grupos de cinco unidos por un solo enlace.
        let mut edges = vec![];
        for g in [0, 5] {
            for i in 0..5 {
                for j in i + 1..5 {
                    edges.push((g + i, g + j));
                }
            }
        }
        edges.push((0, 5));
        let names: Vec<String> = (0..12).map(|n| format!("n{n}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut sim = Sim::new(Arc::new(model(&names, &edges)), |_| None);
        let steps = settle(&mut sim);
        assert!(steps < 500, "{steps} pasos");
        assert!(sim.pos.iter().flatten().all(|v| v.is_finite()));
        let before = sim.pos.clone();
        sim.step();
        assert_eq!(before.len(), sim.pos.len());
        // Enlazadas, cerca; dentro de un grupo más que entre grupos; nadie encima de nadie.
        assert!(distance(sim.pos[1], sim.pos[2]) < distance(sim.pos[1], sim.pos[7]));
        for a in 0..12 {
            for b in a + 1..12 {
                assert!(distance(sim.pos[a], sim.pos[b]) > 8., "{a} y {b} se pisan");
            }
        }
    }

    #[test]
    fn known_places_are_kept_and_new_notes_start_near_a_neighbor() {
        let m = Arc::new(model(&["a", "b", "c"], &[(0, 1), (1, 2)]));
        let sim = Sim::new(m, |id| match id {
            "a" => Some([500., 500.]),
            "b" => Some([540., 500.]),
            _ => None,
        });
        assert_eq!(sim.pos[0], [500., 500.]);
        assert!(distance(sim.pos[2], sim.pos[1]) < 60.);
    }

    #[test]
    fn a_pinned_note_stays_put_while_heated() {
        let m = Arc::new(model(&["a", "b"], &[(0, 1)]));
        let mut sim = Sim::new(m, |_| None);
        sim.pin(0, Some([300., -200.]));
        sim.heat(true);
        for _ in 0..50 {
            sim.step();
        }
        assert_eq!(sim.pos[0], [300., -200.]);
        assert!(!sim.stable());
        assert!(distance(sim.pos[1], [300., -200.]) < 120.);
        sim.pin(0, None);
        sim.heat(false);
        settle(&mut sim);
    }

    /// Bóveda grande de mentira: `notes` notas y unos `links` enlaces, siempre los mismos.
    #[test]
    fn dragging_a_note_moves_only_its_neighbors() {
        let mut sim = Sim::new(Arc::new(big(400, 900)), |_| None);
        settle(&mut sim);
        let before = sim.pos.clone();
        let near: Vec<bool> = sim.model.around(0);
        let start = sim.pos[0];
        sim.heat(true);
        for k in 1..=60 {
            sim.pin(0, Some([start[0] + k as f32 * 4., start[1]]));
            sim.step();
        }
        sim.pin(0, None);
        sim.heat(false);
        settle(&mut sim);
        let mut moved_near = false;
        for n in 1..sim.pos.len() {
            if near[n] {
                moved_near |= distance(before[n], sim.pos[n]) > 1.;
            } else {
                assert_eq!(before[n], sim.pos[n], "la nota {n} no es vecina y se movió");
            }
        }
        assert!(moved_near, "las vecinas deben seguir a la nota arrastrada");
        // Después, una colocación nueva vuelve a mover a todas.
        assert!(sim.awake.is_none());
    }

    fn big(notes: usize, links: usize) -> Model {
        let ids = (0..notes)
            .map(|n| Id::from(format!("c{}/n{n}", n % 40)))
            .collect::<Vec<_>>();
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let edges = (0..links)
            .map(|_| {
                let a = (next() % notes as u64) as u32;
                // La mitad de los enlaces, a notas cercanas: así hay grupos, como en una bóveda.
                let b = if next() % 2 == 0 {
                    ((a as u64 + 1 + next() % 30) % notes as u64) as u32
                } else {
                    (next() % notes as u64) as u32
                };
                (a.min(b), a.max(b))
            })
            .collect();
        let mut sorted = ids;
        sorted.sort_unstable();
        Model::from_parts(sorted, edges)
    }

    #[test]
    fn a_large_vault_settles_without_numeric_trouble() {
        let mut sim = Sim::new(Arc::new(big(2_000, 10_000)), |_| None);
        settle(&mut sim);
        assert!(sim.pos.iter().flatten().all(|v| v.is_finite()));
    }

    /// Medida con 10 000 notas y 50 000 enlaces. Lánzala con
    /// `cargo test --release map::tests::measure -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn measure() {
        let start = Instant::now();
        let model = Arc::new(big(10_000, 50_000));
        println!(
            "modelo: {:?}, {} enlaces",
            start.elapsed(),
            model.edges.len()
        );
        let mut sim = Sim::new(model, |_| None);
        let start = Instant::now();
        let steps = settle(&mut sim);
        let total = start.elapsed();
        println!(
            "colocación: {steps} pasos en {total:?}, {:?} por paso",
            total / steps as u32
        );
    }
}
