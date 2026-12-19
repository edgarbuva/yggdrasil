//! El proceso de un plugin y la conversación con él. Todo es síncrono: quien lo usa
//! lo hace desde un hilo de fondo, nunca desde el de la interfaz.

use super::{
    manifest::{Manifest, Permission},
    protocol::{self, FromPlugin, Incoming, ToPlugin},
};
use crate::{mcp, workspace::children, workspace::outside};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufRead, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

/// Lo más que se espera una respuesta.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// Una línea más larga se descarta entera.
pub const MAX_LINE: usize = 8 * 1024 * 1024;
/// Caídas en una sesión que desactivan el plugin.
const MAX_CRASHES: u32 = 3;
/// Código de error JSON-RPC para lo que el plugin no puede hacer.
const DENIED: i64 = -32001;
/// Código de error JSON-RPC para lo que falló al hacerlo.
const FAILED: i64 = -32000;
/// Tamaño a partir del cual el registro del plugin empieza de nuevo.
const MAX_LOG: u64 = 1024 * 1024;

/// Por dónde van y vienen las líneas. `recv` da `Ok(None)` si vence el plazo y
/// `Err` si el plugin ya no está.
pub trait Transport: Send {
    fn send(&mut self, line: &str) -> io::Result<()>;
    fn recv(&mut self, timeout: Duration) -> io::Result<Option<String>>;
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum HostError {
    #[error("El plugin no respondió a tiempo.")]
    Timeout,
    #[error("El plugin se cerró.")]
    Crashed,
    #[error("El plugin se cerró demasiadas veces y quedó desactivado.")]
    Disabled,
    #[error("{0}")]
    Plugin(String),
}

type Launch = Box<dyn FnMut() -> io::Result<Box<dyn Transport>> + Send>;

pub struct Host {
    permissions: Vec<Permission>,
    transport: Option<Box<dyn Transport>>,
    /// Vuelve a lanzar el proceso tras una caída; las pruebas no lo tienen.
    launch: Option<Launch>,
    /// El `initialize` que se repite al relanzar.
    hello: Option<ToPlugin>,
    next: u64,
    crashes: u32,
    timeout: Duration,
    /// Avisos para la interfaz (refrescar, abrir vista, notificar) que llegaron por el camino.
    pub notices: Vec<FromPlugin>,
}

impl Host {
    pub fn with_transport(manifest: &Manifest, transport: Box<dyn Transport>) -> Self {
        Self {
            permissions: manifest.permissions.clone(),
            transport: Some(transport),
            launch: None,
            hello: None,
            next: 1,
            crashes: 0,
            timeout: TIMEOUT,
            notices: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    #[cfg(test)]
    pub fn crashes(&self) -> u32 {
        self.crashes
    }

    /// Lanza el programa del plugin desde su carpeta. Su stderr va a
    /// `datos/plugins/<id>/log.txt`.
    pub fn spawn(manifest: &Manifest, dir: &Path) -> io::Result<Self> {
        let Some(run) = manifest.run.current() else {
            return Err(io::Error::other(
                "El plugin no trae un programa para este sistema.",
            ));
        };
        let run = run.to_vec();
        let dir = dir.to_owned();
        let log = crate::storage::data()?
            .join("plugins")
            .join(&manifest.id)
            .join("log.txt");
        let mut launch: Launch =
            Box::new(move || Ok(Box::new(Process::start(&dir, &run, &log)?) as Box<dyn Transport>));
        let transport = launch()?;
        let mut host = Self::with_transport(manifest, transport);
        host.launch = Some(launch);
        Ok(host)
    }

    /// Envía una petición y espera su respuesta, atendiendo por el camino lo que pida el
    /// plugin. `vault` es la raíz de la bóveda abierta.
    pub fn request(&mut self, msg: ToPlugin, vault: &Path) -> Result<Value, HostError> {
        if self.crashes >= MAX_CRASHES {
            return Err(HostError::Disabled);
        }
        if self.transport.is_none() {
            let Some(launch) = self.launch.as_mut() else {
                return Err(HostError::Crashed);
            };
            match launch() {
                Ok(transport) => self.transport = Some(transport),
                Err(_) => return Err(self.crash()),
            }
            if let Some(hello) = self.hello.clone() {
                self.exchange(&hello, vault)?;
            }
        }
        if matches!(msg, ToPlugin::Initialize { .. }) {
            self.hello = Some(msg.clone());
        }
        self.exchange(&msg, vault)
    }

    fn crash(&mut self) -> HostError {
        self.crashes += 1;
        // Sin forma de relanzarlo, el transporte se queda: seguirá fallando igual.
        if self.launch.is_some() {
            self.transport = None;
        }
        HostError::Crashed
    }

    fn exchange(&mut self, msg: &ToPlugin, vault: &Path) -> Result<Value, HostError> {
        let id = self.next;
        self.next += 1;
        let line = protocol::encode_request(id, msg);
        if self.send(&line).is_err() {
            return Err(self.crash());
        }
        let deadline = Instant::now() + self.timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(HostError::Timeout);
            }
            let Some(transport) = self.transport.as_mut() else {
                return Err(HostError::Crashed);
            };
            let line = match transport.recv(left) {
                Ok(Some(line)) => line,
                Ok(None) => return Err(HostError::Timeout),
                Err(_) => return Err(self.crash()),
            };
            if line.len() > MAX_LINE {
                continue;
            }
            match protocol::decode(&line) {
                Some(Incoming::Response { id: got, result }) if got == id => {
                    return result.map_err(HostError::Plugin);
                }
                Some(Incoming::Request { id: asked, msg }) => {
                    let answer = match msg {
                        Ok(msg) => self.serve(msg, vault),
                        Err(method) => Err((-32601, format!("Método desconocido: {method}"))),
                    };
                    if let Some(asked) = asked
                        && self
                            .send(&protocol::encode_response(&asked, answer))
                            .is_err()
                    {
                        return Err(self.crash());
                    }
                }
                // Basura o la respuesta tardía a otra petición: se descarta.
                _ => {}
            }
        }
    }

    fn send(&mut self, line: &str) -> io::Result<()> {
        match self.transport.as_mut() {
            Some(transport) => transport.send(line),
            None => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }

    fn allowed(&self, permission: Permission, what: &str) -> Result<(), (i64, String)> {
        if self.permissions.contains(&permission) {
            Ok(())
        } else {
            Err(denied(what))
        }
    }

    /// Atiende una petición del plugin.
    fn serve(&mut self, msg: FromPlugin, root: &Path) -> Result<Value, (i64, String)> {
        match msg {
            FromPlugin::VaultList { folder } => {
                self.allowed(Permission::VaultRead, "leer la bóveda")?;
                let dir = mcp::directory(root, &parts(&folder)?).map_err(failed)?;
                let rows: Vec<_> = children(&dir)
                    .map_err(failed)?
                    .into_iter()
                    .map(|(path, folder)| {
                        let name = mcp::inside(root, &path);
                        if folder { format!("{name}/") } else { name }
                    })
                    .collect();
                Ok(json!(rows))
            }
            FromPlugin::VaultRead { path } => {
                self.allowed(Permission::VaultRead, "leer la bóveda")?;
                let path = file(root, &path)?;
                mcp::read_note(&path).map(Value::from).map_err(failed)
            }
            FromPlugin::VaultWrite { path, text } => {
                self.allowed(Permission::VaultWrite, "escribir en la bóveda")?;
                let path = file(root, &path)?;
                let saved = if path.exists() {
                    let disk = mcp::read_note(&path).map_err(failed)?;
                    if !cfg!(test)
                        && let Ok(data) = crate::storage::data()
                    {
                        crate::snapshots::keep(&data, &path, &disk);
                    }
                    outside::save(None, &path, &disk, &text)
                } else {
                    outside::restore(root, &path, &text)
                };
                saved.map(|_| Value::Null).map_err(failed)
            }
            notice => {
                self.notices.push(notice);
                Ok(Value::Null)
            }
        }
    }
}

impl Drop for Host {
    /// Avisa al plugin de que se cierra, sin esperar respuesta; luego el proceso se mata.
    fn drop(&mut self) {
        let line = protocol::encode_request(self.next, &ToPlugin::Shutdown);
        let _ = self.send(&line);
    }
}

fn denied(what: &str) -> (i64, String) {
    (DENIED, format!("El plugin no tiene permiso para {what}."))
}

fn failed(e: io::Error) -> (i64, String) {
    (FAILED, e.to_string())
}

/// Las partes de una ruta dentro de la bóveda. Nada de rutas absolutas, ni de subir, ni
/// de carpetas ocultas.
fn parts(path: &str) -> Result<Vec<&str>, (i64, String)> {
    if path.starts_with(['/', '\\']) || path.contains(':') {
        return Err(denied("salir de la bóveda"));
    }
    mcp::split(path).map_err(|_| denied("salir de la bóveda"))
}

/// Un archivo dentro de una carpeta que ya existe en la bóveda.
fn file(root: &Path, path: &str) -> Result<PathBuf, (i64, String)> {
    let mut parts = parts(path)?;
    let Some(name) = parts.pop() else {
        return Err((FAILED, "Falta la ruta.".into()));
    };
    Ok(mcp::directory(root, &parts).map_err(failed)?.join(name))
}

/// El proceso de verdad: líneas por stdin y stdout.
struct Process {
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<String>,
}

impl Process {
    fn start(dir: &Path, run: &[String], log: &Path) -> io::Result<Self> {
        if let Some(parent) = log.parent() {
            fs::create_dir_all(parent)?;
        }
        let long = fs::metadata(log).is_ok_and(|meta| meta.len() > MAX_LOG);
        let stderr = fs::OpenOptions::new()
            .create(true)
            .append(!long)
            .write(true)
            .truncate(long)
            .open(log)?;
        let mut command = Command::new(dir.join(&run[0]));
        command
            .args(&run[1..])
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Sin ventana de consola.
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn()?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            return Err(io::Error::other("No se pudo hablar con el plugin."));
        };
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = io::BufReader::new(stdout);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match (&mut reader)
                    .take(MAX_LINE as u64 + 1)
                    .read_until(b'\n', &mut buf)
                {
                    Ok(0) | Err(_) => break,
                    Ok(_) if buf.len() > MAX_LINE && buf.last() != Some(&b'\n') => {
                        // Una línea gigante se descarta hasta su final.
                        if reader.skip_until(b'\n').is_err() {
                            break;
                        }
                    }
                    Ok(_) => {
                        let text = String::from_utf8_lossy(&buf).trim_end().to_owned();
                        if tx.send(text).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            lines,
        })
    }
}

impl Transport for Process {
    fn send(&mut self, line: &str) -> io::Result<()> {
        self.stdin.write_all(line.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()
    }

    fn recv(&mut self, timeout: Duration) -> io::Result<Option<String>> {
        match self.lines.recv_timeout(timeout) {
            Ok(line) => Ok(Some(line)),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::VecDeque,
        fs,
        sync::{Arc, Mutex},
    };

    type Responder = Box<dyn FnMut(&Value) -> Vec<String> + Send>;

    /// Un plugin de mentira: a cada línea que recibe contesta lo que diga `respond`.
    struct Fake {
        sent: Arc<Mutex<Vec<Value>>>,
        queue: VecDeque<String>,
        respond: Responder,
        dead: bool,
    }

    impl Transport for Fake {
        fn send(&mut self, line: &str) -> io::Result<()> {
            let value: Value = serde_json::from_str(line).unwrap();
            self.sent.lock().unwrap().push(value.clone());
            self.queue.extend((self.respond)(&value));
            Ok(())
        }

        fn recv(&mut self, timeout: Duration) -> io::Result<Option<String>> {
            if self.dead {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            match self.queue.pop_front() {
                Some(line) => Ok(Some(line)),
                None => {
                    std::thread::sleep(timeout);
                    Ok(None)
                }
            }
        }
    }

    fn manifest(permissions: &[&str]) -> Manifest {
        serde_json::from_value(json!({
            "id": "prueba", "name": "Prueba", "version": "1.0.0",
            "yggdrasil": ">=1.4.0", "api": "^1", "run": { "macos": ["p"] },
            "permissions": permissions,
        }))
        .unwrap()
    }

    fn bench(permissions: &[&str], respond: Responder) -> (Host, Arc<Mutex<Vec<Value>>>) {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let fake = Fake {
            sent: sent.clone(),
            queue: VecDeque::new(),
            respond,
            dead: false,
        };
        (
            Host::with_transport(&manifest(permissions), Box::new(fake)),
            sent,
        )
    }

    fn reply(to: &Value, result: Value) -> String {
        json!({ "jsonrpc": "2.0", "id": to["id"], "result": result }).to_string()
    }

    /// Ante cualquier petición de la app, el plugin pide `ask`; la respuesta de la app a
    /// esa petición vuelve como resultado.
    fn asks(ask: Value) -> Responder {
        let mut first = None;
        Box::new(move |line: &Value| {
            if line.get("method").is_some() {
                first = Some(line["id"].clone());
                let mut ask = ask.clone();
                ask["jsonrpc"] = "2.0".into();
                ask["id"] = "p1".into();
                vec![ask.to_string()]
            } else {
                let id = first.clone().unwrap();
                vec![json!({ "jsonrpc": "2.0", "id": id, "result": line }).to_string()]
            }
        })
    }

    fn event() -> ToPlugin {
        ToPlugin::Event {
            target: "s".into(),
            id: "b".into(),
            value: Value::Null,
        }
    }

    #[test]
    fn initialize_sends_the_api_and_permissions() {
        let (mut host, sent) = bench(
            &["vault:read"],
            Box::new(|line| vec![reply(line, json!({ "ok": true }))]),
        );
        let hello = ToPlugin::Initialize {
            api: super::super::API_VERSION,
            app: "1.4.0".into(),
            vault: "Notas".into(),
            permissions: vec![Permission::VaultRead],
            settings: json!({}),
        };
        let answer = host.request(hello, Path::new("/nada")).unwrap();
        assert_eq!(answer, json!({ "ok": true }));
        let sent = sent.lock().unwrap();
        assert_eq!(sent[0]["method"], "initialize");
        assert_eq!(sent[0]["params"]["api"], 1);
        assert_eq!(sent[0]["params"]["permissions"], json!(["vault:read"]));
    }

    #[test]
    fn a_silent_plugin_times_out() {
        let (mut host, _) = bench(&[], Box::new(|_| Vec::new()));
        host.set_timeout(Duration::from_millis(50));
        let start = Instant::now();
        assert_eq!(
            host.request(event(), Path::new("/nada")),
            Err(HostError::Timeout)
        );
        assert!(start.elapsed() >= Duration::from_millis(50));
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn garbage_lines_are_ignored() {
        let (mut host, _) = bench(
            &[],
            Box::new(|line| {
                vec![
                    "esto no es json".into(),
                    r#"{"jsonrpc":"2.0"}"#.into(),
                    r#"{"jsonrpc":"2.0","id":999,"result":1}"#.into(),
                    r#"{"jsonrpc":"2.0","method":"ui/refresh","params":{"target":"tablas"}}"#
                        .into(),
                    reply(line, json!("bien")),
                ]
            }),
        );
        assert_eq!(host.request(event(), Path::new("/nada")), Ok(json!("bien")));
        assert_eq!(
            host.notices,
            vec![FromPlugin::Refresh {
                target: "tablas".into()
            }]
        );
    }

    #[test]
    fn vault_write_needs_its_permission() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let write = json!({ "method": "vault/write",
            "params": { "path": "nueva.md", "text": "hola" } });
        let (mut host, _) = bench(&["vault:read"], asks(write.clone()));
        let answer = host.request(event(), &root).unwrap();
        assert_eq!(answer["error"]["code"], -32001);
        let message = answer["error"]["message"].as_str().unwrap();
        assert!(message.starts_with("El plugin no tiene permiso para"));
        assert!(!root.join("nueva.md").exists());

        let (mut host, _) = bench(&["vault:write"], asks(write));
        let answer = host.request(event(), &root).unwrap();
        assert!(answer.get("error").is_none(), "{answer}");
        assert_eq!(fs::read_to_string(root.join("nueva.md")).unwrap(), "hola");

        let read = json!({ "method": "vault/read", "params": { "path": "nueva.md" } });
        let (mut host, _) = bench(&["vault:read"], asks(read));
        let answer = host.request(event(), &root).unwrap();
        assert_eq!(answer["result"], "hola");
    }

    #[test]
    fn vault_paths_cannot_leave_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let root = base.join("Notas");
        fs::create_dir(&root).unwrap();
        fs::write(base.join("fuera.md"), "secreto").unwrap();
        for path in ["../fuera.md", "/etc/hosts", ".oculta/x.md"] {
            let read = json!({ "method": "vault/read", "params": { "path": path } });
            let (mut host, _) = bench(&["vault:read", "vault:write"], asks(read));
            let answer = host.request(event(), &root).unwrap();
            assert_eq!(answer["error"]["code"], -32001, "{path}");
        }
    }

    #[test]
    fn three_crashes_disable_the_plugin() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let fake = Fake {
            sent: sent.clone(),
            queue: VecDeque::new(),
            respond: Box::new(|_| Vec::new()),
            dead: true,
        };
        let mut host = Host::with_transport(&manifest(&[]), Box::new(fake));
        for _ in 0..3 {
            assert_eq!(
                host.request(event(), Path::new("/nada")),
                Err(HostError::Crashed)
            );
        }
        assert_eq!(host.crashes(), 3);
        let before = sent.lock().unwrap().len();
        assert_eq!(
            host.request(event(), Path::new("/nada")),
            Err(HostError::Disabled)
        );
        assert_eq!(sent.lock().unwrap().len(), before);
    }

    /// Lanza el plugin de ejemplo de verdad. Necesita `python3` (o `python` en Windows).
    /// `cargo test --locked -- --ignored example_plugin_lists_tables`
    #[test]
    #[ignore]
    fn example_plugin_lists_tables() {
        let data = tempfile::tempdir().unwrap();
        // Solo corre a mano y sola: nadie más lee el entorno a la vez.
        unsafe { std::env::set_var("YGGDRASIL_DATA", data.path()) };
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/plugin-tablas");
        let manifest = crate::plugins::manifest::load(&dir).unwrap();
        let vault = tempfile::tempdir().unwrap();
        let root = vault.path().canonicalize().unwrap();
        fs::create_dir(root.join("bd")).unwrap();
        fs::write(
            root.join("bd/tienda.sql"),
            "CREATE TABLE clientes (\n  id int PRIMARY KEY,\n  nombre text\n);\n\
             CREATE TABLE IF NOT EXISTS pedidos (id int, cliente_id int REFERENCES clientes(id));\n",
        )
        .unwrap();
        let mut host = Host::spawn(&manifest, &dir).unwrap();
        host.request(
            ToPlugin::Initialize {
                api: super::super::API_VERSION,
                app: env!("CARGO_PKG_VERSION").into(),
                vault: "Prueba".into(),
                permissions: manifest.permissions.clone(),
                settings: json!({}),
            },
            &root,
        )
        .unwrap();
        let tree = host
            .request(
                ToPlugin::SidebarChildren {
                    section: "tablas".into(),
                    node: None,
                },
                &root,
            )
            .unwrap();
        let text = tree.to_string();
        assert!(
            text.contains("clientes") && text.contains("pedidos"),
            "{text}"
        );
        let view = host
            .request(
                ToPlugin::ViewRender {
                    view: "columnas".into(),
                    args: json!({ "table": "clientes" }),
                },
                &root,
            )
            .unwrap();
        let text = view.to_string();
        assert!(text.contains("nombre") && text.contains("text"), "{text}");
    }
}
