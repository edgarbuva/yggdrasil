//! Devolver memoria cuando deja de hacer falta.
//!
//! Al cerrar notas, la vista previa o la ventana deja de estar delante, se sueltan las
//! imágenes y lecturas guardadas que ya no se ven y se pide al sistema que recupere la
//! memoria libre. Sin esto, el montón del proceso se queda con lo que llegó a ocupar en
//! su punto más alto aunque ya no lo use.
use gpui::Window;

/// Suelta lo guardado que se puede rehacer y devuelve al sistema la memoria libre.
pub fn release(window: &mut Window) {
    crate::drawing::forget(window);
    crate::sketch::forget();
    crate::diagram::forget();
    crate::formula::forget(window);
    give_back();
}

#[cfg(windows)]
fn give_back() {
    use windows_sys::Win32::System::{
        Memory::{GetProcessHeap, HeapCompact},
        Threading::{GetCurrentProcess, SetProcessWorkingSetSize},
    };
    // SAFETY: solo se pasan el montón y el proceso propios, que siempre son válidos.
    unsafe {
        HeapCompact(GetProcessHeap(), 0);
        // Con los dos límites a usize::MAX, Windows saca de la memoria física las páginas
        // que no se están usando. Si vuelven a hacer falta, se recuperan solas.
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(not(windows))]
fn give_back() {}
