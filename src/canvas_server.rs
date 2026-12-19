//! A listener belongs to exactly one open document. The local editor and
//! invited browsers use distinct capabilities, ports and lifetimes.
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode as Status, header},
    response::IntoResponse,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;
use uuid::Uuid;

const LIMIT: usize = 32 * 1024 * 1024;
const EMPTY: &[u8] = br#"{"version":1,"objects":{}}"#;
type Objects = Map<String, Value>;

fn check_path(path: &Path) -> Result<(), String> {
    if path.extension().and_then(|s| s.to_str()) != Some("ycanvas") {
        return Err("Se requiere un archivo .ycanvas".into());
    }
    Ok(())
}

pub fn create(path: &Path) -> Result<(), String> {
    check_path(path)?;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))
        .map_err(|e| e.to_string())?;
    file.write_all(EMPTY)
        .and_then(|_| file.as_file().sync_all())
        .and_then(|_| {
            file.persist_noclobber(path)
                .map(|_| ())
                .map_err(|e| e.error)
        })
        .map_err(|e| e.to_string())
}

pub fn qr(url: &str) -> Vec<Vec<bool>> {
    let Ok(code) = qrcode::QrCode::new(url) else {
        return vec![];
    };
    let n = code.width();
    let mut grid = vec![vec![false; n + 8]; n + 8];
    for y in 0..n {
        for x in 0..n {
            grid[y + 4][x + 4] = code[(x, y)] == qrcode::Color::Dark;
        }
    }
    grid
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    objects: Objects,
}

#[derive(Deserialize)]
struct Operation {
    id: String,
    key: String,
    value: Value,
    #[serde(default)]
    create: bool,
    base_text: Option<String>,
}
#[derive(Deserialize)]
struct Request {
    token: String,
    client: String,
    rev: i64,
    #[serde(default)]
    delta: bool,
    ops: Vec<Operation>,
    presence: Objects,
}

struct Peer {
    base_name: String,
    last: Instant,
    host: bool,
    presence: Objects,
}
#[cfg(not(windows))]
type FileIdentity = same_file::Handle;
#[cfg(not(windows))]
fn file_identity(path: &Path) -> std::io::Result<FileIdentity> {
    same_file::Handle::from_path(path)
}

// Keeping a handle to the destination open can prevent MoveFileExW from
// replacing it. Retain the volume, file index and creation time instead.
#[cfg(windows)]
type FileIdentity = (u32, u32, u32, u32, u32);
#[cfg(windows)]
fn file_identity(path: &Path) -> std::io::Result<FileIdentity> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let file = fs::File::open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file stays open for the call and info is a writable output buffer.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
        info.ftCreationTime.dwHighDateTime,
        info.ftCreationTime.dwLowDateTime,
    ))
}

struct Board {
    path: PathBuf,
    identity: FileIdentity,
    stamp: (u64, Option<std::time::SystemTime>),
    pending: HashSet<String>,
    hash: [u8; 32],
    // Last change per key, including tombstones. Clients need only the keys
    // touched since their acknowledged revision, never an unbounded event log.
    revisions: HashMap<String, i64>,
    doc: Document,
    rev: i64,
    peers: HashMap<String, Peer>,
    seen: HashSet<(String, String)>,
}

fn stamp(metadata: &fs::Metadata) -> (u64, Option<std::time::SystemTime>) {
    (metadata.len(), metadata.modified().ok())
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("El canvas debe ser un archivo regular".into());
    }
    let mut bytes = vec![];
    fs::File::open(path)
        .and_then(|file| file.take(LIMIT as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > LIMIT {
        return Err("El canvas excede 32 MiB".into());
    }
    Ok(bytes)
}
fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 128 && !matches!(key, "__proto__" | "constructor" | "prototype")
}
// Text dialogs edit a snapshot. Preserve disjoint spans (including undo)
// and retain both texts on ambiguous overlap instead of losing either edit.
fn merge_text(base: &str, current: &str, incoming: &str) -> String {
    if current == incoming || incoming == base {
        return current.into();
    }
    if current == base {
        return incoming.into();
    }
    fn span<'a>(base: &str, edited: &'a str) -> (usize, usize, &'a str) {
        let prefix: usize = base
            .chars()
            .zip(edited.chars())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum();
        let suffix: usize = base[prefix..]
            .chars()
            .rev()
            .zip(edited[prefix..].chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum();
        (
            prefix,
            base.len() - suffix,
            &edited[prefix..edited.len() - suffix],
        )
    }
    let mut a = span(base, current);
    let mut b = span(base, incoming);
    if (a.0, a.1) > (b.0, b.1) {
        std::mem::swap(&mut a, &mut b);
    }
    if a.1 <= b.0 {
        [&base[..a.0], a.2, &base[a.1..b.0], b.2, &base[b.1..]].concat()
    } else {
        format!("{current}\n{incoming}")
    }
}

impl Board {
    fn open(path: &Path) -> Result<Self, String> {
        check_path(path)?;
        let identity = file_identity(path).map_err(|e| e.to_string())?;
        let stamp = stamp(&path.symlink_metadata().map_err(|e| e.to_string())?);
        let bytes = read_file(path)?;
        let doc: Document =
            serde_json::from_slice(&bytes).map_err(|e| format!("Canvas inválido: {e}"))?;
        if doc.version != 1
            || doc
                .objects
                .iter()
                .any(|(k, v)| !valid_key(k) || !v.is_object())
        {
            return Err("Formato de canvas incompatible".into());
        }
        Ok(Self {
            path: path.to_owned(),
            identity,
            stamp,
            pending: HashSet::new(),
            revisions: HashMap::new(),
            doc,
            hash: Sha256::digest(bytes).into(),
            rev: 0,
            peers: HashMap::new(),
            seen: HashSet::new(),
        })
    }

    // A whole batch is committed before acknowledging it. Failed writes leave
    // the revision, object graph and deduplication state untouched.
    fn apply(&mut self, client: &str, ops: Vec<Operation>) -> Result<(), Status> {
        if ops.is_empty() {
            return Ok(());
        }
        let mut next = self.doc.clone();
        let mut touched = HashSet::new();
        let mut accepted = HashSet::new();
        for op in ops {
            if !valid_key(&op.key) || !valid_key(&op.id) {
                return Err(Status::BAD_REQUEST);
            }
            let stamp = (client.to_owned(), op.id);
            if self.seen.contains(&stamp) || !accepted.insert(stamp) {
                continue;
            }
            touched.insert(op.key.clone());
            match op.value {
                Value::Null => {
                    next.objects.remove(&op.key);
                }
                Value::Object(mut fields) => {
                    // An edit from a disconnected replica cannot resurrect
                    // a deleted object. Undo of deletion is an explicit create.
                    if !op.create && !next.objects.contains_key(&op.key) {
                        continue;
                    }
                    let target = next.objects.entry(op.key).or_insert_with(|| json!({}));
                    if let (Some(base), Some(new), Some(current)) = (
                        op.base_text.as_deref(),
                        fields.get("text").and_then(Value::as_str),
                        target.get("text").and_then(Value::as_str),
                    ) {
                        let merged = merge_text(base, current, new);
                        fields.insert("text".into(), merged.into());
                    }
                    target
                        .as_object_mut()
                        .ok_or(Status::BAD_REQUEST)?
                        .extend(fields);
                }
                _ => return Err(Status::BAD_REQUEST),
            }
        }
        if accepted.is_empty() {
            return Ok(());
        }
        if self.seen.len() + accepted.len() > 250_000 {
            return Err(Status::INSUFFICIENT_STORAGE);
        }
        let bytes = serde_json::to_vec(&next).map_err(|_| Status::BAD_REQUEST)?;
        if bytes.len() > LIMIT {
            return Err(Status::PAYLOAD_TOO_LARGE);
        }
        let path = &self.path;
        let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or(Status::CONFLICT)?)
            .map_err(|_| Status::INSUFFICIENT_STORAGE)?;
        file.write_all(&bytes)
            .and_then(|_| file.as_file().sync_all())
            .map_err(|_| Status::INSUFFICIENT_STORAGE)?;
        let disk = read_file(path).map_err(|_| Status::CONFLICT)?;
        if self.hash != <[u8; 32]>::from(Sha256::digest(disk)) {
            return Err(Status::CONFLICT);
        }
        let identity = file_identity(file.path()).map_err(|_| Status::INSUFFICIENT_STORAGE)?;
        let saved = stamp(
            &file
                .as_file()
                .metadata()
                .map_err(|_| Status::INSUFFICIENT_STORAGE)?,
        );
        file.persist(path).map_err(|err| {
            eprintln!("No se pudo guardar el canvas: {}", err.error);
            Status::INSUFFICIENT_STORAGE
        })?;
        self.hash = Sha256::digest(bytes).into();
        self.doc = next;
        self.identity = identity;
        self.stamp = saved;
        for key in touched {
            self.revisions.insert(key, self.rev + 1);
        }
        self.seen.extend(accepted);
        self.rev += 1;
        Ok(())
    }

    fn sync(&mut self, req: Request, host: bool) -> Result<Json<Value>, Status> {
        let client = format!("{}-{}", if host { "local" } else { "guest" }, req.client);
        let editing = !req.ops.is_empty();
        let result = self.exchange(req, host, &client);
        match &result {
            Ok(_) => {
                self.pending.remove(&client);
            }
            Err(Status::CONFLICT | Status::INSUFFICIENT_STORAGE | Status::PAYLOAD_TOO_LARGE)
                if editing && self.pending.len() < 64 =>
            {
                self.pending.insert(client);
            }
            _ => {}
        }
        result
    }

    fn exchange(
        &mut self,
        mut req: Request,
        host: bool,
        client: &str,
    ) -> Result<Json<Value>, Status> {
        if !valid_key(&req.client) || req.ops.len() > 10000 {
            return Err(Status::BAD_REQUEST);
        }
        if serde_json::to_vec(&req.presence)
            .map_err(|_| Status::BAD_REQUEST)?
            .len()
            > 512 * 1024
        {
            return Err(Status::PAYLOAD_TOO_LARGE);
        }
        let meta = self.path.symlink_metadata().map_err(|_| Status::CONFLICT)?;
        if !meta.is_file()
            || !file_identity(&self.path).is_ok_and(|current| current == self.identity)
        {
            return Err(Status::CONFLICT);
        }
        let actual = stamp(&meta);
        if actual != self.stamp || req.rev < 0 {
            let disk = read_file(&self.path).map_err(|_| Status::CONFLICT)?;
            if self.hash != <[u8; 32]>::from(Sha256::digest(disk)) {
                return Err(Status::CONFLICT);
            }
            self.stamp = actual;
        }
        let changed = !req.ops.is_empty();

        let mut peers = Objects::new();
        self.peers
            .retain(|_, p| p.last.elapsed() < Duration::from_secs(5));
        if self.peers.len() >= (if host { 34 } else { 32 }) && !self.peers.contains_key(client) {
            return Err(Status::TOO_MANY_REQUESTS);
        }
        self.apply(client, req.ops)?;
        for (id, peer) in &self.peers {
            if id != client {
                peers.insert(id.clone(), Value::Object(peer.presence.clone()));
            }
        }
        let mut out = json!({"rev":self.rev,"host":host,"peers":peers});
        let device = if host && req.rev < 0 {
            let hostname = gethostname::gethostname();
            let label = hostname.to_string_lossy();
            let label = label.trim().trim_end_matches(".local");
            (!label.is_empty()).then(|| label.chars().take(36).collect::<String>())
        } else {
            None
        };
        if let Some(label) = device {
            out["deviceName"] = json!(label);
            req.presence.insert("name".into(), label.into());
        }
        let base_name: String = req
            .presence
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Dispositivo")
            .chars()
            .take(36)
            .collect();
        // Keep suffixes stable when another device leaves or changes its name.
        let label =
            if let Some(previous) = self.peers.get(client).filter(|p| p.base_name == base_name) {
                previous.presence["name"].clone()
            } else {
                let mut label = base_name.clone();
                let mut suffix = 2;
                while self
                    .peers
                    .iter()
                    .any(|(id, p)| id != client && p.presence["name"] == label)
                {
                    label = format!("{base_name} {suffix}");
                    suffix += 1;
                }
                label.into()
            };
        req.presence.insert("name".into(), label);
        req.presence.insert("host".into(), host.into());
        self.peers.insert(
            client.to_owned(),
            Peer {
                base_name,
                last: Instant::now(),
                host,
                presence: req.presence,
            },
        );
        if req.rev < 0 {
            out["title"] = self
                .path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("Canvas")
                .into();
        }
        if changed || req.rev != self.rev {
            if req.delta && (0..=self.rev).contains(&req.rev) {
                let delta = self
                    .revisions
                    .iter()
                    .filter(|(_, v)| **v > req.rev)
                    .map(|(k, _)| {
                        (
                            k.clone(),
                            self.doc.objects.get(k).cloned().unwrap_or(Value::Null),
                        )
                    })
                    .collect();
                out["delta"] = Value::Object(delta);
            } else {
                out["objects"] = Value::Object(self.doc.objects.clone());
            }
        }
        Ok(Json(out))
    }
}

#[derive(Clone)]
struct Session {
    board: Arc<Mutex<Board>>,
    host: bool,
    token: String,
    origin: String,
}

async fn sync(
    State(session): State<Session>,
    headers: HeaderMap,
    Json(req): Json<Request>,
) -> Result<Json<Value>, Status> {
    if req.token != session.token
        || headers.get(header::ORIGIN).and_then(|v| v.to_str().ok())
            != Some(session.origin.as_str())
        || headers.get(header::HOST).and_then(|v| v.to_str().ok())
            != session.origin.strip_prefix("http://")
    {
        return Err(Status::FORBIDDEN);
    }
    session
        .board
        .lock()
        .map_err(|_| Status::INTERNAL_SERVER_ERROR)?
        .sync(req, session.host)
}

fn asset(content: &'static str, mime: &'static str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; script-src 'self'; connect-src 'self'; style-src 'self' 'unsafe-inline'; img-src data: blob:; media-src data: blob:; frame-src blob:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
            ),
        ],
        content,
    )
}
fn routes(session: Session) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async {
                asset(
                    include_str!("../canvas-web/index.html"),
                    "text/html; charset=utf-8",
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                asset(
                    include_str!("../canvas-web/app.js"),
                    "text/javascript; charset=utf-8",
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async {
                asset(
                    include_str!("../canvas-web/style.css"),
                    "text/css; charset=utf-8",
                )
            }),
        )
        .route(
            "/svg.js",
            get(|| async {
                asset(
                    include_str!("../canvas-web/svg.js"),
                    "text/javascript; charset=utf-8",
                )
            }),
        )
        .route("/sync", post(sync))
        .layer(DefaultBodyLimit::max(LIMIT + 1024 * 1024))
        .with_state(session)
}

struct Listener {
    url: String,
    stop: Option<oneshot::Sender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Listener {
    fn start(board: Arc<Mutex<Board>>, ip: Ipv4Addr) -> Result<Self, String> {
        let listener = TcpListener::bind((ip, 0)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let origin = format!(
            "http://{}",
            listener.local_addr().map_err(|e| e.to_string())?
        );
        let token = Uuid::new_v4().simple().to_string();
        let url = format!("{origin}/#{token}");
        let app = routes(Session {
            board,
            host: ip.is_loopback(),
            token,
            origin,
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let socket = {
            let _enter = runtime.enter();
            tokio::net::TcpListener::from_std(listener).map_err(|e| e.to_string())?
        };
        let (stop, rx) = oneshot::channel();
        let worker = thread::Builder::new()
            .name("canvas".into())
            .spawn(move || {
                runtime.block_on(async move {
                    tokio::select! {
                        _ = rx => {},
                        _ = async { axum::serve(socket, app).await } => {},
                    }
                });
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            url,
            stop: Some(stop),
            worker: Some(worker),
        })
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub struct CanvasServer {
    board: Arc<Mutex<Board>>,
    local: Listener,
    shared: Mutex<Option<Listener>>,
}
impl CanvasServer {
    pub fn open(path: &Path) -> Result<Self, String> {
        let board = Arc::new(Mutex::new(Board::open(path)?));
        let local = Listener::start(board.clone(), Ipv4Addr::LOCALHOST)?;
        Ok(Self {
            board,
            local,
            shared: Mutex::new(None),
        })
    }
    /// Failed writes remain in the originating browser until acknowledged.
    pub fn has_pending(&self) -> bool {
        self.board
            .lock()
            .map_or(true, |board| !board.pending.is_empty())
    }

    /// Adds an object from the app itself (a note, file or web card). Without x and y it
    /// goes to the right of what is already there, on top. Browsers receive it on their
    /// next sync, like any other edit.
    pub fn add(&self, mut object: Value) -> Result<String, String> {
        let mut board = self.board.lock().map_err(|_| "Sesión no disponible")?;
        let (mut right, mut top, mut z) = (None::<f64>, None::<f64>, 0f64);
        for o in board.doc.objects.values() {
            z = z.max(o["z"].as_f64().unwrap_or(0.));
            if o["start"].is_string() || o["end"].is_string() || o["type"] == "Escena" {
                continue;
            }
            if let (Some(x), Some(y)) = (o["x"].as_f64(), o["y"].as_f64()) {
                let edge = x.max(x + o["w"].as_f64().unwrap_or(0.));
                right = Some(right.map_or(edge, |r| r.max(edge)));
                top = Some(top.map_or(y, |t| t.min(y)));
            }
        }
        let fields = object.as_object_mut().ok_or("Objeto no válido")?;
        fields
            .entry("x")
            .or_insert(json!(right.map_or(0., |r| r + 60.)));
        fields.entry("y").or_insert(json!(top.unwrap_or(0.)));
        fields.insert("z".into(), json!(z + 1.));
        let key = Uuid::new_v4().to_string();
        let op = Operation {
            id: Uuid::new_v4().to_string(),
            key: key.clone(),
            value: object,
            create: true,
            base_text: None,
        };
        board
            .apply("app", vec![op])
            .map_err(|status| format!("No se pudo guardar el tablero ({status})."))?;
        Ok(key)
    }

    pub fn local_url(&self) -> String {
        self.local.url.clone()
    }
    pub fn shared_url(&self) -> Option<String> {
        self.shared.lock().ok()?.as_ref().map(|l| l.url.clone())
    }
    pub fn share(&self) -> Result<String, String> {
        let mut shared = self.shared.lock().map_err(|_| "Sesión no disponible")?;
        if let Some(listener) = shared.as_ref() {
            return Ok(listener.url.clone());
        }
        let ip = if_addrs::get_if_addrs()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|interface| {
                let IpAddr::V4(ip) = interface.ip() else {
                    return None;
                };
                if !ip.is_private() && !ip.is_link_local() {
                    return None;
                }
                let virtual_net = ["docker", "veth", "br-", "virbr", "tun", "wg", "utun"]
                    .iter()
                    .any(|prefix| interface.name.starts_with(prefix));
                Some(((virtual_net, ip.is_link_local()), ip))
            })
            .min_by_key(|x| x.0)
            .ok_or("No hay una dirección IPv4 de red local disponible")?
            .1;
        let listener = Listener::start(self.board.clone(), ip)?;
        let url = listener.url.clone();
        *shared = Some(listener);
        Ok(url)
    }
    pub fn revoke(&self) {
        if let Ok(mut shared) = self.shared.lock() {
            drop(shared.take());
            if let Ok(mut board) = self.board.lock() {
                board.peers.retain(|_, peer| peer.host);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Board) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mapa.ycanvas");
        create(&path).unwrap();
        (dir, Board::open(&path).unwrap())
    }
    fn op(id: &str, value: Value, create: bool) -> Operation {
        Operation {
            id: id.into(),
            key: "obj".into(),
            value,
            create,
            base_text: None,
        }
    }
    fn request(rev: i64, ops: Vec<Operation>) -> Request {
        Request {
            rev,
            ops,
            client: "a".into(),
            presence: Map::new(),
            delta: true,
            token: String::new(),
        }
    }

    #[test]
    fn the_app_adds_objects_beside_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Tablero.ycanvas");
        fs::write(
            &path,
            r#"{"version":1,"objects":{"a":{"type":"Nota","x":10,"y":-20,"w":100,"h":50,"z":7}}}"#,
        )
        .unwrap();
        let server = CanvasServer::open(&path).unwrap();
        let key = server
            .add(json!({ "type": "Rectángulo", "file": "Ñu/Nota.md", "w": 200, "h": 60 }))
            .unwrap();
        let doc: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let added = &doc["objects"][&key];
        assert_eq!(added["file"], "Ñu/Nota.md");
        assert_eq!(
            (added["x"].as_f64(), added["y"].as_f64()),
            (Some(170.), Some(-20.))
        );
        assert_eq!(added["z"].as_f64(), Some(8.));
        // Con sitio dado, se respeta; en un tablero vacío empieza en el origen.
        assert!(server.add(json!("texto")).is_err());
        let empty = dir.path().join("Vacío.ycanvas");
        create(&empty).unwrap();
        let other = CanvasServer::open(&empty).unwrap();
        let key = other.add(json!({ "type": "Rectángulo", "x": 5 })).unwrap();
        let doc: Value = serde_json::from_slice(&fs::read(&empty).unwrap()).unwrap();
        assert_eq!(
            (
                doc["objects"][&key]["x"].as_f64(),
                doc["objects"][&key]["y"].as_f64()
            ),
            (Some(5.), Some(0.))
        );
    }

    #[test]
    fn device_names_are_unique_stable_and_scoped_to_presence() {
        let (_dir, mut board) = fixture();
        let local = board.sync(request(-1, vec![]), true).unwrap();
        assert_eq!(
            local.0["deviceName"],
            board.peers["local-a"].presence["name"]
        );
        let join = |id: &str, name: &str| {
            let mut req = request(-1, vec![]);
            req.client = id.into();
            req.presence.insert("name".into(), name.into());
            req
        };
        let guest = board.sync(join("a", "iPad"), false).unwrap();
        assert!(guest.0.get("deviceName").is_none());
        let _ = board.sync(join("b", "iPad"), false).unwrap();
        assert_eq!(board.peers["guest-b"].presence["name"], "iPad 2");
        let _ = board.sync(join("a", "Mesa"), false).unwrap();
        let _ = board.sync(join("b", "iPad"), false).unwrap();
        assert_eq!(board.peers["guest-b"].presence["name"], "iPad 2");
        assert_eq!(board.peers["guest-a"].presence["name"], "Mesa");
        assert_eq!(board.rev, 0);
    }

    #[test]
    fn concurrent_text_respects_unicode_and_undo() {
        assert_eq!(
            merge_text("árbol", "🌳 árbol", "árbol alto"),
            "🌳 árbol alto"
        );
        assert_eq!(
            merge_text("árbol alto", "🌳 árbol alto", "árbol"),
            "🌳 árbol"
        );
        assert_eq!(merge_text("abc", "a1c", "a2c"), "a1c\na2c");
        assert_eq!(merge_text("", "uno", "dos"), "unodos");
    }

    #[test]
    fn concurrent_fields_retry_and_reopen() {
        let (_dir, mut board) = fixture();
        let batch = || vec![op("1", json!({"x":0,"y":1}), true)];
        board.apply("a", batch()).unwrap();
        board
            .apply("b", vec![op("1", json!({"x":9}), false)])
            .unwrap();
        board.apply("a", batch()).unwrap();
        assert_eq!(board.rev, 2);
        board
            .apply("a", vec![op("2", json!({"y":4}), false)])
            .unwrap();
        let saved = Board::open(&board.path).unwrap();
        assert_eq!(saved.doc.objects["obj"], json!({"x":9,"y":4}));
        assert_eq!(board.doc.objects, saved.doc.objects);
    }

    #[test]
    fn deltas_include_deletions_and_ignore_stale_edits() {
        let (_dir, mut board) = fixture();
        let Json(start) = board
            .sync(request(-1, vec![op("a", json!({"x":4}), true)]), true)
            .unwrap();
        assert_eq!(start["objects"]["obj"]["x"], 4);
        board
            .apply("other", vec![op("b", Value::Null, false)])
            .unwrap();
        let Json(end) = board
            .sync(request(1, vec![op("c", json!({"x":5}), false)]), false)
            .unwrap();
        assert_eq!(end["delta"], json!({"obj":null}));
        assert!(!end["host"].as_bool().unwrap());
        assert_eq!(end["peers"]["local-a"]["host"], true);
        assert!(!board.doc.objects.contains_key("obj"));
        let Json(idle) = board.sync(request(board.rev, vec![]), false).unwrap();
        assert!(idle.get("objects").is_none() && idle.get("delta").is_none());
        board
            .apply("other", vec![op("undo", json!({"x":4}), true)])
            .unwrap();
        assert_eq!(board.doc.objects["obj"]["x"], 4);
    }

    #[test]
    fn disk_conflict_is_not_an_ack() {
        let (_dir, mut board) = fixture();
        fs::write(&board.path, "modificación externa").unwrap();
        let result = board.apply("a", vec![op("1", json!({"x":4}), true)]);
        assert_eq!(result, Err(Status::CONFLICT));
        assert!(board.seen.is_empty() && board.doc.objects.is_empty());
        assert_eq!(
            fs::read_to_string(&board.path).unwrap(),
            "modificación externa"
        );
        assert!(create(&board.path).is_err());
        assert!(Board::open(&board.path).is_err());
    }

    #[test]
    fn modified_in_place_blocks_reads_and_tracks_failed_writer() {
        let (_dir, mut board) = fixture();
        fs::write(&board.path, "externo").unwrap();
        assert!(matches!(
            board.sync(request(0, vec![]), true),
            Err(Status::CONFLICT)
        ));
        assert!(board.pending.is_empty());
        let edit = || request(0, vec![op("1", json!({"x":3}), true)]);
        assert!(matches!(board.sync(edit(), false), Err(Status::CONFLICT)));
        assert!(board.pending.contains("guest-a"));
        fs::write(&board.path, EMPTY).unwrap();
        let _ = board.sync(edit(), false).unwrap();
        assert!(board.pending.is_empty());
    }

    #[test]
    fn old_session_cannot_read_replaced_file() {
        let (_dir, mut board) = fixture();
        fs::rename(&board.path, board.path.with_extension("bak")).unwrap();
        create(&board.path).unwrap();
        assert!(matches!(
            board.sync(request(-1, vec![]), false),
            Err(Status::CONFLICT)
        ));
    }

    #[test]
    fn reject_invalid_batch_without_partial_write() {
        let (_dir, mut board) = fixture();
        let result = board.apply(
            "a",
            vec![
                op("1", json!({"x":4}), true),
                op("2", json!("broken"), false),
            ],
        );
        assert_eq!(result, Err(Status::BAD_REQUEST));
        assert_eq!(fs::read(&board.path).unwrap(), EMPTY);
        assert_eq!(board.rev, 0);
    }

    #[test]
    fn two_documents_never_share_permissions() {
        let (_first, a) = fixture();
        let (_second, b) = fixture();
        let a = CanvasServer::open(&a.path).unwrap();
        let b = CanvasServer::open(&b.path).unwrap();
        let url = a.local_url();
        let (origin, token) = url.split_once("/#").unwrap();
        let url_b = b.local_url();
        let (foreign, other_token) = url_b.split_once("/#").unwrap();
        let addr = origin.strip_prefix("http://").unwrap();
        for (source, secret, status) in [
            (foreign, token, 403),
            (origin, other_token, 403),
            (origin, token, 200),
        ] {
            let mut socket = std::net::TcpStream::connect(addr).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let body = json!({"token":secret,"client":"editor","ops":[],"rev":-1,"presence":{}})
                .to_string();
            write!(socket,"POST /sync HTTP/1.1\r\nHost: {addr}\r\nOrigin: {source}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            let mut response = String::new();
            socket.read_to_string(&mut response).unwrap();
            assert!(response.starts_with(&format!("HTTP/1.1 {status} ")));
        }
    }

    #[test]
    fn portable_document_round_trip() {
        let (_dir, mut board) = fixture();
        let objects = json!({
            "a":{"type":"Pluma","points":[[0,0,1],[1,1,0.5]],"group":"g"},
            "b":{"type":"Nota","text":"Idea","group":"g"},
            "c":{"type":"Línea","start":"a","end":"b"},
            "d":{"type":"Escena","view":{"x":1,"y":2,"z":3}},
            "e":{"type":"Archivo","data":"data:text/plain;base64,YQ=="}
        });
        let ops = objects
            .as_object()
            .unwrap()
            .iter()
            .map(|(key, value)| Operation {
                key: key.clone(),
                ..op(key, value.clone(), true)
            })
            .collect();
        board.apply("a", ops).unwrap();
        assert_eq!(
            Board::open(&board.path).unwrap().doc.objects,
            *objects.as_object().unwrap()
        );
        fs::write(&board.path, br#"{"version":2,"objects":{}}"#).unwrap();
        assert!(Board::open(&board.path).is_err());
    }

    #[test]
    fn local_session_does_not_share_implicitly() {
        let (_dir, board) = fixture();
        let server = CanvasServer::open(&board.path).unwrap();
        assert!(server.shared_url().is_none());
        let url = server.local_url();
        assert!(url.starts_with("http://127.0.0.1:"));
        let code = qr(&url);
        assert!(code.len() > 8 && code[4][4]);
        let address = url.split('/').nth(2).unwrap();
        drop(server);
        assert!(std::net::TcpStream::connect(address).is_err());
    }
}
