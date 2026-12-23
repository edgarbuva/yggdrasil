//! The native child is owned by its tab, independent of GPUI's frame lifetime.
use super::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wry::{
    WebContext, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};

/// Qué se enseña en la vista web.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Content {
    Canvas,
    Web,
}

#[derive(Clone, Copy)]
pub(super) enum Step {
    Back,
    Forward,
    Reload,
}

/// Lo que cuenta la página a la ventana.
enum Signal {
    Share,
    Active,
    Moved(String),
    Title(String),
    Open(String),
    /// Una tarjeta del tablero pide abrir esta nota o archivo de la bóveda.
    Card(String),
    /// Crear una nota con las tarjetas elegidas en el tablero: `{summary: [...], at}`.
    Summary(serde_json::Value),
    /// El tema elegido dentro del tablero: «auto» (el de la app), «light» o «dark».
    Look(String),
}

/// El tema que el tablero pidió recordar. Va en Configuración bajo esta clave.
const BOARD_LOOK: &str = "canvas_look";

/// La dirección del editor con el tema de la app y el que eligió el tablero, para que pinte
/// los colores buenos desde el primer cuadro.
fn themed(url: &str, dark: bool) -> String {
    let look = crate::storage::setting(BOARD_LOOK)
        .and_then(|v| v.as_str().map(str::to_owned))
        .filter(|v| matches!(v.as_str(), "light" | "dark"))
        .unwrap_or_else(|| "auto".into());
    let app = if dark { "dark" } else { "light" };
    match url.split_once('#') {
        Some((origin, token)) => format!("{origin}?app={app}&look={look}#{token}"),
        None => format!("{url}?app={app}&look={look}"),
    }
}

#[derive(Default)]
pub(super) struct Surface {
    view: RefCell<Option<WebView>>,
    showing: Cell<bool>,
    creating: Cell<bool>,
    blocked: Cell<bool>,
    sharing: Cell<bool>,
    failed: Cell<bool>,
    bounds: Cell<Option<Bounds<Pixels>>>,
    /// Cuándo se pulsó por última vez dentro de la página.
    pressed: Cell<Option<Instant>>,
    /// El tema de la app que ya conoce el tablero: si cambia, se le avisa.
    dark: Cell<Option<bool>>,
}

impl Surface {
    /// Esconde la vista web. Devuelve si se estaba viendo: entonces pudo quedarse con el
    /// teclado del sistema, y hay que devolverlo a la ventana.
    fn hide(&self) -> bool {
        let shown = self.showing.replace(false);
        if shown && let Some(view) = self.view.borrow().as_ref() {
            let _ = view.set_visible(false);
        }
        shown
    }

    pub(super) fn failed(&self) -> bool {
        self.failed.get()
    }

    /// Suelta la vista web. Si la pestaña vuelve a verse, se crea otra. Devuelve lo mismo
    /// que `hide`.
    fn free(&self) -> bool {
        let shown = self.showing.replace(false);
        self.bounds.set(None);
        self.dark.set(None);
        drop(self.view.take());
        shown
    }

    pub(super) fn load(&self, url: &str) {
        if let Some(view) = self.view.borrow().as_ref() {
            let _ = view.load_url(url);
        }
    }

    /// Pone estas tarjetas en el tablero que se ve, en el punto de la ventana `at`.
    fn drop_at(&self, cards: &[serde_json::Value], at: Point<Pixels>) -> bool {
        let (view, bounds) = (self.view.borrow(), self.bounds.get());
        let (Some(view), Some(bounds)) = (view.as_ref(), bounds) else {
            return false;
        };
        let at = at - bounds.origin;
        let Ok(cards) = serde_json::to_string(cards) else {
            return false;
        };
        view.evaluate_script(&format!(
            "window.appDrop?.({cards},{},{})",
            f32::from(at.x),
            f32::from(at.y)
        ))
        .is_ok()
    }

    pub(super) fn step(&self, step: Step) {
        if let Some(view) = self.view.borrow().as_ref() {
            let _ = match step {
                Step::Back => view.go_back(),
                Step::Forward => view.go_forward(),
                Step::Reload => view.reload(),
            };
        }
    }

    fn place(
        self: &Rc<Self>,
        bounds: Bounds<Pixels>,
        url: String,
        content: Content,
        // El espacio de trabajo dueño y su ventana, que atiende las señales de la vista.
        (owner, window): (WeakEntity<Workspace>, AnyWindowHandle),
        parent: raw_window_handle::WindowHandle<'_>,
        cx: &mut gpui::AsyncApp,
    ) {
        let rect = wry::Rect {
            position: LogicalPosition::new(
                f32::from(bounds.origin.x) as f64,
                f32::from(bounds.origin.y) as f64,
            )
            .into(),
            size: LogicalSize::new(
                f32::from(bounds.size.width) as f64,
                f32::from(bounds.size.height) as f64,
            )
            .into(),
        };
        if let Some(view) = self.view.borrow().as_ref() {
            if self.bounds.replace(Some(bounds)) != Some(bounds) {
                let _ = view.set_bounds(rect);
            }
            if !self.showing.replace(true) {
                let _ = view.set_visible(true);
            }
            return;
        }
        if self.creating.replace(true) {
            return;
        }
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        // Cada uso guarda lo suyo: las webs no ven nada de los tableros.
        let folder = match content {
            Content::Canvas => "Drasil/Canvas",
            Content::Web => "Drasil/Web",
        };
        let mut context = WebContext::new(dirs::cache_dir().map(|p| p.join(folder)));
        let origin = url.split('#').next().unwrap().to_string();
        let builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_url(url)
            .with_bounds(rect);
        let builder = match content {
            Content::Canvas => builder
                .with_navigation_handler(move |dest| {
                    dest.split('#').next() == Some(&origin) || dest.starts_with("blob:")
                })
                .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
                .with_ipc_handler(move |msg| match msg.body().as_str() {
                    "share" => {
                        let _ = tx.try_send(Signal::Share);
                    }
                    "active" => {
                        let _ = tx.try_send(Signal::Active);
                    }
                    // Abrir una tarjeta: {"open": ruta de la bóveda} o {"web": dirección}.
                    body => {
                        let Ok(card) = serde_json::from_str::<serde_json::Value>(body) else {
                            return;
                        };
                        let signal = match (card["open"].as_str(), card["web"].as_str()) {
                            (Some(file), _) => Signal::Card(file.to_owned()),
                            (None, Some(url)) => Signal::Open(url.to_owned()),
                            _ if card["summary"].is_array() => Signal::Summary(card),
                            _ if card["look"].is_string() => {
                                Signal::Look(card["look"].as_str().unwrap_or_default().into())
                            }
                            _ => return,
                        };
                        let _ = tx.try_send(signal);
                    }
                }),
            Content::Web => {
                let (open, moved, title) = (tx.clone(), tx.clone(), tx.clone());
                builder
                    .with_navigation_handler(|dest| web::allowed(&dest))
                    // Lo que pide ventana nueva se abre en otra pestaña.
                    .with_new_window_req_handler(move |dest, _| {
                        let _ = open.try_send(Signal::Open(dest));
                        wry::NewWindowResponse::Deny
                    })
                    .with_on_page_load_handler(move |_, at| {
                        let _ = moved.try_send(Signal::Moved(at));
                    })
                    .with_document_title_changed_handler(move |name| {
                        let _ = title.try_send(Signal::Title(name));
                    })
                    // Solo avisa de que se pulsó dentro, para que su panel sea el activo.
                    .with_initialization_script_for_main_only(
                        "for(const e of['pointerdown','keydown'])addEventListener(e,()=>window.ipc.postMessage('active'),true)",
                        true,
                    )
                    .with_ipc_handler(move |msg| {
                        if msg.body() == "active" {
                            let _ = tx.try_send(Signal::Active);
                        }
                    })
            }
        };
        let result = builder.build_as_child(&parent);
        self.creating.set(false);
        match result {
            Ok(view) => {
                self.bounds.set(Some(bounds));
                self.showing.set(true);
                *self.view.borrow_mut() = Some(view);
                // Una vista recién creada toma el teclado. Si mientras se creaba se abrió un
                // diálogo, se esconde y el teclado vuelve al campo que lo espera.
                if self.blocked.get() && self.hide() {
                    window
                        .update(cx, |_, window, cx| crate::native_focus::claim(window, cx))
                        .ok();
                }
                let weak = Rc::downgrade(self);
                cx.spawn(async move |cx| {
                    while let Some(signal) = rx.recv().await {
                        let Some(surface) = weak.upgrade() else { break };
                        let done = window.update(cx, |_, w, cx| {
                            owner.update(cx, |v, cx| v.signalled(&surface, signal, w, cx))
                        });
                        if !matches!(done, Ok(Ok(()))) {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(err) => {
                eprintln!("No se pudo abrir el editor integrado de canvas: {err}");
                self.failed.set(true);
                let _ = owner.update(cx, |_, cx| cx.notify());
            }
        }
    }
}

impl Workspace {
    fn signalled(
        &mut self,
        surface: &Rc<Surface>,
        signal: Signal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self
            .panes
            .items
            .iter()
            .find(|(_, pane)| Rc::ptr_eq(&pane.tab().surface, surface))
            .map(|(&id, _)| id)
        else {
            return;
        };
        match signal {
            Signal::Moved(url) => self.web_moved(surface, Some(url), None, cx),
            Signal::Title(title) => self.web_moved(surface, None, Some(title), cx),
            Signal::Open(url) => {
                // Solo si se acaba de pulsar dentro, y una vez: una página no llena la
                // ventana de pestañas por su cuenta.
                let pressed = surface.pressed.take();
                if web::allowed(&url) && pressed.is_some_and(|at| at.elapsed().as_secs() < 2) {
                    self.panes.active = id;
                    self.open_web(url, cx);
                }
            }
            Signal::Card(file) => {
                // Como las webs: solo justo después de pulsar dentro del tablero.
                let pressed = surface.pressed.take();
                if pressed.is_some_and(|at| at.elapsed().as_secs() < 2) {
                    self.panes.active = id;
                    self.open_card(&file, window, cx);
                }
            }
            Signal::Look(look) => {
                if matches!(look.as_str(), "auto" | "light" | "dark") {
                    crate::storage::remember(cx, BOARD_LOOK, look.into());
                }
            }
            Signal::Summary(request) => {
                let pressed = surface.pressed.take();
                if pressed.is_some_and(|at| at.elapsed().as_secs() < 2) {
                    self.panes.active = id;
                    self.board_note(&request, window, cx);
                }
            }
            Signal::Share => {
                surface.sharing.set(true);
                surface.hide();
                self.panes.active = id;
                cx.notify();
            }
            Signal::Active => {
                surface.pressed.set(Some(Instant::now()));
                crate::lockscreen::touch(cx);
                if self.panes.active != id {
                    self.panes.active = id;
                    cx.notify();
                }
            }
        }
    }

    // Native children sit above the GPUI scene, including its dialogs.
    pub(super) fn sync_surfaces(&self, window: &Window, cx: &App) {
        let blocked = self.blocked()
            || self.lookup.is_some()
            || self.palette.is_some()
            || self.prompt.is_some()
            || self.explorer.context.is_some()
            || self.explorer.batch.is_some()
            || self.explorer.vaults.is_some()
            || self.tab_menu.is_some()
            || self.slides.is_some()
            || self.agents.review.is_some()
            || self.advanced.trash_open
            || crate::overlay::covers(window, cx)
            || crate::lockscreen::is_locked(cx);
        let mut left = false;
        for pane in self.panes.items.values() {
            for (i, tab) in pane.tabs.iter().enumerate() {
                let surface = &tab.surface;
                let hidden = blocked
                    || i != pane.current
                    || (tab.board.is_none() && tab.web.is_none())
                    || tab.loading().is_some()
                    || surface.sharing.get();
                surface.blocked.set(hidden);
                // El tablero sigue al tema de la app mientras está abierto.
                let dark = theme::dark(cx);
                if tab.board.is_some()
                    && surface.dark.get().is_some_and(|known| known != dark)
                    && let Some(view) = surface.view.borrow().as_ref()
                {
                    let mode = if dark { "dark" } else { "light" };
                    let _ = view.evaluate_script(&format!("window.appTheme?.({mode:?})"));
                    surface.dark.set(Some(dark));
                }
                // Una página fuera de la vista no se guarda: ocupa decenas de MB.
                if tab.web.is_some() && i != pane.current {
                    left |= surface.free();
                } else if hidden {
                    left |= surface.hide();
                }
            }
        }
        if left {
            crate::native_focus::claim(window, cx);
        }
    }

    pub(super) fn embedded_canvas(
        &self,
        tab: &panes::Tab,
        board: &canvases::Board,
        cx: &Context<Self>,
    ) -> AnyElement {
        let surface = tab.surface.clone();
        if surface.failed.get() {
            return self.canvas_panel(board, true, cx).into_any_element();
        }
        if surface.sharing.get() {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .p_2()
                .child(
                    ui::button(
                        "return-canvas",
                        "Volver al lienzo",
                        ui::Kind::Plain,
                        true,
                        theme::of(cx),
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        surface.sharing.set(false);
                        cx.notify();
                    })),
                )
                .child(self.canvas_panel(board, false, cx))
                .into_any_element();
        }
        tab.surface.dark.set(Some(theme::dark(cx)));
        let url = themed(&board.server.local_url(), theme::dark(cx));
        // La vista web tapa lo de debajo, pero el arrastre sigue siendo de la ventana: al
        // soltar una hoja, el tablero la pone donde estaba el puntero.
        let server = board.server.clone();
        div()
            .id("canvas-drop")
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .on_drop(cx.listener(move |v, drag: &note_drag::DragNote, w, cx| {
                let at = w.mouse_position();
                v.drop_cards(drag, &server, |cards| surface.drop_at(cards, at), cx);
            }))
            .child(self.native_page(tab, url, Content::Canvas, cx))
            .into_any_element()
    }

    /// El hueco donde va la vista web de la pestaña.
    pub(super) fn native_page(
        &self,
        tab: &panes::Tab,
        url: String,
        content: Content,
        cx: &Context<Self>,
    ) -> AnyElement {
        let weak = Rc::downgrade(&tab.surface);
        let owner = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                let handle = w.window_handle();
                cx.spawn(async move |cx| {
                    if let Some(surface) = weak.upgrade()
                        && !surface.blocked.get()
                        && bounds.size.width > px(0.)
                        && bounds.size.height > px(0.)
                    {
                        // WebView2 pumps Windows messages during creation. Do not hold
                        // GPUI's App or Window borrow while the nested loop runs.
                        let Ok(Some(raw)) = handle.update(cx, |_, window, _| {
                            raw_window_handle::HasWindowHandle::window_handle(window)
                                .ok()
                                .map(|h| h.as_raw())
                        }) else {
                            return;
                        };
                        // SAFETY: resolved on this UI thread from the live parent above;
                        // there is no await or event dispatch before Wry takes the handle.
                        let parent = unsafe { raw_window_handle::WindowHandle::borrow_raw(raw) };
                        surface.place(bounds, url, content, (owner, handle), parent, cx);
                    }
                })
                .detach();
            },
        )
        .flex_1()
        .w_full()
        .min_h_0()
        .into_any_element()
    }
}

#[cfg(all(windows, test))]
mod tests {
    #[test]
    #[ignore = "Requires the Windows desktop and WebView2"]
    fn embedded_canvas_round_trip() {
        use super::*;
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::new(dir.path().to_path_buf(), Scope::Global);
        let path = dir.path().join("Prueba.ycanvas");
        yggdrasil::canvas_server::create(&path).unwrap();
        let (done, completed) = std::sync::mpsc::channel();
        const DRAW_AND_SHARE: &str = r##"
            if (typeof rev !== "undefined" && rev >= 0 && innerWidth > 100) {
                if (!list().length) {
                    create({type:"Pluma",x:10,y:20,w:30,h:40,points:[[0,0,1],[1,1,1]],size:3,color:"#345678"});
                } else if (!ops.length) {
                    document.getElementById("share").click();
                    Array.from(panel.querySelectorAll("button"))
                        .find(b=>b.textContent==="Compartir en la red local")?.click();
                }
            }
        "##;
        gpui_platform::application()
            .with_assets(crate::assets::Assets)
            .with_quit_mode(QuitMode::LastWindowClosed)
            .run(move |cx| {
                theme::init(cx);
                motion::sync(cx);
                budget::init(cx);
                let opening = cx.open_window(
                    WindowOptions {
                        focus: false,
                        ..Default::default()
                    },
                    move |_, cx| {
                        cx.new(|cx| Workspace::new(vault, vec![], cx.focus_handle(), 264., false))
                    },
                );
                cx.spawn(async move |cx| {
                    let handle = opening.await.unwrap();
                    handle
                        .update(cx, |v, w, cx| v.open_canvas(path.clone(), w, cx))
                        .unwrap();
                    for _ in 0..150 {
                        cx.background_executor()
                            .timer(Duration::from_millis(100))
                            .await;
                        let shared = handle
                            .update(cx, |v, _, _| {
                                let surface = &v.panes.current().surface;
                                if surface.sharing.get() {
                                    return true;
                                }
                                if let Some(view) = surface.view.borrow().as_ref() {
                                    view.evaluate_script(DRAW_AND_SHARE).unwrap();
                                }
                                false
                            })
                            .unwrap_or(false);
                        if shared {
                            done.send(std::fs::read_to_string(&path).unwrap().contains("Pluma"))
                                .unwrap();
                            break;
                        }
                    }
                    handle.update(cx, |_, w, _| w.remove_window()).unwrap();
                })
                .detach();
            });
        assert_eq!(completed.try_recv(), Ok(true));
    }
}
