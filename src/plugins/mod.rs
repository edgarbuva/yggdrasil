//! Plugins de la comunidad: procesos aparte que hablan JSON-RPC por stdio y describen
//! su interfaz con un árbol de componentes. Nada de esto se lanza si no hay plugins activos.
// Las piezas llegan antes que los huecos de la app que las usan (tarea 12).
#![allow(dead_code)]

pub mod host;
pub mod manifest;
pub mod protocol;
pub mod ui;
pub mod version;
pub mod view;

/// Versión de la API de plugins que habla esta Yggdrasil.
pub const API_VERSION: u32 = 1;
