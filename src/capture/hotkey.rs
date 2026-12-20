//! El atajo de todo el sistema que abre la captura rápida, con lo que trae cada sistema y
//! sin bibliotecas: Carbon en macOS (lo que siguen usando todos para esto) y `RegisterHotKey`
//! en Windows. En Linux cada escritorio tiene su forma: allí se pone `yggdrasil --captura`
//! en un atajo del sistema.
use std::sync::{Mutex, OnceLock};
use tokio::sync::mpsc;

/// Cada pulsación del atajo, para quien escucha en la app.
static PRESSES: OnceLock<mpsc::UnboundedSender<()>> = OnceLock::new();

/// Lo que espera las pulsaciones. Solo la primera llamada recibe el receptor.
pub(super) fn listen() -> Option<mpsc::UnboundedReceiver<()>> {
    if !SUPPORTED {
        return None;
    }
    let (send, receive) = mpsc::unbounded_channel();
    PRESSES.set(send).ok()?;
    Some(receive)
}

#[cfg(any(target_os = "macos", windows))]
fn pressed() {
    if let Some(send) = PRESSES.get() {
        send.send(()).ok();
    }
}

#[cfg(target_os = "macos")]
pub const LABEL: &str = "⌃ ⌥ Espacio";
#[cfg(not(target_os = "macos"))]
pub const LABEL: &str = "Ctrl + Alt + Espacio";

#[cfg(any(target_os = "macos", windows))]
pub const SUPPORTED: bool = true;
#[cfg(not(any(target_os = "macos", windows)))]
pub const SUPPORTED: bool = false;

/// Lo que hace falta para quitar el atajo: en macOS, su referencia; en Windows, el hilo
/// que lo tiene.
static HELD: Mutex<Option<usize>> = Mutex::new(None);

fn held() -> std::sync::MutexGuard<'static, Option<usize>> {
    HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::c_void;

    #[repr(C)]
    struct HotKeyId {
        signature: u32,
        id: u32,
    }

    #[repr(C)]
    struct EventType {
        class: u32,
        kind: u32,
    }

    type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn GetApplicationEventTarget() -> *mut c_void;
        fn InstallEventHandler(
            target: *mut c_void,
            handler: Handler,
            count: u32,
            types: *const EventType,
            data: *mut c_void,
            out: *mut *mut c_void,
        ) -> i32;
        fn RegisterEventHotKey(
            key: u32,
            modifiers: u32,
            id: HotKeyId,
            target: *mut c_void,
            options: u32,
            out: *mut *mut c_void,
        ) -> i32;
        fn UnregisterEventHotKey(hotkey: *mut c_void) -> i32;
    }

    /// `'keyb'` y `kEventHotKeyPressed`.
    const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
    const HOTKEY_PRESSED: u32 = 5;
    /// `kVK_Space`, `controlKey` y `optionKey`.
    const SPACE: u32 = 49;
    const CONTROL_OPTION: u32 = 0x1000 | 0x0800;

    extern "C" fn on_press(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
        super::pressed();
        0
    }

    /// Se llama en el hilo principal, que es el que reparte los eventos de Carbon.
    pub(super) fn register() -> Option<usize> {
        static HANDLER: std::sync::Once = std::sync::Once::new();
        // SAFETY: funciones de Carbon llamadas desde el hilo principal con punteros válidos
        // durante la llamada; el manejador es una función estática que nunca se suelta.
        unsafe {
            let target = GetApplicationEventTarget();
            HANDLER.call_once(|| {
                let kind = EventType {
                    class: KEYBOARD,
                    kind: HOTKEY_PRESSED,
                };
                let mut out = std::ptr::null_mut();
                InstallEventHandler(target, on_press, 1, &kind, std::ptr::null_mut(), &mut out);
            });
            let id = HotKeyId {
                signature: u32::from_be_bytes(*b"yggd"),
                id: 1,
            };
            let mut hotkey = std::ptr::null_mut();
            let status = RegisterEventHotKey(SPACE, CONTROL_OPTION, id, target, 0, &mut hotkey);
            (status == 0 && !hotkey.is_null()).then_some(hotkey as usize)
        }
    }

    pub(super) fn unregister(hotkey: usize) {
        // SAFETY: `hotkey` es la referencia que devolvió `RegisterEventHotKey` y se quita
        // una sola vez.
        unsafe {
            UnregisterEventHotKey(hotkey as *mut c_void);
        }
    }
}

#[cfg(windows)]
mod system {
    use windows_sys::Win32::{
        System::Threading::GetCurrentThreadId,
        UI::{
            Input::KeyboardAndMouse::{
                MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_SPACE,
            },
            WindowsAndMessaging::{GetMessageW, MSG, PostThreadMessageW, WM_HOTKEY, WM_QUIT},
        },
    };

    /// Windows avisa del atajo al hilo que lo pidió: uno pequeño que solo espera eso.
    pub(super) fn register() -> Option<usize> {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("atajo de captura".into())
            .stack_size(64 * 1024)
            .spawn(move || {
                // SAFETY: llamadas de Win32 con punteros a variables locales vivas.
                unsafe {
                    let id = GetCurrentThreadId();
                    let modifiers = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
                    if RegisterHotKey(std::ptr::null_mut(), 1, modifiers, VK_SPACE as u32) == 0 {
                        send.send(None).ok();
                        return;
                    }
                    send.send(Some(id as usize)).ok();
                    let mut message: MSG = std::mem::zeroed();
                    while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                        if message.message == WM_HOTKEY {
                            super::pressed();
                        }
                    }
                    UnregisterHotKey(std::ptr::null_mut(), 1);
                }
            })
            .ok()?;
        receive.recv().ok().flatten()
    }

    pub(super) fn unregister(thread: usize) {
        // SAFETY: pide al hilo del atajo que termine; él mismo lo quita.
        unsafe {
            PostThreadMessageW(thread as u32, WM_QUIT, 0, 0);
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    pub(super) fn register() -> Option<usize> {
        None
    }

    pub(super) fn unregister(_: usize) {}
}

/// Pone el atajo si no está. Si otro programa ya lo usa, no hace nada.
pub(super) fn register() {
    let mut held = held();
    if held.is_none() {
        *held = system::register();
        if held.is_none() && SUPPORTED {
            eprintln!("No se pudo poner el atajo de la captura rápida: otro programa lo usa.");
        }
    }
}

pub(super) fn unregister() {
    if let Some(hotkey) = held().take() {
        system::unregister(hotkey);
    }
}
