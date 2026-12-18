//! Bloqueo de la app con contraseña. De la contraseña solo se guarda su huella, hecha con un
//! derivador lento (PBKDF2 con SHA-256) y una sal propia. No usa GPUI: el servidor MCP lo lee
//! para no responder mientras la app está bloqueada.
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::{
    io,
    path::Path,
    time::{Duration, SystemTime},
};

const KEY: &str = "lock";
/// Vueltas del derivador: lo bastante lento para que probar contraseñas salga caro.
const ROUNDS: u32 = if cfg!(test) { 1_000 } else { 600_000 };
/// Archivo que la app toca cada poco mientras está desbloqueada.
const OPEN: &str = "desbloqueada";
/// Si la app lleva más que esto sin tocarlo, se da por cerrada o bloqueada.
pub const BEAT: Duration = Duration::from_secs(20);
const STALE: Duration = Duration::from_secs(90);
/// Lo que hay que esperar tras fallar `misses` veces seguidas: nada las dos primeras, luego
/// cada vez más, hasta un minuto.
pub fn pause(misses: u32) -> Duration {
    Duration::from_secs(match misses {
        0..3 => 0,
        3 => 5,
        4 => 15,
        5 => 30,
        _ => 60,
    })
}

/// Lo más corto que se admite como contraseña.
pub const MIN: usize = 4;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    salt: String,
    hash: String,
    rounds: u32,
    /// Minutos sin usarla tras los que se bloquea; 0, solo al abrir.
    #[serde(default)]
    pub idle: u32,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn derive(password: &str, salt: &str, rounds: u32) -> String {
    let mut out = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), salt.as_bytes(), rounds, &mut out);
    hex(&out)
}

impl Config {
    /// Comprueba una contraseña sin cortar en el primer carácter distinto.
    pub fn check(&self, password: &str) -> bool {
        let found = derive(password, &self.salt, self.rounds);
        found.len() == self.hash.len()
            && found
                .bytes()
                .zip(self.hash.bytes())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0
    }
}

/// El bloqueo, si hay uno puesto.
pub fn load(data: &Path) -> Option<Config> {
    crate::storage::setting_in(data, KEY).and_then(|v| serde_json::from_value(v).ok())
}

fn write(data: &Path, config: Option<&Config>) -> io::Result<()> {
    let value = config.map_or(serde_json::Value::Null, |c| {
        serde_json::to_value(c).unwrap_or_default()
    });
    crate::storage::revise(data, KEY, |_| value)
}

/// Pone (o cambia) la contraseña. Tarda: llámalo fuera del hilo de la interfaz.
pub fn set(data: &Path, password: &str, idle: u32) -> io::Result<()> {
    if password.chars().count() < MIN {
        return Err(io::Error::other(format!(
            "La contraseña necesita al menos {MIN} caracteres."
        )));
    }
    let salt = uuid::Uuid::new_v4().simple().to_string();
    let config = Config {
        hash: derive(password, &salt, ROUNDS),
        salt,
        rounds: ROUNDS,
        idle,
    };
    write(data, Some(&config))
}

pub fn set_idle(data: &Path, idle: u32) -> io::Result<()> {
    match load(data) {
        Some(mut config) => {
            config.idle = idle;
            write(data, Some(&config))
        }
        None => Ok(()),
    }
}

/// Quita el bloqueo.
pub fn clear(data: &Path) -> io::Result<()> {
    write(data, None)?;
    std::fs::remove_file(data.join(OPEN)).ok();
    Ok(())
}

/// La app está abierta y desbloqueada: lo apunta para el servidor MCP.
pub fn beat(data: &Path) {
    std::fs::write(data.join(OPEN), b"").ok();
}

/// La app se bloqueó o se cierra.
pub fn closed(data: &Path) {
    std::fs::remove_file(data.join(OPEN)).ok();
}

/// Si el servidor MCP puede responder: sin bloqueo puesto, siempre; con él, solo mientras la
/// app está abierta y desbloqueada.
pub fn mcp_allowed(data: &Path) -> Result<(), String> {
    if load(data).is_none() {
        return Ok(());
    }
    let fresh = std::fs::metadata(data.join(OPEN))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| SystemTime::now().duration_since(at).ok())
        .is_some_and(|age| age < STALE);
    if fresh {
        Ok(())
    } else {
        Err(
            "Yggdrasil está bloqueada con contraseña. Pide a la persona que la abra y la \
             desbloquee; mientras tanto no se puede leer ni cambiar nada."
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_password_opens_and_the_mcp_waits() -> io::Result<()> {
        let data = tempfile::tempdir()?;
        assert!(mcp_allowed(data.path()).is_ok());
        assert!(set(data.path(), "ñu", 5).is_err());
        set(data.path(), "contraseña ñu", 5)?;
        let config = load(data.path()).unwrap();
        assert!(config.check("contraseña ñu"));
        assert!(!config.check("contraseña nu"));
        assert!(!serde_json::to_string(&config)?.contains("contraseña"));
        assert_eq!(config.idle, 5);
        assert!(mcp_allowed(data.path()).is_err());
        beat(data.path());
        assert!(mcp_allowed(data.path()).is_ok());
        closed(data.path());
        assert!(mcp_allowed(data.path()).is_err());
        set_idle(data.path(), 0)?;
        assert_eq!(load(data.path()).unwrap().idle, 0);
        clear(data.path())?;
        assert!(load(data.path()).is_none());
        assert!(mcp_allowed(data.path()).is_ok());
        Ok(())
    }
}
