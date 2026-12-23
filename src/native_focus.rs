//! El teclado del sistema y el foco de GPUI son dos cosas. Una vista web incrustada (un
//! tablero, una página) se queda con el del sistema: al ocultarla para enseñar un diálogo, el
//! campo se ve enfocado pero las teclas siguen yendo a la web, hasta cambiar de app y volver.
//!
//! Todo campo de texto llama a `claim` cuando recibe el foco, así que un campo nuevo no tiene
//! que hacer nada.
use gpui::{App, FocusHandle, Window};

/// Recuerda si un campo ya tenía el foco, para reclamar el teclado una vez por cada entrada.
#[derive(Default)]
pub struct Claim(bool);

impl Claim {
    /// Se llama al pintar el campo.
    pub fn follow(&mut self, focus: &FocusHandle, window: &Window, cx: &App) {
        let focused = focus.is_focused(window);
        if focused && !std::mem::replace(&mut self.0, focused) {
            claim(window, cx);
        }
        self.0 = focused;
    }
}

/// Devuelve el teclado del sistema a la ventana. Va en diferido: el sistema responde con
/// mensajes a la ventana, que ahora está prestada.
pub fn claim(window: &Window, cx: &App) {
    #[cfg(any(windows, target_os = "macos"))]
    {
        let Some(raw) = raw_window_handle::HasWindowHandle::window_handle(window)
            .ok()
            .map(|handle| handle.as_raw())
        else {
            return;
        };
        let handle = window.window_handle();
        cx.spawn(async move |cx| {
            // La ventana pudo cerrarse entre medias, y entonces `raw` ya no vale.
            if handle.update(cx, |_, _, _| ()).is_ok() {
                system::claim(raw);
            }
        })
        .detach();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = (window, cx);
}

#[cfg(windows)]
mod system {
    use raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetActiveWindow, GetFocus, SetFocus};

    pub fn claim(raw: RawWindowHandle) {
        let RawWindowHandle::Win32(raw) = raw else {
            return;
        };
        let window = raw.hwnd.get() as windows_sys::Win32::Foundation::HWND;
        // SAFETY: es la ventana de este hilo, que sigue abierta. Si la activa es otra, no se le
        // quita el teclado.
        unsafe {
            if GetActiveWindow() == window && GetFocus() != window {
                SetFocus(window);
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use objc2::{msg_send, rc::Retained, runtime::AnyObject};
    use raw_window_handle::RawWindowHandle;

    pub fn claim(raw: RawWindowHandle) {
        let RawWindowHandle::AppKit(raw) = raw else {
            return;
        };
        let view = raw.ns_view.as_ptr().cast::<AnyObject>();
        // SAFETY: la vista es la de una ventana abierta y esto corre en el hilo principal.
        unsafe {
            let window: Option<Retained<AnyObject>> = msg_send![&*view, window];
            if let Some(window) = window {
                let _: bool = msg_send![&*window, makeFirstResponder: view];
            }
        }
    }
}
