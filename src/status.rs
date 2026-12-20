//! Estados de una nota: activa, en espera, completada o descartada. Se guardan en el principio
//! del archivo como `estado: activa`, para que cualquier programa los lea y los cambie.
use crate::properties::{self, Value};

/// La propiedad donde se guarda.
pub const KEY: &str = "estado";
/// También se lee `status`, la de Obsidian y otras apps, pero se escribe siempre `estado`.
const ALIAS: &str = "status";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Status {
    Active,
    Waiting,
    Done,
    Dropped,
}

impl Status {
    pub const ALL: [Self; 4] = [Self::Active, Self::Waiting, Self::Done, Self::Dropped];

    /// Cómo se escribe en el archivo.
    pub fn word(self) -> &'static str {
        match self {
            Self::Active => "activa",
            Self::Waiting => "en espera",
            Self::Done => "completada",
            Self::Dropped => "descartada",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Activa",
            Self::Waiting => "En espera",
            Self::Done => "Completada",
            Self::Dropped => "Descartada",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Active => "status-active",
            Self::Waiting => "status-waiting",
            Self::Done => "status-done",
            Self::Dropped => "status-dropped",
        }
    }

    /// Su color, legible sobre el fondo claro u oscuro.
    pub fn color(self, dark: bool) -> gpui::Hsla {
        let hex = match (self, dark) {
            (Self::Active, false) => 0x2f6fca,
            (Self::Active, true) => 0x6aa3f0,
            (Self::Waiting, false) => 0xb07400,
            (Self::Waiting, true) => 0xe5a33d,
            (Self::Done, false) => 0x2f7d43,
            (Self::Done, true) => 0x5fbf74,
            (Self::Dropped, false) => 0xb8392c,
            (Self::Dropped, true) => 0xf08070,
        };
        gpui::rgb(hex).into()
    }

    /// Lee un estado escrito a mano: sin mayúsculas ni tildes, en español o en inglés.
    pub fn parse(text: &str) -> Option<Self> {
        let plain: String = text
            .trim()
            .chars()
            .map(|c| match c {
                'á' | 'Á' => 'a',
                'é' | 'É' => 'e',
                'í' | 'Í' => 'i',
                'ó' | 'Ó' => 'o',
                'ú' | 'Ú' => 'u',
                '-' | '_' => ' ',
                c => c.to_ascii_lowercase(),
            })
            .collect();
        match plain.as_str() {
            "activa" | "activo" | "active" | "en curso" | "in progress" | "doing" => {
                Some(Self::Active)
            }
            "en espera" | "espera" | "pausada" | "waiting" | "on hold" | "paused" => {
                Some(Self::Waiting)
            }
            "completada" | "completado" | "hecha" | "hecho" | "done" | "completed" => {
                Some(Self::Done)
            }
            "descartada" | "descartado" | "cancelada" | "dropped" | "cancelled" | "canceled" => {
                Some(Self::Dropped)
            }
            _ => None,
        }
    }
}

/// El estado de una nota por su texto.
pub fn of(text: &str) -> Option<Status> {
    let read = |key| match properties::get(text, key)? {
        Value::Text(word) => Status::parse(&word),
        _ => None,
    };
    read(KEY).or_else(|| read(ALIAS))
}

/// Pone (o quita, con `None`) el estado de una nota. Una propiedad `status` que lo decía se
/// cambia por `estado`, para no dejar dos que se contradigan.
pub fn set(text: &str, status: Option<Status>) -> Result<String, String> {
    let text = match properties::get(text, ALIAS) {
        Some(Value::Text(word)) if Status::parse(&word).is_some() => {
            properties::set(text, ALIAS, None)?
        }
        _ => text.to_owned(),
    };
    let value = status.map(|s| Value::Text(s.word().to_owned()));
    properties::set(&text, KEY, value.as_ref())
}

/// Casillas de la nota: cuántas están marcadas y cuántas hay. No cuenta las que van en un
/// bloque de código ni en el principio del archivo.
pub fn tasks(text: &str) -> (u16, u16) {
    let (mut done, mut total) = (0u16, 0u16);
    let mut fence: Option<&str> = None;
    let body = properties::body(text);
    for line in body.lines() {
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m));
        match (fence, marker) {
            (None, Some(m)) => {
                fence = Some(m);
                continue;
            }
            (Some(open), Some(m)) if open == m => {
                fence = None;
                continue;
            }
            (Some(_), _) => continue,
            _ => {}
        }
        let rest = if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            rest
        } else {
            let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
            match trimmed[digits..]
                .strip_prefix(". ")
                .or(trimmed[digits..].strip_prefix(") "))
            {
                Some(rest) if digits > 0 => rest,
                _ => continue,
            }
        };
        let checked = match rest.get(..3) {
            Some("[ ]") => false,
            Some("[x]" | "[X]") => true,
            _ => continue,
        };
        if rest[3..].is_empty() || rest[3..].starts_with(' ') {
            total = total.saturating_add(1);
            done = done.saturating_add(checked as u16);
        }
    }
    (done, total)
}

#[cfg(test)]
mod tests {
    use super::{Status, of, set, tasks};

    #[test]
    fn counts_the_boxes_of_a_note() {
        let text = "---\ntags: [a]\n---\n- [x] pan\n- [ ] leche\n  * [X] dentro\n1. [ ] uno\n\
                    - [x]pegado\n- normal\n```\n- [ ] en código\n```\n+ [ ]\n";
        assert_eq!(tasks(text), (2, 5));
        assert_eq!(tasks("Sin casillas.\n"), (0, 0));
    }

    #[test]
    fn reads_what_a_person_writes() {
        assert_eq!(Status::parse(" Activa "), Some(Status::Active));
        assert_eq!(Status::parse("en-espera"), Some(Status::Waiting));
        assert_eq!(Status::parse("Completada"), Some(Status::Done));
        assert_eq!(Status::parse("cancelled"), Some(Status::Dropped));
        assert_eq!(Status::parse("quizá"), None);
        for status in Status::ALL {
            assert_eq!(Status::parse(status.word()), Some(status));
        }
    }

    #[test]
    fn lives_in_the_front_matter() {
        let text = "# Viaje\n\nTexto.\n";
        let active = set(text, Some(Status::Active)).unwrap();
        assert_eq!(active, "---\nestado: activa\n---\n# Viaje\n\nTexto.\n");
        assert_eq!(of(&active), Some(Status::Active));
        let waiting = set(&active, Some(Status::Waiting)).unwrap();
        assert_eq!(of(&waiting), Some(Status::Waiting));
        assert!(waiting.contains("estado: en espera"));
        // Quitarlo deja la nota como estaba.
        assert_eq!(set(&waiting, None).unwrap(), text);
        assert_eq!(of(text), None);
        // Un `status` de otra app se lee, y al cambiarlo pasa a `estado`.
        let other = "---\nstatus: done\ntags: [a]\n---\nx\n";
        assert_eq!(of(other), Some(Status::Done));
        let changed = set(other, Some(Status::Active)).unwrap();
        assert_eq!(changed, "---\ntags: [a]\nestado: activa\n---\nx\n");
        // Un `status` que no es un estado se respeta.
        let free = set("---\nstatus: borrador\n---\n", Some(Status::Done)).unwrap();
        assert!(free.contains("status: borrador") && free.contains("estado: completada"));
    }
}
