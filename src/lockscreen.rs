//! La pantalla de bloqueo. Mientras está puesta, la ventana solo muestra esto: ni notas ni
//! atajos. La contraseña se comprueba fuera del hilo de la interfaz, porque tarda a propósito.
use crate::{
    lock,
    secret::{Secret, Submit},
    storage, theme, ui,
};
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

pub struct Gate {
    locked: bool,
    /// Último uso de la app, para bloquearla tras un rato quieta.
    last: Instant,
    field: Option<Entity<Secret>>,
    error: Option<SharedString>,
    checking: bool,
    /// Intentos fallidos seguidos y hasta cuándo hay que esperar para el siguiente.
    misses: u32,
    until: Option<Instant>,
}

impl Global for Gate {}

/// Al arrancar: bloqueada si hay contraseña puesta. Luego, cada poco, avisa al servidor MCP
/// de que sigue abierta y mira si lleva demasiado rato sin usarse.
pub fn init(cx: &mut App) {
    let locked = storage::data().ok().and_then(|d| lock::load(&d)).is_some();
    cx.set_global(Gate {
        locked,
        last: Instant::now(),
        field: None,
        error: None,
        checking: false,
        misses: 0,
        until: None,
    });
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(lock::BEAT).await;
            cx.update(tick);
        }
    })
    .detach();
}

fn tick(cx: &mut App) {
    let Ok(data) = storage::data() else { return };
    let Some(config) = lock::load(&data) else {
        return;
    };
    let gate = cx.global::<Gate>();
    if gate.locked {
        return;
    }
    let idle = Duration::from_secs(u64::from(config.idle) * 60);
    if config.idle > 0 && gate.last.elapsed() >= idle {
        lock_now(cx);
    } else {
        lock::beat(&data);
    }
}

pub fn is_locked(cx: &App) -> bool {
    cx.try_global::<Gate>().is_some_and(|g| g.locked)
}

/// La persona usó la app: el rato quieta empieza de nuevo.
pub fn touch(cx: &mut App) {
    if let Some(gate) = cx.try_global::<Gate>()
        && !gate.locked
    {
        cx.global_mut::<Gate>().last = Instant::now();
    }
}

/// Bloquea ya, si hay contraseña puesta.
pub fn lock_now(cx: &mut App) {
    let Ok(data) = storage::data() else { return };
    if lock::load(&data).is_none() {
        return;
    }
    lock::closed(&data);
    let gate = cx.global_mut::<Gate>();
    gate.locked = true;
    gate.field = None;
    gate.error = None;
    cx.refresh_windows();
}

fn attempt(cx: &mut App) {
    let gate = cx.global::<Gate>();
    if gate.checking || waiting(gate) > 0 {
        return;
    }
    let Some(field) = gate.field.clone() else {
        return;
    };
    let password = field.update(cx, |field, cx| field.take(cx));
    let Ok(data) = storage::data() else { return };
    let Some(config) = lock::load(&data) else {
        // Se quitó el bloqueo desde otro sitio: se abre sin más.
        cx.global_mut::<Gate>().locked = false;
        cx.refresh_windows();
        return;
    };
    if password.is_empty() {
        return;
    }
    cx.global_mut::<Gate>().checking = true;
    cx.refresh_windows();
    let check = cx
        .background_executor()
        .spawn(async move { config.check(&password) });
    cx.spawn(async move |cx| {
        let right = check.await;
        cx.update(|cx| {
            let gate = cx.global_mut::<Gate>();
            gate.checking = false;
            if right {
                gate.locked = false;
                gate.field = None;
                gate.misses = 0;
                gate.until = None;
                gate.error = None;
                gate.last = Instant::now();
                lock::beat(&data);
            } else {
                gate.error = Some("Esa no es la contraseña.".into());
                gate.misses += 1;
                let pause = lock::pause(gate.misses);
                gate.until = (!pause.is_zero()).then(|| Instant::now() + pause);
                count_down(cx);
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

/// Segundos que faltan para poder probar otra vez.
fn waiting(gate: &Gate) -> u64 {
    gate.until.map_or(0, |until| {
        until
            .saturating_duration_since(Instant::now())
            .as_secs_f32()
            .ceil() as u64
    })
}

/// Repinta la cuenta atrás cada segundo, hasta que se pueda volver a probar.
fn count_down(cx: &mut App) {
    if waiting(cx.global::<Gate>()) == 0 {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let left = cx.update(|cx| {
                cx.refresh_windows();
                waiting(cx.global::<Gate>())
            });
            if left == 0 {
                break;
            }
        }
    })
    .detach();
}

/// Lo que se ve con la app bloqueada.
pub fn view(window: &mut Window, cx: &mut App) -> Div {
    let t = theme::of(cx);
    let field = match cx.global::<Gate>().field.clone() {
        Some(field) => field,
        None => {
            let field = cx.new(|cx| Secret::new("Contraseña", cx));
            cx.subscribe(&field, |_, _: &Submit, cx| attempt(cx))
                .detach();
            let handle = field.read(cx).handle();
            window.focus(&handle, cx);
            cx.global_mut::<Gate>().field = Some(field.clone());
            field
        }
    };
    let gate = cx.global::<Gate>();
    let (checking, error, left) = (gate.checking, gate.error.clone(), waiting(gate));
    let label: SharedString = match left {
        _ if checking => "Comprobando…".into(),
        0 => "Desbloquear".into(),
        left => format!("Espera {left} s").into(),
    };
    div()
        .size_full()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .px(px(20.))
        .bg(t.canvas)
        .when_some(t.font.clone(), |d, font| d.font_family(font))
        .text_color(t.text)
        .child(
            div()
                .w(px(300.))
                .max_w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(ui::icon("key", 28., t.muted))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Yggdrasil está bloqueada"),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(t.muted)
                        .text_center()
                        .child("Escribe la contraseña para seguir."),
                )
                .child(field)
                .child(
                    ui::button(
                        "unlock",
                        label,
                        ui::Kind::Primary,
                        !checking && left == 0,
                        t,
                    )
                    .w_full()
                    .on_click(|_, _, cx| attempt(cx)),
                )
                .children(error.map(|e| div().text_size(px(12.5)).text_color(t.danger).child(e))),
        )
        .when(cfg!(windows), |d| d.child(ui::window_controls(window, t)))
}
