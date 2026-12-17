//! Requisitos de versión al estilo semver: `>=1.4.0`, `^1`, `>=1.4.0, <2`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Ge,
    Gt,
    Le,
    Lt,
    Eq,
    Caret,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Requirement(Vec<(Op, [u64; 3])>);

/// `1`, `1.4` o `1.4.0`; lo que va tras `-` o `+` (prerelease, build) no cuenta.
fn numbers(text: &str) -> Option<[u64; 3]> {
    let core = text.trim().split(['-', '+']).next()?;
    let mut out = [0; 3];
    let mut parts = core.split('.');
    for (n, slot) in out.iter_mut().enumerate() {
        match parts.next() {
            Some(part) => *slot = part.parse().ok()?,
            None if n > 0 => break,
            None => return None,
        }
    }
    parts.next().is_none().then_some(out)
}

/// El techo exclusivo de `^v`: sube el primer número que no es cero.
fn caret_limit(v: [u64; 3]) -> [u64; 3] {
    match v {
        [0, 0, patch] => [0, 0, patch + 1],
        [0, minor, _] => [0, minor + 1, 0],
        [major, _, _] => [major + 1, 0, 0],
    }
}

impl Requirement {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut out = Vec::new();
        for part in text.split(',').map(str::trim) {
            let (op, rest) = [
                (">=", Op::Ge),
                ("<=", Op::Le),
                (">", Op::Gt),
                ("<", Op::Lt),
                ("=", Op::Eq),
                ("^", Op::Caret),
            ]
            .iter()
            .find_map(|(sign, op)| part.strip_prefix(sign).map(|rest| (*op, rest)))
            .unwrap_or((Op::Eq, part));
            let Some(v) = numbers(rest) else {
                return Err(format!("«{text}» no es un requisito de versión."));
            };
            out.push((op, v));
        }
        Ok(Self(out))
    }

    pub fn matches(&self, version: &str) -> bool {
        let Some(v) = numbers(version) else {
            return false;
        };
        self.0.iter().all(|(op, want)| match op {
            Op::Ge => v >= *want,
            Op::Gt => v > *want,
            Op::Le => v <= *want,
            Op::Lt => v < *want,
            Op::Eq => v == *want,
            Op::Caret => v >= *want && v < caret_limit(*want),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(req: &str, version: &str) -> bool {
        Requirement::parse(req).unwrap().matches(version)
    }

    #[test]
    fn requirements_follow_semver() {
        assert!(ok(">=1.4.0", "1.4.0"));
        assert!(ok(">=1.4.0", "2.0.1"));
        assert!(!ok(">=1.4.0", "1.3.9"));
        assert!(ok("^1", "1.9.0"));
        assert!(!ok("^1", "2.0.0"));
        assert!(!ok("^1", "0.9.0"));
        assert!(ok(">=1.4.0, <2", "1.7.3"));
        assert!(!ok(">=1.4.0, <2", "2.0.0"));
        assert!(ok("^0.3", "0.3.7"));
        assert!(!ok("^0.3", "0.4.0"));
        assert!(ok("1.2.3", "1.2.3"));
        assert!(!ok("=1.2.3", "1.2.4"));
        assert!(ok("<=1.4", "1.4.0"));
        assert!(ok(">1.4.0", "1.4.1-beta"));
        assert!(Requirement::parse("a lo grande").is_err());
        assert!(Requirement::parse("").is_err());
    }
}
