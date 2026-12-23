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

/// Un atajo: las teclas que lo acompañan y la principal, con el código que le da el sistema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combo {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    /// ⌘ en macOS y la tecla de Windows.
    pub platform: bool,
    code: u32,
    name: String,
}

impl Default for Combo {
    fn default() -> Self {
        Self {
            control: true,
            alt: true,
            shift: false,
            platform: false,
            // `kVK_Space` y `VK_SPACE`.
            code: if cfg!(target_os = "macos") { 49 } else { 0x20 },
            name: "Espacio".into(),
        }
    }
}

impl Combo {
    /// Cómo se escribe para leerlo: «⌃ ⌥ Espacio» o «Ctrl + Alt + Espacio».
    pub fn label(&self) -> String {
        let mac = cfg!(target_os = "macos");
        let names = [
            (self.control, "⌃", "Ctrl"),
            (self.alt, "⌥", "Alt"),
            (self.shift, "⇧", "Mayús"),
            (self.platform, "⌘", "Win"),
        ];
        let mut parts: Vec<&str> = names
            .into_iter()
            .filter(|n| n.0)
            .map(|n| if mac { n.1 } else { n.2 })
            .collect();
        parts.push(&self.name);
        parts.join(if mac { " " } else { " + " })
    }

    pub fn save(&self) -> serde_json::Value {
        serde_json::json!({
            "control": self.control, "alt": self.alt, "shift": self.shift,
            "platform": self.platform, "code": self.code, "name": self.name,
            // Los códigos son de cada sistema: los de otro no valen.
            "system": std::env::consts::OS,
        })
    }

    /// El guardado, si es de este sistema y sirve.
    pub fn load(value: &serde_json::Value) -> Option<Self> {
        let on = |key: &str| value[key].as_bool().unwrap_or(false);
        let combo = Self {
            control: on("control"),
            alt: on("alt"),
            shift: on("shift"),
            platform: on("platform"),
            code: value["code"].as_u64().and_then(|n| u32::try_from(n).ok())?,
            name: value["name"].as_str()?.chars().take(24).collect(),
        };
        (value["system"] == std::env::consts::OS && combo.usable().is_ok()).then_some(combo)
    }

    /// Un atajo de todo el sistema no puede quitar a nadie una tecla de escribir.
    fn usable(&self) -> Result<(), &'static str> {
        let function = self
            .name
            .strip_prefix('F')
            .is_some_and(|n| n.parse::<u8>().is_ok());
        if function || self.control || self.platform {
            Ok(())
        } else if cfg!(target_os = "macos") {
            Err("Tiene que llevar ⌃ o ⌘, o ser una tecla de función.")
        } else {
            Err("Tiene que llevar Ctrl o la tecla de Windows, o ser una tecla de función.")
        }
    }

    /// El atajo que se acaba de pulsar.
    pub fn pressed(key: &gpui::Keystroke) -> Result<Self, &'static str> {
        let name = match key.key.as_str() {
            "space" => "Espacio".to_owned(),
            "enter" => "Intro".into(),
            "tab" => "Tab".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            "home" => "Inicio".into(),
            "end" => "Fin".into(),
            "pageup" => "RePág".into(),
            "pagedown" => "AvPág".into(),
            other => other.to_uppercase(),
        };
        let combo = Self {
            control: key.modifiers.control,
            alt: key.modifiers.alt,
            shift: key.modifiers.shift,
            platform: key.modifiers.platform,
            code: system::code(&key.key).ok_or("Esa tecla no sirve para un atajo.")?,
            name,
        };
        combo.usable().map(|_| combo)
    }
}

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
    /// `cmdKey`, `shiftKey`, `optionKey` y `controlKey`.
    const COMMAND: u32 = 0x0100;
    const SHIFT: u32 = 0x0200;
    const OPTION: u32 = 0x0800;
    const CONTROL: u32 = 0x1000;

    /// El código de la tecla que se está pulsando. Es el de su sitio en el teclado, y no el
    /// de la letra, que cambia con la distribución: lo dice el propio evento.
    pub(super) fn code(_: &str) -> Option<u32> {
        use objc2::{class, msg_send, runtime::AnyObject};
        const KEY_DOWN: usize = 10;
        // SAFETY: se llama en el hilo principal al atender una tecla; los objetos son del
        // sistema y solo se leen, comprobando antes que existen y que es una pulsación.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if app.is_null() {
                return None;
            }
            let event: *mut AnyObject = msg_send![app, currentEvent];
            if event.is_null() {
                return None;
            }
            let kind: usize = msg_send![event, type];
            if kind != KEY_DOWN {
                return None;
            }
            let code: u16 = msg_send![event, keyCode];
            Some(u32::from(code))
        }
    }

    extern "C" fn on_press(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
        super::pressed();
        0
    }

    /// Se llama en el hilo principal, que es el que reparte los eventos de Carbon.
    pub(super) fn register(combo: &super::Combo) -> Option<usize> {
        let modifiers = [
            (combo.platform, COMMAND),
            (combo.shift, SHIFT),
            (combo.alt, OPTION),
            (combo.control, CONTROL),
        ]
        .into_iter()
        .filter(|m| m.0)
        .fold(0, |all, m| all | m.1);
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
            let status = RegisterEventHotKey(combo.code, modifiers, id, target, 0, &mut hotkey);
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
                MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
                UnregisterHotKey,
            },
            WindowsAndMessaging::{GetMessageW, MSG, PostThreadMessageW, WM_HOTKEY, WM_QUIT},
        },
    };

    /// El código virtual de una tecla. Los de letras y números son los de su carácter.
    pub(super) fn code(key: &str) -> Option<u32> {
        let named = match key {
            "tab" => 0x09,
            "enter" => 0x0D,
            "space" => 0x20,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "end" => 0x23,
            "home" => 0x24,
            "left" => 0x25,
            "up" => 0x26,
            "right" => 0x27,
            "down" => 0x28,
            _ => 0,
        };
        if named != 0 {
            return Some(named);
        }
        if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
            return (1..=24).contains(&n).then_some(0x6F + n);
        }
        let mut chars = key.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if c.is_ascii_alphanumeric() => Some(c.to_ascii_uppercase() as u32),
            _ => None,
        }
    }

    /// Windows avisa del atajo al hilo que lo pidió: uno pequeño que solo espera eso.
    pub(super) fn register(combo: &super::Combo) -> Option<usize> {
        let code = combo.code;
        let modifiers = [
            (combo.platform, MOD_WIN),
            (combo.shift, MOD_SHIFT),
            (combo.alt, MOD_ALT),
            (combo.control, MOD_CONTROL),
        ]
        .into_iter()
        .filter(|m| m.0)
        .fold(MOD_NOREPEAT, |all, m| all | m.1);
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("atajo de captura".into())
            .stack_size(64 * 1024)
            .spawn(move || {
                // SAFETY: llamadas de Win32 con punteros a variables locales vivas.
                unsafe {
                    let id = GetCurrentThreadId();
                    if RegisterHotKey(std::ptr::null_mut(), 1, modifiers, code) == 0 {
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
    pub(super) fn code(_: &str) -> Option<u32> {
        None
    }

    pub(super) fn register(_: &super::Combo) -> Option<usize> {
        None
    }

    pub(super) fn unregister(_: usize) {}
}

/// Pone el atajo si no está. Devuelve si quedó puesto: otro programa puede tenerlo.
pub(super) fn register(combo: &Combo) -> bool {
    let mut held = held();
    if held.is_none() {
        *held = system::register(combo);
        if held.is_none() && SUPPORTED {
            eprintln!("No se pudo poner el atajo de la captura rápida: otro programa lo usa.");
        }
    }
    held.is_some()
}

/// Si el atajo está puesto ahora mismo.
pub(super) fn active() -> bool {
    held().is_some()
}

pub(super) fn unregister() {
    if let Some(hotkey) = held().take() {
        system::unregister(hotkey);
    }
}

#[cfg(test)]
mod tests {
    use super::Combo;

    #[test]
    fn a_shortcut_is_kept_only_if_it_is_from_here_and_safe() {
        let combo = Combo::default();
        assert_eq!(Combo::load(&combo.save()), Some(combo.clone()));
        assert!(combo.label().ends_with("Espacio"));
        let mut other = combo.save();
        other["system"] = "otro".into();
        assert_eq!(Combo::load(&other), None);
        // Sin Ctrl ni ⌘ quitaría una tecla de escribir a todos los programas.
        let bare = Combo {
            control: false,
            ..combo.clone()
        };
        assert_eq!(Combo::load(&bare.save()), None);
        let function = Combo {
            name: "F6".into(),
            alt: false,
            ..bare
        };
        assert!(Combo::load(&function.save()).is_some());
        assert_eq!(Combo::load(&serde_json::json!({ "code": -1 })), None);
    }
}
