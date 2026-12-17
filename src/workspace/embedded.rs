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

#[derive(Default)]
pub(super) struct Surface {
    view: RefCell<Option<WebView>>,
    showing: Cell<bool>,
    creating: Cell<bool>,
    blocked: Cell<bool>,
    sharing: Cell<bool>,
    failed: Cell<bool>,
    bounds: Cell<Option<Bounds<Pixels>>>,
}

impl Surface {
    fn hide(&self) {
        if self.showing.replace(false)
            && let Some(view) = self.view.borrow().as_ref()
        {
            let _ = view.set_visible(false);
        }
    }

    fn place(
        self: &Rc<Self>,
        bounds: Bounds<Pixels>,
        url: String,
        owner: WeakEntity<Workspace>,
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
        let mut context = WebContext::new(dirs::cache_dir().map(|p| p.join("Yggdrasil/Canvas")));
        let origin = url.split('#').next().unwrap().to_string();
        let result = WebViewBuilder::new_with_web_context(&mut context)
            .with_url(url)
            .with_bounds(rect)
            .with_navigation_handler(move |dest| {
                dest.split('#').next() == Some(&origin) || dest.starts_with("blob:")
            })
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |msg| match msg.body().as_str() {
                "share" => {
                    let _ = tx.try_send(true);
                }
                "active" => {
                    let _ = tx.try_send(false);
                }
                _ => {}
            })
            .build_as_child(&parent);
        self.creating.set(false);
        match result {
            Ok(view) => {
                self.bounds.set(Some(bounds));
                self.showing.set(true);
                *self.view.borrow_mut() = Some(view);
                let weak = Rc::downgrade(self);
                cx.spawn(async move |cx| {
                    while let Some(share) = rx.recv().await {
                        let Some(surface) = weak.upgrade() else { break };
                        if owner
                            .update(cx, |v, cx| {
                                if let Some((&id, _)) = v
                                    .panes
                                    .items
                                    .iter()
                                    .find(|(_, pane)| Rc::ptr_eq(&pane.tab().surface, &surface))
                                {
                                    if share {
                                        surface.sharing.set(true);
                                        surface.hide();
                                    }
                                    if share || v.panes.active != id {
                                        v.panes.active = id;
                                        cx.notify();
                                    }
                                }
                            })
                            .is_err()
                        {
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
    // Native children sit above the GPUI scene, including its dialogs.
    pub(super) fn sync_surfaces(&self) {
        let blocked = self.blocked()
            || self.lookup.is_some()
            || self.palette.is_some()
            || self.prompt.is_some()
            || self.explorer.context.is_some()
            || self.explorer.batch.is_some()
            || self.explorer.vaults.is_some();
        for pane in self.panes.items.values() {
            for (i, tab) in pane.tabs.iter().enumerate() {
                let surface = &tab.surface;
                let hidden = blocked
                    || i != pane.current
                    || tab.board.is_none()
                    || tab.loading().is_some()
                    || surface.sharing.get();
                surface.blocked.set(hidden);
                if hidden {
                    surface.hide();
                }
            }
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
        let weak = Rc::downgrade(&surface);
        let owner = cx.weak_entity();
        let url = board.server.local_url();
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
                        surface.place(bounds, url, owner, parent, cx);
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
