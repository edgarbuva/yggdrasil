mod advanced;
mod agent_review;
mod agents_panel;
mod asking;
mod backlinks;
mod bases_view;
mod canvases;
#[cfg(windows)]
mod drag_out;
#[cfg(any(windows, target_os = "macos"))]
mod embedded;
mod folders;
mod shelf;
use canvases::is_canvas;
pub(crate) mod controls;
mod editing;
pub(crate) mod explorer;
mod exporting;
pub(crate) mod header;
mod highlighting;
mod importing;
mod journal_view;
mod keyboard;
pub(crate) mod kit;
use yggdrasil::memory::{Change, confirmed};
mod lookup;
mod maintenance;
mod mapping;
mod memory_scope;
mod note_drag;
pub(crate) mod outside;
pub(crate) mod palette;
mod panes;
mod plugin_ui;
mod presenting;
mod privacy;
mod props_view;
mod recording;
mod reshaping;
mod schema_map;
mod sections;
mod selection;
mod spacing;
mod sql_files;
mod tagging;
mod timeline;
mod trash_view;
mod typed;
pub(crate) mod web;
use super::*;
use crate::pictures::{Look, Pictures, Want};
use editing::Navigation;
use panes::Panes;
use std::{
    collections::HashMap,
    fs, io,
    path::Path,
    time::{Duration, Instant},
};

struct Entry {
    path: PathBuf,
    folder: bool,
    icon: Option<SharedString>,
}

fn list(dir: &Path) -> io::Result<Vec<Entry>> {
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::Error::other("La ruta no es una carpeta disponible."));
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let kind = item.file_type()?;
        let path = item.path();
        // «.git», «.obsidian» y similares son de otras herramientas.
        if item.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let note = path
            .extension()
            .is_some_and(|ext| ext == "md" || ext == "ycanvas" || ext == "canvas")
            || crate::sql::is_sql(&path)
            || crate::bases::is_base(&path)
            || crate::plugins::registry::claimed(&path);
        if kind.is_dir() || (kind.is_file() && note) {
            entries.push(Entry {
                path,
                folder: kind.is_dir(),
                icon: None,
            });
        }
    }
    entries.sort_by_cached_key(|entry| rank(&entry.path, entry.folder));
    Ok(entries)
}

/// El sitio de un archivo entre los de su carpeta: primero las carpetas y luego por nombre.
fn rank(path: &Path, folder: bool) -> (bool, Vec<(char, bool)>, PathBuf) {
    let name = path.file_name().unwrap_or_default();
    (!folder, alphabetical(&name.to_string_lossy()), path.into())
}

/// Notas y carpetas de una carpeta: ruta y si es carpeta.
pub(crate) fn children(dir: &Path) -> io::Result<Vec<(PathBuf, bool)>> {
    let entries = list(dir)?
        .into_iter()
        .filter(|e| e.folder || !is_canvas(&e.path));
    Ok(entries.map(|entry| (entry.path, entry.folder)).collect())
}

/// Como `list`, con el icono de cada nota. Lee el principio de cada archivo.
fn browse(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = list(dir)?;
    for entry in entries
        .iter_mut()
        .filter(|entry| !entry.folder && !is_canvas(&entry.path))
    {
        entry.icon = header::peek(&entry.path);
    }
    Ok(entries)
}

/// Orden de diccionario: sin mayúsculas ni tildes, y la «ñ» justo tras la «n».
fn alphabetical(name: &str) -> Vec<(char, bool)> {
    name.chars()
        .map(palette::fold)
        .map(|c| if c == 'ñ' { ('n', true) } else { (c, false) })
        .collect()
}

/// Notas pequeñas que el sistema dejó solo en la nube. Sin esto, abrir cada una por primera
/// vez costaría alrededor de un segundo.
fn missing(root: &Path) -> Vec<PathBuf> {
    const MAX_NOTES: usize = 2000;
    const MAX_BYTES: u64 = 256 * 1024;
    let (mut found, mut pending) = (Vec::new(), vec![root.to_owned()]);
    while let Some(dir) = pending.pop() {
        for entry in list(&dir).unwrap_or_default() {
            if entry.folder {
                pending.push(entry.path);
            } else if fs::metadata(&entry.path)
                .is_ok_and(|meta| storage::remote(&meta) && meta.len() <= MAX_BYTES)
            {
                found.push(entry.path);
                if found.len() == MAX_NOTES {
                    return found;
                }
            }
        }
    }
    found
}

fn prefetch(root: PathBuf) {
    if cfg!(target_os = "macos") {
        std::thread::spawn(move || storage::download(missing(&root)));
    }
}

fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Carpetas que hay entre la bóveda y la nota.
fn crumbs(root: &Path, path: &Path) -> Vec<String> {
    path.parent()
        .and_then(|dir| dir.strip_prefix(root).ok())
        .map(|dir| {
            dir.iter()
                .map(|part| part.to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

const SIDEBAR: std::ops::RangeInclusive<f32> = 210. ..=440.;

fn open_registered(path: &Path) -> io::Result<(Vault, Vec<Entry>)> {
    let records = storage::load(&storage::registry()?)?;
    let vault = records
        .into_iter()
        .find(|v| v.path == path || same_file::is_same_file(&v.path, path).unwrap_or(false))
        .ok_or_else(|| io::Error::other("La rama ya no está registrada."))?;
    let entries = browse(&vault.path)?;
    Ok((vault, entries))
}

impl Home {
    pub(super) fn open_vault(
        &mut self,
        path: PathBuf,
        initial: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.rename.is_some() {
            return;
        }
        if let Some(owner) = self.owner {
            if owner
                .update(cx, |view, w, cx| {
                    w.activate_window();
                    view.switch(path.clone(), w, cx);
                })
                .is_ok()
            {
                self.menu = None;
                cx.defer(move |cx| {
                    initial
                        .update(cx, |_, window, _| window.remove_window())
                        .ok();
                });
                return;
            }
            self.owner = None;
        }
        self.busy = true;
        self.menu = None;
        self.retry_open = None;
        self.vault_error = None;
        cx.notify();
        let root = path.clone();
        let read = cx
            .background_executor()
            .spawn(async move { open_registered(&root) });
        cx.spawn(async move |this, cx| {
            let result = match read.await {
                Err(e) => Err(e.to_string()),
                Ok((vault, entries)) => {
                    if this.upgrade().is_none() {
                        return;
                    }
                    let root = path.clone();
                    let opening = cx.update(|cx| {
                        let bounds = Bounds::centered(None, size(px(1180.), px(780.)), cx);
                        cx.open_window(
                            WindowOptions {
                                #[cfg(target_os = "linux")]
                                window_decorations: Some(WindowDecorations::Client),
                                titlebar: Some(ui::titlebar(format!("{} · Drasil", label(&root)))),
                                app_owns_titlebar_drag: cfg!(target_os = "macos"),
                                app_id: Some(crate::APP_ID.into()),
                                window_min_size: Some(size(px(640.), px(420.))),
                                window_bounds: Some(WindowBounds::Windowed(bounds)),
                                window_background: theme::background(cx),
                                ..Default::default()
                            },
                            move |window, cx| {
                                window
                                    .observe_window_appearance(|_, cx| theme::sync(cx))
                                    .detach();
                                let width = storage::setting("sidebar")
                                    .and_then(|v| v.as_f64())
                                    .map_or(264., |v| v as f32);
                                let collapsed = storage::setting("collapsed")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or_default();
                                let focus = cx.focus_handle();
                                window.focus(&focus, cx);
                                motion::sync(cx);
                                prefetch(root.clone());
                                confirmed(Change::Opened(vault.id));
                                let view = cx.new(|_| {
                                    Workspace::new(vault, entries, focus, width, collapsed)
                                });
                                view.update(cx, |view, cx| {
                                    view.follow(window, cx);
                                    view.reset_links(cx);
                                });
                                let weak = view.downgrade();
                                window.on_window_should_close(cx, move |window, cx| {
                                    weak.update(cx, |view, cx| view.allow_exit(window, cx))
                                        .unwrap_or(true)
                                });
                                view
                            },
                        )
                    });
                    match opening.await {
                        Ok(handle) => handle
                            .update(cx, |_, window, _| window.activate_window())
                            .map_err(|e| e.to_string()),
                        Err(error) => Err(error.to_string()),
                    }
                }
            };
            match result {
                Ok(()) => {
                    initial
                        .update(cx, |_, window, _| window.remove_window())
                        .ok();
                }
                Err(error) => {
                    this.update(cx, |home, cx| {
                        home.busy = false;
                        home.vault_error =
                            Some(format!("No se pudo abrir {}. {error}", path.display()));
                        home.retry_open = Some(path);
                        cx.notify();
                    })
                    .ok();
                }
            }
        })
        .detach();
    }
}

enum Branch {
    Loading,
    Open(Vec<Entry>),
    Failed(String),
}

/// Movimientos de la ventana. Se calculan una vez por cuadro en `tick`.
struct Motion {
    now: Instant,
    born: Instant,
    side: motion::Slide,
    split: Option<(usize, motion::Slide)>,
    folds: HashMap<PathBuf, motion::Slide>,
    still: bool,
}

impl Motion {
    fn new(collapsed: bool) -> Self {
        let now = Instant::now();
        Self {
            now,
            born: now,
            side: motion::Slide::at(if collapsed { 0. } else { 1. }),
            split: None,
            folds: HashMap::new(),
            still: false,
        }
    }

    /// Prepara el cuadro y dice si hará falta otro.
    fn tick(&mut self, still: bool) -> bool {
        let now = Instant::now();
        (self.now, self.still) = (now, still);
        self.folds
            .retain(|_, fold| !fold.done(now) || fold.value(now) == 0.);
        if self.split.is_some_and(|(_, slide)| slide.done(now)) {
            self.split = None;
        }
        !still
            && (now.duration_since(self.born) < Duration::from_millis(620)
                || !self.side.done(now)
                || self.split.is_some()
                || self.folds.values().any(|fold| !fold.done(now)))
    }

    fn side(&self) -> f32 {
        let end = self.now + Duration::from_secs(9);
        self.side.value(if self.still { end } else { self.now })
    }

    /// Las filas de la raíz llegan una tras otra, pero todas en menos de medio segundo.
    fn arrival(&self, index: usize) -> f32 {
        if self.still {
            return 1.;
        }
        let wait = 40. + 16. * index.min(16) as f32;
        let passed = self.now.duration_since(self.born).as_secs_f32() * 1000. - wait;
        motion::ease(passed / 280.)
    }

    fn split(&self, pane: usize) -> f32 {
        match &self.split {
            Some((id, slide)) if *id == pane && !self.still => slide.value(self.now),
            _ => 1.,
        }
    }

    fn fold(&self, path: &Path) -> f32 {
        match self.folds.get(path) {
            Some(fold) if !self.still => fold.value(self.now),
            _ => 1.,
        }
    }
}

pub(super) struct Workspace {
    engine: Option<yggdrasil::memory::Engine>,
    explorer: explorer::Explorer,
    pub(super) vault: Vault,
    prompt: Option<memory_scope::Prompt>,
    entries: Vec<Entry>,
    branches: HashMap<PathBuf, Branch>,
    panes: Panes,
    focus: FocusHandle,
    menu: Option<usize>,
    /// Menú de una pestaña: panel, id de la pestaña y dónde se pulsó.
    tab_menu: Option<(usize, usize, Point<Pixels>)>,
    draft: Option<controls::Draft>,
    dress: Option<header::Dress>,
    covers: Pictures,
    editing: editing::Editing,
    links: backlinks::Links,
    lookup: Option<lookup::Lookup>,
    palette: Option<palette::Palette>,
    sidebar: f32,
    resizing: bool,
    collapsed: bool,
    motion: Motion,
    sql: sql_files::SqlScan,
    plugins: plugin_ui::PluginState,
    kit: kit::Kit,
    tagging: tagging::Tagging,
    /// La nota que se está presentando, si hay una.
    slides: Option<presenting::Slides>,
    /// Moverse por la ventana con el teclado: qué región y qué fila.
    keys: keyboard::Keys,
    /// Los tipos («supertags») de la bóveda.
    types: std::sync::Arc<[crate::types::Type]>,
    /// La vista avanzada: lista de bóvedas e índice de notas, solo mientras está puesta.
    advanced: advanced::Advanced,
    agents: agents_panel::Agents,
    /// La grabación en marcha, si hay una.
    recording: Option<recording::Live>,
    /// La pregunta a la rama, mientras su ventanita está abierta.
    asking: Option<asking::Asking>,
}

impl Workspace {
    fn new(
        vault: Vault,
        entries: Vec<Entry>,
        focus: FocusHandle,
        width: f32,
        collapsed: bool,
    ) -> Self {
        Self {
            dress: None,
            covers: Pictures::default(),
            engine: yggdrasil::memory::local().cloned(),
            editing: Default::default(),
            explorer: Default::default(),
            focus,
            prompt: memory_scope::Prompt::for_vault(&vault),
            vault,
            entries,
            panes: Panes::default(),
            branches: HashMap::new(),
            menu: None,
            tab_menu: None,
            draft: None,
            palette: None,
            links: Default::default(),
            lookup: None,
            sidebar: width.clamp(*SIDEBAR.start(), *SIDEBAR.end()),
            resizing: false,
            collapsed,
            motion: Motion::new(collapsed),
            sql: Default::default(),
            plugins: Default::default(),
            kit: Default::default(),
            tagging: Default::default(),
            slides: None,
            keys: Default::default(),
            types: std::sync::Arc::new([]),
            advanced: Default::default(),
            agents: Default::default(),
            recording: None,
            asking: None,
        }
    }
    /// Hay un diálogo u operación que debe terminar antes de empezar otra cosa.
    /// La carpeta de la bóveda, para la captura rápida.
    pub(crate) fn vault_path(&self) -> &Path {
        &self.vault.path
    }

    fn blocked(&self) -> bool {
        self.explorer.busy
            || self.draft.is_some()
            || self.explorer.maintenance.is_some()
            || self.explorer.privacy.dialog.is_some()
            || self.explorer.form.is_some()
            || self.explorer.batch.is_some()
            || self.editing.canvas_warning.is_some()
            || self.editing.pending.is_some()
            || self.editing.leaving.is_some()
            || self.editing.renaming
            || self.advanced.look.is_some()
            || self.asking.is_some()
    }

    pub(super) fn exit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(Navigation::Exit, window, cx);
    }

    fn toggle(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match self.branches.get(&path) {
            Some(Branch::Loading) => return,
            Some(Branch::Open(_)) => {
                self.fold(path, cx);
                return;
            }
            _ => {}
        }
        let epoch = self.explorer.branch_id;
        self.branches.insert(path.clone(), Branch::Loading);
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let result = browse(&path);
            (path, result)
        });
        cx.spawn(async move |this, cx| {
            let (path, result) = task.await;
            this.update(cx, |view, cx| {
                if epoch != view.explorer.branch_id
                    || !matches!(view.branches.get(&path), Some(Branch::Loading))
                {
                    return;
                }
                let branch = match result {
                    Ok(mut entries) => {
                        entries.retain(|entry| !view.leaving(&entry.path));
                        Branch::Open(entries)
                    }
                    Err(e) => Branch::Failed(e.to_string()),
                };
                if matches!(branch, Branch::Open(_)) {
                    let mut fold = motion::Slide::at(0.);
                    fold.go(1., 220);
                    view.motion.folds.insert(path.clone(), fold);
                }
                view.branches.insert(path, branch);
                view.explorer.privacy.invalidate();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Pliega una carpeta abierta. Otro clic a mitad de camino la vuelve a abrir.
    fn fold(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        const CLOSE: u64 = 150;
        let closing = self.closing(&path);
        let fold = self
            .motion
            .folds
            .entry(path.clone())
            .or_insert_with(|| motion::Slide::at(1.));
        fold.go(if closing { 1. } else { 0. }, CLOSE);
        cx.notify();
        if closing {
            return;
        }
        let timer = cx
            .background_executor()
            .timer(Duration::from_millis(CLOSE + 10));
        cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |view, cx| {
                let done = view
                    .motion
                    .folds
                    .get(&path)
                    .is_some_and(|fold| fold.target() == 0. && fold.done(Instant::now()));
                if done {
                    view.motion.folds.remove(&path);
                    view.branches.remove(&path);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn closing(&self, path: &Path) -> bool {
        self.motion
            .folds
            .get(path)
            .is_some_and(|fold| fold.target() == 0.)
    }

    fn split(&mut self, pane: usize, direction: panes::Direction) {
        self.panes.split(pane, direction);
        let mut slide = motion::Slide::at(0.);
        slide.go(1., 300);
        self.motion.split = Some((self.panes.active, slide));
    }

    fn select(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if crate::json_canvas::is_json_canvas(&path) {
            return self.import_canvas(path, window, cx);
        }
        if is_canvas(&path) {
            return self.open_canvas(path, window, cx);
        }
        if self.open_claimed(&path, window, cx) {
            return;
        }
        self.read_into(None, path, window, cx);
    }

    /// Clic con la rueda en una nota: si no hay ninguna abierta se abre como con un clic
    /// normal; si ya se está leyendo otra, entra en una pestaña nueva sin quitarle el foco.
    fn open_behind(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let reading = self.panes.tabs().any(|t| !t.blank());
        if !reading || is_canvas(&path) {
            self.clear_selection(cx);
            return self.navigate(Navigation::Open(path), window, cx);
        }
        // Ya abierta en alguna pestaña: no se duplica.
        let open = self
            .panes
            .tabs()
            .any(|t| t.shown() == Some(path.as_path()) || t.path() == Some(path.as_path()));
        if open {
            return;
        }
        let pane = self.panes.active;
        let tab = self.panes.add_behind(pane);
        self.read_into(Some(tab), path, window, cx);
    }

    /// Lee una nota en una pestaña. Sin `into`, es la actual y se le da el foco.
    fn read_into(
        &mut self,
        into: Option<usize>,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let epoch = self.explorer.epoch;
        let tab = match into {
            Some(id) => match self.panes.tabs_mut().find(|t| t.id == id) {
                Some(tab) => tab,
                None => return,
            },
            None => self.panes.current(),
        };
        tab.read_id += 1;
        let id = tab.read_id;
        let target = tab.id;
        if into.is_none() {
            window.focus(&self.focus, cx);
        }
        tab.error = None;
        // El clic se ve al momento, aunque la nota tarde en llegar.
        tab.loading = Some(panes::Loading {
            read_id: id,
            path: path.clone(),
            slow: false,
            cloud: false,
        });
        cx.notify();
        self.watch(target, id, path.clone(), cx);
        let task = cx.background_executor().spawn(async move {
            let result = fs::symlink_metadata(&path).and_then(|meta| {
                if !meta.is_file() {
                    return Err(io::Error::other("Hoja no disponible."));
                }
                fs::read_to_string(&path)
            });
            (path, result)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (path, result) = task.await;
            this.update_in(cx, |view, window, cx| {
                if view.explorer.epoch == epoch
                    && view.panes.tabs().any(|t| t.id == target && t.read_id == id)
                {
                    view.install(target, path, result, false, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }
}

impl Workspace {
    /// Si la lectura se alarga, cambia el documento anterior por un aviso de carga.
    fn watch(&mut self, target: usize, read_id: u64, path: PathBuf, cx: &mut Context<Self>) {
        let executor = cx.background_executor().clone();
        let check = cx.background_executor().spawn(async move {
            executor.timer(Duration::from_millis(120)).await;
            fs::metadata(&path).is_ok_and(|meta| storage::remote(&meta))
        });
        cx.spawn(async move |this, cx| {
            let cloud = check.await;
            this.update(cx, |view, cx| {
                let loading = view
                    .panes
                    .tabs_mut()
                    .find(|tab| tab.id == target && tab.read_id == read_id)
                    .and_then(|tab| tab.loading.as_mut());
                if let Some(loading) = loading {
                    (loading.slow, loading.cloud) = (true, cloud);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(windows, target_os = "macos"))]
        self.sync_surfaces(window, cx);
        self.load_badges(cx);
        self.load_backlinks(cx);
        self.plugin_upkeep(window, cx);
        if self.motion.tick(cx.reduce_motion()) {
            window.request_animation_frame();
        }
        self.covers.sweep();
        self.light_region(window, cx);
        // Bloqueada, la ventana solo enseña la pantalla de bloqueo: ni notas ni atajos.
        if crate::lockscreen::is_locked(cx) {
            return crate::lockscreen::view(window, cx).into_any_element();
        }
        self.marks();
        for pane in self.panes.items.values() {
            for (i, tab) in pane.tabs.iter().enumerate() {
                if i != pane.current
                    && let Some(editor) = &tab.editor
                {
                    editor.read(cx).rest();
                }
                if i != pane.current
                    && let Some((base, _)) = &tab.base
                {
                    base.read(cx).rest();
                }
            }
        }
        let advanced = theme::advanced(cx);
        if advanced {
            self.advanced.wake(cx.entity().downgrade(), cx);
            let rev = self.links.rev();
            self.advanced
                .follow(self.links.graph().map(|g| &**g), &self.vault.path, rev);
            self.watch_agents(cx);
        } else {
            self.advanced.rest();
            self.agents.rest();
        }
        let t = theme::of(cx);
        let frame = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.canvas)
            .when_some(t.font.clone(), |d, font| d.font_family(font))
            .text_color(t.text)
            .text_size(px(13.5));
        // Sacar hojas de la ventana: en Windows a mano; en los demás sistemas lo hace GPUI.
        #[cfg(windows)]
        let frame = self.drag_out::<note_drag::ListDrag>(frame, cx);
        #[cfg(windows)]
        let frame = self.drag_out::<note_drag::DragNote>(frame, cx);
        #[cfg(target_os = "linux")]
        let frame = frame.child(titlebar(
            true,
            window,
            cx.listener(|view, _, window, cx| view.navigate(Navigation::Exit, window, cx)),
            t,
        ));
        let strong = t.line_strong;
        let handle = div()
            .id("resize")
            .absolute()
            .top_0()
            .right(px(-3.))
            .w(px(6.))
            .h_full()
            .cursor_col_resize()
            .when(self.resizing, |d| d.bg(strong))
            .hover(move |s| s.bg(strong))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    v.resizing = event.click_count == 1;
                    if event.click_count == 2 {
                        v.sidebar = 264.;
                        storage::remember(cx, "sidebar", 264.into());
                    }
                    cx.notify();
                }),
            );
        let shown = self.motion.side();
        let content =
            div()
                .absolute()
                .top_0()
                .right_0()
                .h_full()
                .w(px(self.sidebar))
                .flex()
                .flex_col()
                .bg(t.side)
                .border_r_1()
                .border_color(t.line_strong)
                .child(ui::sheen(t, 220.))
                .when(advanced, |d| {
                    d.child(self.advanced_header(cx))
                        .child(self.advanced_nav(cx))
                })
                .when(!advanced, |d| d.child(self.vault_header(cx)))
                .when(!advanced, |d| d.child(self.tree_header(cx)))
                .when(!advanced, |d| {
                    d.child(
                        div()
                            .id("tree")
                            .role(Role::Group)
                            .aria_label("Hojas de la rama")
                            .overflow_y_scroll()
                            .track_scroll(&self.keys.scroll)
                            .min_h_0()
                            .flex_1()
                            .px(px(8.))
                            .pb(px(12.))
                            .when(self.entries.is_empty(), |d| {
                                d.child(
                            div()
                                .px(px(8.))
                                .py(px(6.))
                                .text_color(t.muted)
                                .line_height(px(20.))
                                .child("Aún no hay hojas. Crea la primera con el botón de arriba."),
                        )
                            })
                            .children(self.bookmark_section(cx))
                            .children(self.tag_section(cx))
                            .child(self.tree(&self.entries, cx))
                            .children(self.plugin_sections(cx))
                            // Soltar en el hueco de debajo saca de cualquier carpeta.
                            .when(cx.has_active_drag(), |d| {
                                let rest = div().id("tree-rest").h(px(160.));
                                d.child(self.destination(
                                    rest,
                                    Path::new("resto"),
                                    &self.vault.path,
                                    cx,
                                ))
                            }),
                    )
                })
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .px(px(8.))
                        .py(px(7.))
                        .child(ui::theme_switch(cx))
                        .child(div().flex_1())
                        .when(advanced, |d| d.child(self.trash_button(cx)))
                        .child(ui::settings_button(cx)),
                );
        // El contenido conserva su ancho y se desliza; solo cambia el hueco que ocupa.
        let sidebar = div()
            .relative()
            .flex_none()
            .w(px(self.sidebar * shown))
            .child(
                div()
                    .size_full()
                    .relative()
                    .overflow_hidden()
                    .child(content),
            )
            .when(shown == 1., |d| d.child(deferred(handle)));
        frame
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .when(self.resizing, |d| {
                d.cursor_col_resize()
                    .on_mouse_move(cx.listener(|v, event: &MouseMoveEvent, _, cx| {
                        v.sidebar =
                            f32::from(event.position.x).clamp(*SIDEBAR.start(), *SIDEBAR.end());
                        cx.notify();
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|v, _, _, cx| {
                            v.resizing = false;
                            storage::remember(cx, "sidebar", v.sidebar.round().into());
                            cx.notify();
                        }),
                    )
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .when(shown > 0., |d| d.child(sidebar))
                    .when(advanced && shown > 0. && self.kit.focus.is_none(), |d| {
                        d.child(
                            div()
                                .flex_none()
                                .h_full()
                                .overflow_hidden()
                                .w(px(advanced::LIST * shown))
                                .child(self.note_list(cx)),
                        )
                    })
                    .map(|d| match self.kit.focus {
                        // En modo foco solo se ve el panel en el que se escribe.
                        Some(_) => d.child(self.layout(
                            &panes::Layout::Leaf(self.panes.active),
                            true,
                            true,
                            true,
                            cx,
                        )),
                        None => d.child(self.layout(&self.panes.layout, true, true, true, cx)),
                    })
                    .child(ui::sheen(t, 140.)),
            )
            .child(self.explorer_overlay(cx))
            .when_some(self.lookup.as_ref(), |d, l| {
                d.child(self.lookup_view(l, cx))
            })
            .when_some(self.palette.as_ref(), |d, palette| {
                d.child(self.palette_view(palette, cx))
            })
            .when_some(self.draft.as_ref(), |d, draft| {
                d.child(self.dialog(draft, cx))
            })
            .when_some(self.advanced.look.as_ref(), |d, look| {
                d.child(self.look_dialog(look, cx))
            })
            .when_some(self.agents.review.as_ref(), |d, review| {
                d.child(self.review_dialog(review, cx))
            })
            .children(self.trash_dialog(cx))
            .when_some(self.asking.as_ref(), |d, asking| {
                d.child(self.ask_dialog(asking, cx))
            })
            .when_some(self.prompt.as_ref(), |d, p| {
                d.child(ui::layer(self.scope_dialog(p, cx)))
            })
            .when(self.editing.leaving.is_some(), |d| {
                d.child(div().absolute().inset_0().occlude())
            })
            .when_some(self.editing.pending.as_ref(), |d, pending| {
                d.child(self.confirmation(&pending.0, cx))
            })
            .children(self.toast(cx))
            .children(self.recording_pill(cx))
            .children(ui::update_notice(cx))
            .when_some(self.editing.canvas_warning.as_ref(), |d, (names, _)| {
                d.child(self.canvas_warning(names, cx))
            })
            .children(self.slides_view(window, cx))
            .children(crate::overlay::render(window, cx))
            .when(cfg!(windows), |d| d.child(ui::window_controls(window, t)))
            // Cualquier tecla o clic cuenta como usar la app, para el bloqueo por inactividad.
            .capture_key_down(|_, _, cx| crate::lockscreen::touch(cx))
            .capture_any_mouse_down(|_, _, cx| crate::lockscreen::touch(cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn lists_sql_files_next_to_notes() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        for name in ["n.md", "a.sql", "b.PSQL", "c.sqlite", "d.sql.bak"] {
            fs::write(dir.path().join(name), "")?;
        }
        let names: Vec<String> = list(dir.path())?
            .into_iter()
            .map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.sql", "b.PSQL", "n.md"]);
        Ok(())
    }
    use super::{Path, alphabetical, children, fs, io, list, panes::Tab};

    #[test]
    fn lists_bases_next_to_notes() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        for name in ["a.md", "v.base", "x.txt"] {
            fs::write(dir.path().join(name), "")?;
        }
        let names: Vec<String> = children(dir.path())?
            .into_iter()
            .map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.md", "v.base"]);
        assert!(!Tab::default().is_base());
        Ok(())
    }

    #[test]
    fn names_follow_dictionary_order() {
        let mut names = ["Zumo", "ñandú", "taller", "Óleo", "nuez", "Árbol", "dos"];
        names.sort_by_key(|name| alphabetical(name));
        assert_eq!(
            names,
            ["Árbol", "dos", "nuez", "ñandú", "Óleo", "taller", "Zumo"]
        );
    }

    #[test]
    fn list_only_direct_folders_and_markdown() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path();
        assert!(list(dir)?.is_empty());
        fs::create_dir(dir.join("Plan"))?;
        fs::write(dir.join("Plan/Hoy.md"), "Hoy")?;
        fs::write(dir.join("A.md"), "A")?;
        fs::write(dir.join("foto.jpg"), "")?;
        fs::write(dir.join("B.MD"), "")?;
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir, dir.join("ciclo"))?;
            std::os::unix::fs::symlink(dir.join("A.md"), dir.join("enlace.md"))?;
        }
        let entries = list(dir)?;
        assert_eq!(entries.len(), 2);
        assert!(entries[0].folder);
        assert_eq!(list(&entries[0].path)?[0].path, dir.join("Plan/Hoy.md"));
        assert_eq!(entries[1].path, dir.join("A.md"));
        assert!(list(&dir.join("ausente")).is_err());
        Ok(())
    }

    #[test]
    fn latest_selection_wins_and_failure_preserves_note() {
        let mut view = Tab {
            read_id: 2,
            ..Default::default()
        };
        view.finish_read(2, "Actual.md".into(), Ok("texto".into()));
        view.finish_read(1, "Anterior.md".into(), Ok("viejo".into()));
        view.finish_read(1, "Anterior.md".into(), Err(io::Error::other("tarde")));
        assert!(view.error.is_none());
        view.read_id = 3;
        view.finish_read(3, "Falla.md".into(), Err(io::Error::other("ilegible")));
        assert!(view.error.unwrap().contains("Falla.md"));
        let (path, body) = view.note.unwrap();
        assert_eq!(path, Path::new("Actual.md"));
        assert_eq!(body.as_ref(), "texto");
    }
}
