//! Comprobar fórmulas LaTeX con el mismo motor que la app, antes de escribirlas.
use super::arg;
use serde_json::{Value, json};
use std::io;

pub(super) fn check_formula(args: &Value, macros: &str) -> io::Result<String> {
    let latex = arg(args, "latex")?;
    let display = args["display"].as_bool() == Some(true) || args["display"] == "true";
    // Si la IA manda los `$` de alrededor, se quitan: lo que cuenta es la fórmula.
    let (inner, _) = crate::math::source(latex.trim());
    let notation = crate::math::Notation::read("", macros);
    let applied = notation.apply(inner, None);
    let reply = match crate::math::compose(&applied, display, 0) {
        Ok(_) => json!({ "ok": true, "latex": inner.trim(), "display": display }),
        Err(error) => json!({ "ok": false, "error": error }),
    };
    crate::math::forget();
    Ok(reply.to_string())
}
