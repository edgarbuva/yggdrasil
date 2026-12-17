//! Plugins de la comunidad: procesos aparte que hablan JSON-RPC por stdio y describen
//! su interfaz con un árbol de componentes. Nada de esto se lanza si no hay plugins activos.

pub mod host;
pub mod install;
pub mod manifest;
pub mod protocol;
pub mod registry;
pub mod ui;
pub mod version;
pub mod view;

/// Versión de la API de plugins que habla esta Yggdrasil.
pub const API_VERSION: u32 = 1;
