//! Expresiones de filtro de las Bases. Provisional hasta la tarea 2.

#[derive(Debug, Clone, PartialEq)]
pub struct Expr(String);

impl Expr {
    pub fn parse(text: &str) -> Result<Expr, String> {
        Ok(Expr(text.to_owned()))
    }
}
