//! Quién está conectado por MCP. Cada servidor MCP deja en la carpeta de datos dos archivos:
//! `<id>.json` con quién es y qué hizo por última vez, y `<id>.lock`, que tiene bloqueado
//! mientras vive. Si la app consigue bloquear el `.lock`, el proceso ya no existe (se cerró o
//! se cayó) y borra los dos. Así funciona igual en macOS, Linux y Windows, sin preguntar al
//! sistema por procesos.
use crate::storage;
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Más tiempo que este sin usar ninguna herramienta y ya no cuenta como «trabajando».
pub const BUSY_MS: u64 = 2 * 60 * 1000;
/// Agentes que se enseñan como mucho: no hay más memoria que la de unos pocos.
const MAX: usize = 20;

fn folder(data: &Path) -> PathBuf {
    data.join("agentes")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// La presencia de este servidor MCP. Al soltarla se borran sus archivos.
pub struct Presence {
    lock: File,
    json: PathBuf,
    who: String,
    since: u64,
}

impl Presence {
    pub fn start(data: &Path, who: &str) -> io::Result<Self> {
        let dir = folder(data);
        fs::create_dir_all(&dir)?;
        let id = uuid::Uuid::new_v4().simple().to_string();
        let lock = File::create_new(dir.join(format!("{id}.lock")))?;
        lock.try_lock().map_err(io::Error::other)?;
        let presence = Self {
            lock,
            json: dir.join(format!("{id}.json")),
            who: who.to_owned(),
            since: now(),
        };
        presence.write("")?;
        Ok(presence)
    }

    fn write(&self, tool: &str) -> io::Result<()> {
        let value = json!({ "who": self.who, "since": self.since, "last": now(), "tool": tool });
        storage::prepare(&self.json, &value)?.persist(&self.json)?;
        Ok(())
    }

    /// Acaba de usar una herramienta.
    pub fn touch(&self, tool: &str) {
        self.write(tool).ok();
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        fs::remove_file(&self.json).ok();
        self.lock.unlock().ok();
        fs::remove_file(self.json.with_extension("lock")).ok();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub who: String,
    /// Milisegundos desde 1970.
    pub since: u64,
    pub last: u64,
    /// La última herramienta que usó; vacía si aún no usó ninguna.
    pub tool: String,
}

impl Agent {
    pub fn busy(&self, now: u64) -> bool {
        !self.tool.is_empty() && now.saturating_sub(self.last) < BUSY_MS
    }
}

/// Los agentes conectados ahora, del que trabajó hace menos al que más. Borra los que ya no
/// están.
pub fn connected(data: &Path) -> Vec<Agent> {
    let dir = folder(data);
    let mut agents = Vec::new();
    for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = item.path();
        if path.extension().is_none_or(|x| x != "lock") {
            continue;
        }
        let json = path.with_extension("json");
        let Ok(lock) = File::options().write(true).open(&path) else {
            continue;
        };
        if lock.try_lock().is_ok() {
            // Nadie lo tenía: su servidor ya no vive.
            drop(lock);
            fs::remove_file(&json).ok();
            fs::remove_file(&path).ok();
            continue;
        }
        let Some(value) = fs::read(&json)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        else {
            continue;
        };
        let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
        agents.push(Agent {
            who: text("who"),
            since: value["since"].as_u64().unwrap_or_default(),
            last: value["last"].as_u64().unwrap_or_default(),
            tool: text("tool"),
        });
    }
    agents.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.who.cmp(&b.who)));
    agents.truncate(MAX);
    agents.shrink_to_fit();
    agents
}

#[cfg(test)]
mod tests {
    use super::{Presence, connected, folder};
    use std::{fs, io};

    #[test]
    fn an_agent_is_seen_while_it_lives_and_cleaned_when_it_goes() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let data = dir.path();
        assert!(connected(data).is_empty());
        let presence = Presence::start(data, "claude")?;
        presence.touch("edit_note");
        let agents = connected(data);
        assert_eq!(agents.len(), 1);
        assert_eq!(
            (agents[0].who.as_str(), agents[0].tool.as_str()),
            ("claude", "edit_note")
        );
        assert!(agents[0].busy(agents[0].last + 1000));
        assert!(!agents[0].busy(agents[0].last + super::BUSY_MS + 1));
        drop(presence);
        assert!(connected(data).is_empty());
        assert_eq!(fs::read_dir(folder(data))?.count(), 0);
        // Un servidor que se cayó deja sus archivos sin bloquear: se borran al mirar.
        fs::write(folder(data).join("x.lock"), "")?;
        fs::write(folder(data).join("x.json"), r#"{"who":"viejo"}"#)?;
        assert!(connected(data).is_empty());
        assert_eq!(fs::read_dir(folder(data))?.count(), 0);
        Ok(())
    }
}
