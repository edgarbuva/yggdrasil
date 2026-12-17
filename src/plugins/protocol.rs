//! Mensajes entre Yggdrasil y un plugin: JSON-RPC 2.0, un mensaje por línea, en UTF-8.

use super::manifest::Permission;
use serde_json::{Value, json};

/// Lo que la app pide al plugin.
#[derive(Clone, Debug, PartialEq)]
pub enum ToPlugin {
    Initialize {
        api: u32,
        app: String,
        vault: String,
        permissions: Vec<Permission>,
        settings: Value,
    },
    SidebarChildren {
        section: String,
        node: Option<String>,
    },
    ViewRender {
        view: String,
        args: Value,
    },
    Event {
        target: String,
        id: String,
        value: Value,
    },
    CommandRun {
        id: String,
        context: Value,
    },
    /// Tablas y relaciones de estos archivos, con el formato de `read_schema` del MCP.
    SchemaRead {
        files: Vec<String>,
    },
    Shutdown,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotifyKind {
    Info,
    Error,
}

/// Lo que el plugin pide a la app.
#[derive(Clone, Debug, PartialEq)]
pub enum FromPlugin {
    Refresh { target: String },
    OpenView { view: String, args: Value },
    Notify { text: String, kind: NotifyKind },
    VaultList { folder: String },
    VaultRead { path: String },
    VaultWrite { path: String, text: String },
}

/// Una línea del plugin ya entendida.
#[derive(Debug, PartialEq)]
pub enum Incoming {
    /// Respuesta a una petición de la app: el resultado o el mensaje de error.
    Response {
        id: u64,
        result: Result<Value, String>,
    },
    /// Petición o aviso del plugin. `msg` es `Err(método)` si no se conoce.
    Request {
        id: Option<Value>,
        msg: Result<FromPlugin, String>,
    },
}

impl ToPlugin {
    pub fn method(&self) -> &'static str {
        match self {
            ToPlugin::Initialize { .. } => "initialize",
            ToPlugin::SidebarChildren { .. } => "sidebar/children",
            ToPlugin::ViewRender { .. } => "view/render",
            ToPlugin::Event { .. } => "event",
            ToPlugin::CommandRun { .. } => "command/run",
            ToPlugin::SchemaRead { .. } => "schema/read",
            ToPlugin::Shutdown => "shutdown",
        }
    }

    fn params(&self) -> Value {
        match self {
            ToPlugin::Initialize {
                api,
                app,
                vault,
                permissions,
                settings,
            } => json!({ "api": api, "app": app, "vault": vault,
                "permissions": permissions, "settings": settings }),
            ToPlugin::SidebarChildren { section, node } => {
                json!({ "section": section, "node": node })
            }
            ToPlugin::ViewRender { view, args } => json!({ "view": view, "args": args }),
            ToPlugin::Event { target, id, value } => {
                json!({ "target": target, "id": id, "value": value })
            }
            ToPlugin::CommandRun { id, context } => json!({ "id": id, "context": context }),
            ToPlugin::SchemaRead { files } => json!({ "files": files }),
            ToPlugin::Shutdown => json!({}),
        }
    }
}

pub fn encode_request(id: u64, msg: &ToPlugin) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": msg.method(), "params": msg.params() })
        .to_string()
}

/// Respuesta de la app a una petición del plugin. El error lleva su código.
pub fn encode_response(id: &Value, result: Result<Value, (i64, String)>) -> String {
    match result {
        Ok(value) => json!({ "jsonrpc": "2.0", "id": id, "result": value }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    }
    .to_string()
}

fn text(params: &Value, key: &str) -> Option<String> {
    params[key].as_str().map(str::to_owned)
}

fn from_plugin(method: &str, p: &Value) -> Option<FromPlugin> {
    Some(match method {
        "ui/refresh" => FromPlugin::Refresh {
            target: text(p, "target")?,
        },
        "app/openView" => FromPlugin::OpenView {
            view: text(p, "view")?,
            args: p["args"].clone(),
        },
        "app/notify" => FromPlugin::Notify {
            text: text(p, "text")?,
            kind: serde_json::from_value(p["kind"].clone()).unwrap_or(NotifyKind::Info),
        },
        "vault/list" => FromPlugin::VaultList {
            folder: text(p, "folder").unwrap_or_default(),
        },
        "vault/read" => FromPlugin::VaultRead {
            path: text(p, "path")?,
        },
        "vault/write" => FromPlugin::VaultWrite {
            path: text(p, "path")?,
            text: text(p, "text")?,
        },
        _ => return None,
    })
}

/// `None` si la línea no es JSON-RPC 2.0 válido.
pub fn decode(line: &str) -> Option<Incoming> {
    let message: Value = serde_json::from_str(line).ok()?;
    if message["jsonrpc"] != "2.0" {
        return None;
    }
    if let Some(method) = message["method"].as_str() {
        let id = message.get("id").cloned();
        let msg = from_plugin(method, &message["params"]).ok_or_else(|| method.to_owned());
        return Some(Incoming::Request { id, msg });
    }
    let id = message["id"].as_u64()?;
    if let Some(error) = message.get("error") {
        let text = error["message"].as_str().unwrap_or("Error del plugin");
        return Some(Incoming::Response {
            id,
            result: Err(text.to_owned()),
        });
    }
    let result = message.get("result")?.clone();
    Some(Incoming::Response {
        id,
        result: Ok(result),
    })
}
