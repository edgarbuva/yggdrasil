//! Registro de errores internos. Si algo rompe, la app se cierra sin decir nada (en Windows ni
//! siquiera hay consola): esto deja escrito qué fue y dónde, para poder arreglarlo.
//!
//! Se queda en el equipo, en la carpeta de datos, y no lleva texto de las hojas.
use std::{
    backtrace::Backtrace,
    fs, io,
    panic::{self, PanicHookInfo},
    path::{Path, PathBuf},
};

const FILE: &str = "errores.log";
/// Lo que puede ocupar como mucho; al pasarse, se queda lo último.
const MOST: usize = 64 * 1024;
/// Lo que puede ocupar un error, para que quepan varios.
const ENTRY: usize = 12 * 1024;

pub fn path() -> io::Result<PathBuf> {
    Ok(crate::storage::data()?.join(FILE))
}

/// Desde aquí, todo error interno queda escrito antes de que la app se cierre.
pub fn install() {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        // Si no se puede escribir no hay nada más que hacer: ya se está cerrando.
        path().and_then(|path| append(&path, &entry(info))).ok();
        before(info);
    }));
}

fn entry(info: &PanicHookInfo) -> String {
    let what = info.payload_as_str().map_or_else(String::new, redact);
    let place = info.location().map(ToString::to_string).unwrap_or_default();
    let thread = std::thread::current();
    let mut text = format!(
        "== {} · Drasil {} · {} {} · hilo {}\n{what}\nen {place}\n{}",
        jiff::Zoned::now().strftime("%Y-%m-%d %H:%M:%S"),
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        thread.name().unwrap_or("sin nombre"),
        Backtrace::force_capture(),
    );
    text.truncate(text.floor_char_boundary(ENTRY));
    text.push_str("\n\n");
    text
}

/// Quita del mensaje lo que pueda ser texto de una hoja: Rust cita entero el que se cortó mal,
/// y los errores llevan el suyo entre comillas.
fn redact(message: &str) -> String {
    let mut text = match message.split_once(" of `") {
        Some((start, _)) => format!("{start} of …"),
        None => message.to_owned(),
    };
    if let (Some(from), Some(to)) = (text.find('"'), text.rfind('"')) {
        text.replace_range(from..=to, "\"…\"");
    }
    text
}

fn append(path: &Path, entry: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut log = match fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    log.push_str(entry);
    let extra = log.len().saturating_sub(MOST);
    fs::write(path, &log[log.ceil_char_boundary(extra)..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// No es una prueba: la lanza la de abajo en otro proceso, para romperlo sin que afecte
    /// a las demás.
    #[test]
    #[ignore = "Rompe a propósito; la lanza an_internal_error_is_written_down"]
    fn breaks_on_purpose() {
        install();
        let secret = String::from("añoranza secreta");
        let _ = &secret[..std::hint::black_box(2)];
    }

    #[test]
    fn an_internal_error_is_written_down() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("sin crear");
        let run = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "crash::tests::breaks_on_purpose"])
            .env("YGGDRASIL_DATA", &data)
            .output()
            .unwrap();
        assert!(!run.status.success());
        let log = fs::read_to_string(data.join(FILE)).unwrap_or_default();
        assert!(log.contains(env!("CARGO_PKG_VERSION")), "{log}");
        assert!(log.contains(std::env::consts::OS), "{log}");
        assert!(log.contains("crash.rs:"), "{log}");
        assert!(log.contains("char boundary"), "{log}");
        // Lo escrito en una hoja no sale en el registro.
        assert!(!log.contains("secreta"), "{log}");
    }

    #[test]
    fn the_log_keeps_the_last_errors_and_stays_small() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        for n in 0..40 {
            append(&path, &format!("error {n} {}\n", "ñ".repeat(2000))).unwrap();
        }
        let log = fs::read_to_string(&path).unwrap_or_default();
        assert!(log.len() <= MOST, "{}", log.len());
        assert!(log.contains("error 39 ") && log.contains("error 38 "));
        assert!(!log.contains("error 0 "));
    }

    #[test]
    fn messages_lose_the_text_of_the_note() {
        let quoted =
            redact("called `Result::unwrap()` on an `Err` value: Bad(\"mi \\\"nota\\\"\")");
        assert_eq!(
            quoted,
            "called `Result::unwrap()` on an `Err` value: Bad(\"…\")"
        );
        assert_eq!(
            redact("called `Option::unwrap()` on a `None` value"),
            "called `Option::unwrap()` on a `None` value"
        );
    }
}
