//! Sacar hojas de la ventana en Windows: GPUI solo sabe hacerlo en macOS y Wayland. Cuando un
//! arrastre de hojas cruza el borde de la ventana, el de GPUI se cancela y sigue uno del sistema
//! (OLE), con los archivos de las hojas, como si salieran del Explorador. Así llegan a un agente,
//! a una terminal o a una carpeta.
use std::path::{Path, PathBuf};

use windows::Win32::{
    Foundation::HWND,
    System::{
        Com::{CoTaskMemFree, IDataObject},
        Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK},
    },
    UI::Shell::{
        BHID_DataObject, Common::ITEMIDLIST, IShellItemArray, SHCreateShellItemArrayFromIDLists,
        SHDoDragDrop, SHParseDisplayName,
    },
};
use windows_core::HSTRING;

/// Las rutas que el sistema entiende, cada una con su identificador de la shell. Se sueltan al
/// salir de aquí.
struct Pidls(Vec<*mut ITEMIDLIST>);

impl Drop for Pidls {
    fn drop(&mut self) {
        for pidl in self.0.drain(..) {
            // SAFETY: cada puntero lo reservó SHParseDisplayName y se libera una sola vez.
            unsafe { CoTaskMemFree(Some(pidl as *const _)) };
        }
    }
}

fn pidl(path: &Path) -> Option<*mut ITEMIDLIST> {
    let mut out = std::ptr::null_mut();
    // La shell no entiende las rutas `\\?\` que deja `canonicalize`: se le pasa la de siempre.
    let plain = path.to_string_lossy();
    let plain = plain.strip_prefix(r"\\?\").unwrap_or(&plain);
    let name = HSTRING::from(plain);
    // SAFETY: `name` vive durante la llamada y `out` es una variable local.
    unsafe { SHParseDisplayName(&name, None, &mut out, 0, None) }.ok()?;
    (!out.is_null()).then_some(out)
}

/// Arrastra `paths` fuera de la ventana `hwnd` hasta que se sueltan. Bloquea mientras dura: el
/// sistema mueve los mensajes de la ventana entretanto, así que no se puede llamar con la app
/// prestada. Devuelve si alguien los recibió.
pub(super) fn run(hwnd: isize, paths: &[PathBuf]) -> bool {
    let pidls = Pidls(paths.iter().filter_map(|p| pidl(p)).collect());
    if pidls.0.is_empty() {
        return false;
    }
    let list: Vec<*const ITEMIDLIST> = pidls.0.iter().map(|p| *p as *const _).collect();
    // SAFETY: los identificadores siguen vivos en `pidls` mientras dura el arrastre.
    let result = unsafe {
        SHCreateShellItemArrayFromIDLists(&list)
            .and_then(|items: IShellItemArray| {
                items.BindToHandler::<_, IDataObject>(None, &BHID_DataObject)
            })
            .and_then(|data| {
                SHDoDragDrop(
                    Some(HWND(hwnd as *mut _)),
                    &data,
                    None,
                    DROPEFFECT_COPY | DROPEFFECT_LINK,
                )
            })
    };
    drop(pidls);
    result.is_ok_and(|effect| effect.0 != 0)
}
