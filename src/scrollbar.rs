//! Barras de desplazamiento propias, pintadas sobre una zona que se desplaza.
//!
//! El arrastre se sigue con oyentes de la ventana: aunque el cursor se salga de la barra
//! mientras se arrastra (lo normal al moverlo deprisa), la barra no se queda trabada.
use crate::theme::Theme;
use gpui::{
    App, Bounds, CursorStyle, DispatchPhase, ElementId, Entity, Hitbox, HitboxBehavior,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollHandle, Styled, Window, canvas, fill, point, px, size,
};
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// Dónde se agarró el pulgar: posición del cursor y desplazamiento de entonces.
type Grip = Cell<Option<(Pixels, Pixels)>>;

/// Lado corto mínimo del pulgar, para que siempre se pueda agarrar.
const MIN_THUMB: f32 = 32.;

/// Barra que ocupa todo su contenedor. Con `hover_only`, solo se ve con el cursor encima
/// o mientras se arrastra.
pub fn bar(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    axis: Axis,
    hover_only: bool,
    t: &'static Theme,
) -> impl IntoElement {
    let id = id.into();
    let handle = handle.clone();
    canvas(
        move |bounds, window, cx| {
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            let grip: Entity<Grip> = window.use_keyed_state(id, cx, |_, _| Cell::new(None));
            (hitbox, grip)
        },
        move |bounds, (hitbox, grip), window, cx| {
            paint(
                bounds, &hitbox, grip, &handle, axis, hover_only, t, window, cx,
            );
        },
    )
    .size_full()
}

/// Largo de la vista, recorrido posible y desplazamiento actual, a lo largo del eje.
fn measure(handle: &ScrollHandle, axis: Axis) -> (Pixels, Pixels, Pixels) {
    let (view, max, offset) = (handle.bounds().size, handle.max_offset(), handle.offset());
    match axis {
        Axis::Horizontal => (view.width, max.x, -offset.x),
        Axis::Vertical => (view.height, max.y, -offset.y),
    }
}

fn along(p: Point<Pixels>, axis: Axis) -> Pixels {
    match axis {
        Axis::Horizontal => p.x,
        Axis::Vertical => p.y,
    }
}

fn scroll_to(handle: &ScrollHandle, axis: Axis, to: Pixels) {
    let now = handle.offset();
    handle.set_offset(match axis {
        Axis::Horizontal => point(-to, now.y),
        Axis::Vertical => point(now.x, -to),
    });
}

#[allow(clippy::too_many_arguments)]
fn paint(
    bounds: Bounds<Pixels>,
    hitbox: &Hitbox,
    grip: Entity<Grip>,
    handle: &ScrollHandle,
    axis: Axis,
    hover_only: bool,
    t: &'static Theme,
    window: &mut Window,
    cx: &mut App,
) {
    let (view, max, offset) = measure(handle, axis);
    if max < px(1.) || view <= px(0.) {
        grip.read(cx).set(None);
        return;
    }
    let (length, start) = match axis {
        Axis::Horizontal => (bounds.size.width, bounds.origin.x),
        Axis::Vertical => (bounds.size.height, bounds.origin.y),
    };
    let thumb = (length * (view / (view + max)))
        .max(px(MIN_THUMB))
        .min(length);
    let room = (length - thumb).max(px(1.));
    let at = room * (offset / max).clamp(0., 1.);
    let dragging = grip.read(cx).get().is_some();
    let hovered = hitbox.is_hovered(window);
    let thumb_bounds = match axis {
        Axis::Horizontal => Bounds::new(
            point(bounds.origin.x + at, bounds.origin.y),
            size(thumb, bounds.size.height),
        ),
        Axis::Vertical => Bounds::new(
            point(bounds.origin.x, bounds.origin.y + at),
            size(bounds.size.width, thumb),
        ),
    };
    if !hover_only || hovered || dragging {
        let thick = match axis {
            Axis::Horizontal => bounds.size.height,
            Axis::Vertical => bounds.size.width,
        };
        let round = thick / 2.;
        window.paint_quad(fill(bounds, t.line.opacity(0.45)).corner_radii(round));
        let over = thumb_bounds.contains(&window.mouse_position());
        let ink = if dragging || over { t.muted } else { t.faint };
        window.paint_quad(fill(thumb_bounds, ink).corner_radii(round));
    }
    window.set_cursor_style(CursorStyle::Arrow, hitbox);

    // Pulsar el pulgar lo agarra; pulsar fuera de él lo lleva ahí y lo agarra también.
    let (down_grip, down_handle, down_hitbox) = (grip.clone(), handle.clone(), hitbox.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble
            || event.button != MouseButton::Left
            || !down_hitbox.is_hovered(window)
        {
            return;
        }
        let pos = along(event.position, axis);
        let mut from = offset;
        if !thumb_bounds.contains(&event.position) {
            let wanted = (pos - start - thumb / 2.) / room;
            from = (max * wanted.clamp(0., 1.)).max(px(0.)).min(max);
            scroll_to(&down_handle, axis, from);
        }
        down_grip.read(cx).set(Some((pos, from)));
        cx.stop_propagation();
        window.prevent_default();
        window.refresh();
    });
    if !dragging {
        return;
    }
    let (move_grip, move_handle) = (grip.clone(), handle.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let Some((pos, from)) = move_grip.read(cx).get() else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            move_grip.read(cx).set(None);
            window.refresh();
            return;
        }
        let moved = (along(event.position, axis) - pos) * (max / room);
        scroll_to(&move_handle, axis, (from + moved).max(px(0.)).min(max));
        cx.stop_propagation();
        window.refresh();
    });
    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture {
            grip.read(cx).set(None);
            window.refresh();
        }
    });
}
