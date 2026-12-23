//! Paneles modales que viven dentro de la ventana: Configuración y Bienvenida se abren
//! encima de lo que se está haciendo, sin otra ventana, y al cerrarse devuelven el foco.
use crate::{motion, theme, ui};
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

/// Lo que tarda en irse un panel; coincide con `motion::fall`.
const LEAVE: Duration = Duration::from_millis(170);

struct Slot {
    window: WindowId,
    label: &'static str,
    view: AnyView,
    /// Distingue un panel de otro para que cada uno repita su entrada.
    key: usize,
    /// Dónde estaba el foco al abrirse, para devolverlo al cerrar.
    back: Option<FocusHandle>,
    leaving: Option<Instant>,
}

#[derive(Default)]
struct Host {
    slot: Option<Slot>,
    count: usize,
}

impl Global for Host {}

/// Abre un panel en la ventana activa. `label` evita abrir dos veces el mismo; uno distinto
/// toma su lugar. `build` recibe la ventana y devuelve la vista con su foco.
pub fn open(
    label: &'static str,
    build: impl FnOnce(&mut Window, &mut App) -> (AnyView, FocusHandle) + 'static,
    cx: &mut App,
) {
    // Puede llegar a mitad de una actualización de la ventana activa.
    cx.defer(move |cx| {
        // Bloqueada no se vería, y se llevaría lo que se escribe como contraseña.
        if crate::lockscreen::is_locked(cx) {
            return;
        }
        let Some(handle) = cx
            .active_window()
            .or_else(|| cx.windows().into_iter().next())
        else {
            return;
        };
        if !cx.has_global::<Host>() {
            cx.set_global(Host::default());
        }
        let current = cx
            .global::<Host>()
            .slot
            .as_ref()
            .filter(|slot| slot.leaving.is_none())
            .map(|slot| (slot.label, slot.window));
        // Ya está abierto: no se repite.
        if current == Some((label, handle.window_id())) {
            return;
        }
        handle
            .update(cx, |_, window, cx| {
                let (view, focus) = build(window, cx);
                let (key, old) = {
                    let host = cx.global_mut::<Host>();
                    host.count += 1;
                    (host.count, host.slot.take())
                };
                let id = window.window_handle().window_id();
                // Al cambiar de panel el foco original sigue siendo el de la ventana.
                let back = match old {
                    Some(old) if old.window == id => old.back,
                    _ => window.focused(cx),
                };
                cx.global_mut::<Host>().slot = Some(Slot {
                    window: id,
                    label,
                    view,
                    key,
                    back,
                    leaving: None,
                });
                window.focus(&focus, cx);
                window.refresh();
            })
            .ok();
    });
}

/// Cierra el panel con un gesto breve y devuelve el foco a la ventana.
pub fn close(cx: &mut App) {
    let Some(slot) = cx
        .try_global::<Host>()
        .and_then(|host| host.slot.as_ref())
        .filter(|slot| slot.leaving.is_none())
    else {
        return;
    };
    let key = slot.key;
    cx.global_mut::<Host>()
        .slot
        .as_mut()
        .expect("el panel acaba de comprobarse")
        .leaving = Some(Instant::now());
    cx.refresh_windows();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(LEAVE).await;
        cx.update(|cx| finish(key, cx));
    })
    .detach();
}

fn finish(key: usize, cx: &mut App) {
    let host = cx.global_mut::<Host>();
    if host.slot.as_ref().is_none_or(|slot| slot.key != key) {
        return;
    }
    let slot = host.slot.take().expect("el panel acaba de comprobarse");
    if let Some(handle) = cx
        .windows()
        .into_iter()
        .find(|handle| handle.window_id() == slot.window)
    {
        handle
            .update(cx, |_, window, cx| {
                if let Some(back) = &slot.back {
                    window.focus(back, cx);
                }
                window.refresh();
            })
            .ok();
    }
}

/// Si hay un panel encima de esta ventana. Solo lo piden las vistas nativas incrustadas,
/// que existen en Windows y macOS.
#[cfg(any(windows, target_os = "macos"))]
pub fn covers(window: &Window, cx: &App) -> bool {
    cx.try_global::<Host>()
        .and_then(|host| host.slot.as_ref())
        .is_some_and(|slot| slot.window == window.window_handle().window_id())
}

/// El panel abierto en esta ventana, con su fondo. Va el último hijo de la ventana.
pub fn render(window: &Window, cx: &App) -> Option<AnyElement> {
    let slot = cx
        .try_global::<Host>()
        .and_then(|host| host.slot.as_ref())
        .filter(|slot| slot.window == window.window_handle().window_id())?;
    let t = theme::of(cx);
    let leaving = slot.leaving.is_some();
    let card = div().flex_none().child(slot.view.clone());
    let card = if leaving {
        motion::fall(("modal-out", slot.key), card).into_any_element()
    } else {
        motion::pop(("modal-in", slot.key), card).into_any_element()
    };
    Some(
        ui::layer(
            div()
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.))
                .child(motion::glow("modal-scrim", t.scrim, 0., !leaving).entering())
                .child(
                    div()
                        .id("modal-backdrop")
                        .absolute()
                        .inset_0()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| close(cx)),
                )
                .child(card),
        )
        .into_any_element(),
    )
}
