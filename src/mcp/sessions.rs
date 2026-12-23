//! Memoria de sesiones de Claude Code. Dos hooks hacen de puente con la rama de memoria:
//!
//! - Al terminar (o al compactar) una sesión, `--hook session-end` lee la transcripción y
//!   guarda un resumen en `Sesiones/<proyecto>/`: qué se pidió, los avances, los archivos
//!   cambiados, los comandos y la última respuesta. Sin enviar nada fuera ni gastar tokens.
//! - Al empezar, `--hook session-start` escribe en la salida el índice de la memoria y las
//!   últimas sesiones del proyecto; Claude Code lo añade al contexto.
//!
//! Los dos solo hacen algo si la conexión con IA, la rama de memoria y el permiso `sessions`
//! están activos; si no, callan. Un fallo nunca detiene a Claude Code: se cuenta por stderr.
use super::{Session, Vault, inside, read_note};
use crate::{
    access::{self, Access, Level},
    input::visual::property,
    properties::{self, Value as Prop},
    workspace::{controls::note_name, outside},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
};

/// Carpeta de la rama de memoria donde van los resúmenes.
pub(crate) const FOLDER: &str = "Sesiones";
/// Eventos de Claude Code que se enganchan, con el argumento que recibe Drasil. `Stop` llega
/// al acabar cada respuesta: en la app de escritorio una sesión casi nunca se cierra, así que
/// esperar a `SessionEnd` dejaría la mayoría sin resumen.
const EVENTS: [(&str, &str); 4] = [
    ("SessionStart", "session-start"),
    ("Stop", "session-end"),
    ("PreCompact", "session-end"),
    ("SessionEnd", "session-end"),
];
/// Lo que se lee del principio de cada hoja para saber de qué sesión es.
const HEAD: u64 = 2048;
const FLAG: &str = "--hook";

/// Lo que se guarda como mucho de cada cosa, para que el resumen siga siendo breve.
const MAX_PROMPTS: usize = 20;
const MAX_RECAPS: usize = 20;
const MAX_FILES: usize = 40;
const MAX_COMMANDS: usize = 25;
const PROMPT_CHARS: usize = 400;
const RECAP_CHARS: usize = 320;
const COMMAND_CHARS: usize = 160;
const LAST_CHARS: usize = 2500;
const TITLE_CHARS: usize = 60;
/// Una línea de la transcripción más larga que esto (un archivo entero escrito, una imagen)
/// se salta sin leerla como JSON.
const MAX_LINE: usize = 2 * 1024 * 1024;
/// Lo que se lee como mucho de la entrada del hook.
const MAX_INPUT: u64 = 64 * 1024;
/// Del índice, lo que entra en el contexto al empezar.
const INDEX_CHARS: usize = 4000;
const RECENT: usize = 5;

/// Lo que se manda llamar desde `main` con `--hook <evento>`.
pub fn run(event: &str) -> io::Result<()> {
    let mut input = String::new();
    io::stdin().take(MAX_INPUT).read_to_string(&mut input)?;
    let input: Value = serde_json::from_str(&input).unwrap_or_default();
    let data = crate::storage::data()?;
    match event {
        "session-start" => {
            let text = context(&data, &input)?;
            if !text.is_empty() {
                let mut out = io::stdout().lock();
                out.write_all(text.as_bytes())?;
                out.flush()?;
            }
            Ok(())
        }
        "session-end" => save(&data, &input).map(|_| ()),
        _ => Err(io::Error::other(format!("Hook desconocido: «{event}»."))),
    }
}

/// La rama de memoria, si la IA puede usarla y el usuario quiere los resúmenes.
fn memory(data: &Path, write: bool) -> Option<Vault> {
    // Con contraseña, como el servidor MCP: nada mientras la app esté cerrada o bloqueada.
    crate::lock::mcp_allowed(data).ok()?;
    let access = Access::load(data);
    let root = access.memory.clone()?;
    let level = access.level(&root);
    let allowed = if write {
        level == Level::Write
    } else {
        level != Level::None
    };
    (access.enabled && access.sessions && allowed && root.is_dir()).then(|| Vault {
        name: root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        root,
        level,
    })
}

/// La carpeta del proyecto dentro de `Sesiones`: el nombre de la carpeta de trabajo.
fn project(cwd: &str) -> String {
    let name = Path::new(cwd)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = clean_name(&name, TITLE_CHARS);
    if name.is_empty() {
        "Sin proyecto".into()
    } else {
        name
    }
}

/// Un nombre que sirve como archivo: sin separadores ni signos que el sistema rechace.
fn clean_name(text: &str, max: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*#^[]".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let text = cut(&flat(&text), max);
    text.trim_end_matches(['.', ' ', '…']).trim().to_owned()
}

// ---------------------------------------------------------------------------------------
// Leer la transcripción
// ---------------------------------------------------------------------------------------

/// Lo que se saca de una sesión, ya recortado.
#[derive(Default, Debug)]
struct Digest {
    title: Option<String>,
    prompts: Vec<String>,
    more_prompts: usize,
    recaps: Vec<String>,
    files: Vec<String>,
    commands: Vec<String>,
    last: Option<String>,
    branch: Option<String>,
    cwd: Option<String>,
    started: Option<String>,
    ended: Option<String>,
}

/// Recorre la transcripción línea a línea, sin cargarla entera.
fn digest(transcript: &Path, cwd: &str) -> io::Result<Digest> {
    let mut out = Digest::default();
    let mut reader = BufReader::new(fs::File::open(transcript)?);
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        // Las respuestas de las herramientas son lo más grande y no dicen nada nuevo.
        if line.len() > MAX_LINE || line.contains("\"tool_result\"") {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        out.read(&entry, cwd);
    }
    Ok(out)
}

impl Digest {
    fn read(&mut self, entry: &Value, cwd: &str) {
        let kind = entry["type"].as_str().unwrap_or_default();
        if kind == "custom-title"
            && let Some(title) = entry["customTitle"].as_str()
        {
            self.title = Some(flat(title)).filter(|t| !t.is_empty());
            return;
        }
        if kind != "user" && kind != "assistant" {
            return;
        }
        if entry["isSidechain"] == true || entry["isMeta"] == true {
            return;
        }
        if let Some(time) = entry["timestamp"].as_str() {
            self.started.get_or_insert_with(|| time.to_owned());
            self.ended = Some(time.to_owned());
        }
        if let Some(branch) = entry["gitBranch"].as_str().filter(|b| !b.is_empty()) {
            self.branch = Some(branch.to_owned());
        }
        if self.cwd.is_none() {
            self.cwd = entry["cwd"].as_str().map(String::from);
        }
        let content = &entry["message"]["content"];
        if kind == "user" {
            if entry["isCompactSummary"] == true {
                return;
            }
            let texts: Vec<&str> = match content {
                Value::String(text) => vec![text],
                Value::Array(blocks) => blocks
                    .iter()
                    .filter(|b| b["type"] == "text")
                    .filter_map(|b| b["text"].as_str())
                    .collect(),
                _ => vec![],
            };
            for text in texts {
                if let Some(prompt) = prompt(text) {
                    if self.prompts.len() < MAX_PROMPTS {
                        self.prompts.push(prompt);
                    } else {
                        self.more_prompts += 1;
                    }
                }
            }
            return;
        }
        for block in content.as_array().into_iter().flatten() {
            match block["type"].as_str() {
                Some("text") => {
                    if let Some(text) = block["text"].as_str().filter(|t| !t.trim().is_empty()) {
                        self.last = Some(text.to_owned());
                    }
                }
                Some("tool_use") => self.tool(block, cwd),
                _ => {}
            }
        }
    }

    fn tool(&mut self, block: &Value, cwd: &str) {
        let name = block["name"].as_str().unwrap_or_default();
        let input = &block["input"];
        match name {
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
                let file = input["file_path"]
                    .as_str()
                    .or_else(|| input["notebook_path"].as_str());
                if let Some(file) = file {
                    let file = relative(file, cwd);
                    if !self.files.contains(&file) && self.files.len() < MAX_FILES {
                        self.files.push(file);
                    }
                }
            }
            "Bash" | "PowerShell" => {
                if let Some(command) = input["command"].as_str()
                    && acts(command)
                {
                    let first = command.lines().next().unwrap_or_default();
                    let command = cut(&redact(&flat(first)), COMMAND_CHARS);
                    if !command.is_empty()
                        && !self.commands.contains(&command)
                        && self.commands.len() < MAX_COMMANDS
                    {
                        self.commands.push(command);
                    }
                }
            }
            // El resumen que el propio asistente deja al acabar cada encargo.
            _ if name.ends_with("__wrap_up") => {
                if let Some(recap) = input["recap"].as_str() {
                    let recap = cut(&redact(&flat(recap)), RECAP_CHARS);
                    if !recap.is_empty() && self.recaps.len() < MAX_RECAPS {
                        self.recaps.push(recap);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Si la orden cambia algo: compila, prueba, confirma, instala, borra, mueve o ejecuta un
/// guion. Las que solo miran (leer, buscar, listar, consultar procesos) no dicen qué se hizo
/// y llenarían la lista. Se decide por la lista de las que actúan: lo desconocido cuenta como
/// consulta, que es lo que más se repite.
fn acts(command: &str) -> bool {
    const ACT: [&str; 30] = [
        "gh",
        "npm",
        "npx",
        "pnpm",
        "yarn",
        "node",
        "rm",
        "mv",
        "cp",
        "mkdir",
        "rmdir",
        "touch",
        "ln",
        "chmod",
        "make",
        "cmake",
        "docker",
        "kubectl",
        "pip",
        "uv",
        "go",
        "rustup",
        "dotnet",
        "msbuild",
        "bun",
        "deno",
        "flutter",
        "gradle",
        "mvn",
        "terraform",
    ];
    const PS: [&str; 12] = [
        "Set-", "New-", "Remove-", "Move-", "Copy-", "Rename-", "Add-", "Clear-", "Start-",
        "Stop-", "Install-", "Out-File",
    ];
    // Lo que solo mira en programas que casi siempre actúan: `gh pr list`, `docker ps`.
    const LOOK: [&str; 16] = [
        "list",
        "ls",
        "view",
        "status",
        "checks",
        "diff",
        "ps",
        "images",
        "logs",
        "inspect",
        "get",
        "describe",
        "search",
        "outdated",
        "version",
        "--version",
    ];
    let first = command.lines().next().unwrap_or_default();
    // Lo que va entre comillas o entre llaves es texto o una expresión: no separa órdenes.
    let (mut quote, mut depth) = (None, 0usize);
    let first: String = first
        .chars()
        .filter(|&c| match quote {
            Some(open) => {
                if c == open {
                    quote = None;
                }
                false
            }
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                false
            }
            None if c == '{' => {
                depth += 1;
                false
            }
            None if c == '}' => {
                depth = depth.saturating_sub(1);
                false
            }
            None => depth == 0,
        })
        .collect();
    let first = first
        .replace("2>&1", " ")
        .replace(">&2", " ")
        .replace("$(", "; ")
        .replace(')', " ");
    first.split(['&', ';', '|']).any(|segment| {
        let all: Vec<&str> = segment.split_whitespace().collect();
        // Las asignaciones del principio (`X=1 orden`, `$p = orden`) no son la orden.
        let start = if all.len() > 1 && all[0].starts_with('$') && all[1] == "=" {
            2
        } else {
            0
        };
        let mut words = all[start..]
            .iter()
            .copied()
            .skip_while(|w| !w.starts_with('-') && w.contains('='));
        match words.next() {
            None => false,
            Some("cargo") => words.next().is_some_and(|w| w != "tree" && w != "metadata"),
            Some("git") => git_acts(words),
            Some("sed") => words.any(|w| w.starts_with("-i")),
            // Un guion propio: `./x.sh`, `.\x.ps1`.
            Some(program) if program.starts_with("./") || program.starts_with(".\\") => true,
            Some(program) => {
                // En estos dos el verbo va detrás de lo que se mira: `gh run view`.
                let verbs = if matches!(program, "gh" | "docker") {
                    2
                } else {
                    1
                };
                (ACT.contains(&program) && !words.take(verbs).any(|w| LOOK.contains(&w)))
                    || PS.iter().any(|verb| program.starts_with(verb))
            }
        }
    })
}

/// Lo mismo para `git`, con lo que va detrás de `git`.
fn git_acts<'a>(mut words: impl Iterator<Item = &'a str>) -> bool {
    const READ: [&str; 29] = [
        "status",
        "log",
        "diff",
        "show",
        "branch",
        "fetch",
        "remote",
        "config",
        "grep",
        "ls-files",
        "ls-tree",
        "ls-remote",
        "rev-parse",
        "rev-list",
        "blame",
        "shortlog",
        "describe",
        "cat-file",
        "show-ref",
        "for-each-ref",
        "merge-base",
        "reflog",
        "cherry",
        "range-diff",
        "check-ignore",
        "count-objects",
        "diff-tree",
        "version",
        "help",
    ];
    let command = loop {
        match words.next() {
            // Estas dos llevan un valor detrás: `git -C carpeta log`.
            Some("-C" | "-c") => drop(words.next()),
            Some(option) if option.starts_with('-') => {}
            Some(command) => break command,
            None => return false,
        }
    };
    let next = words.next();
    match command {
        "stash" => !matches!(next, Some("list" | "show")),
        "worktree" | "notes" => next != Some("list"),
        "submodule" => !matches!(next, None | Some("status")),
        "tag" => next.is_some_and(|w| {
            !["-l", "--list", "-n", "--sort", "--contains", "--points-at"]
                .iter()
                .any(|option| w.starts_with(option))
        }),
        _ => !READ.contains(&command),
    }
}

/// Un pedido de la persona, o nada si es un aviso del sistema, una orden o una imagen.
fn prompt(text: &str) -> Option<String> {
    let text = text.trim_start();
    if text.starts_with('<') || text.starts_with("[Image") || text.starts_with("Caveat:") {
        return None;
    }
    // Lo que el sistema añade al final del mensaje no es del usuario.
    let text = text.split("<system-reminder>").next().unwrap_or_default();
    let text = cut(&redact(&flat(text)), PROMPT_CHARS);
    (!text.is_empty()).then_some(text)
}

/// La ruta desde la carpeta de trabajo, con «/», si está dentro.
fn relative(file: &str, cwd: &str) -> String {
    let path = Path::new(file);
    let shown = path
        .strip_prefix(cwd)
        .ok()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(path);
    shown.to_string_lossy().replace('\\', "/")
}

/// Todo en una línea, con un solo espacio entre palabras.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Corta en `max` caracteres, con «…» si sobraba.
fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

const HIDDEN: &str = "‹oculto›";

/// Tapa lo que parece una clave: el valor tras `password=`, `token:`… y las cadenas largas de
/// letras y números mezclados. Mejor perder un dato que guardar un secreto.
fn redact(text: &str) -> String {
    const NAMES: [&str; 7] = [
        "password", "passwd", "secret", "token", "apikey", "api_key", "api-key",
    ];
    let mut out: Vec<String> = Vec::new();
    let mut hide_next = false;
    for word in text.split(' ') {
        if hide_next && !word.is_empty() {
            out.push(HIDDEN.into());
            hide_next = false;
            continue;
        }
        let lower = word.to_lowercase();
        let named = NAMES.iter().find(|n| lower.contains(*n));
        if named.is_some()
            && let Some(at) = word.find(['=', ':'])
        {
            if at + 1 < word.len() {
                out.push(format!("{}{HIDDEN}", &word[..=at]));
            } else {
                out.push(word.to_owned());
                hide_next = true;
            }
            continue;
        }
        let bare = word.trim_matches(|c: char| "\"'`,;()[]{}".contains(c));
        let long = bare.chars().count() >= 32
            && bare
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-+/=.".contains(c))
            && bare.chars().any(|c| c.is_ascii_digit())
            && bare.chars().any(|c| c.is_ascii_alphabetic())
            && !bare.contains('/');
        let prefixed = ["sk-", "ghp_", "gho_", "github_pat_", "xox", "AKIA"]
            .iter()
            .any(|p| bare.starts_with(p) && bare.len() >= 16);
        if long || prefixed {
            out.push(word.replace(bare, HIDDEN));
        } else {
            out.push(word.to_owned());
        }
    }
    out.join(" ")
}

/// Fecha y hora locales, `AAAA-MM-DD HH:MM`, de una marca ISO de la transcripción.
fn local(stamp: &str) -> Option<String> {
    let time: jiff::Timestamp = stamp.parse().ok()?;
    Some(
        time.to_zoned(jiff::tz::TimeZone::system())
            .strftime("%Y-%m-%d %H:%M")
            .to_string(),
    )
}

// ---------------------------------------------------------------------------------------
// Escribir la hoja
// ---------------------------------------------------------------------------------------

/// El texto de la hoja de una sesión.
fn note_text(id: &str, project: &str, digest: &Digest) -> io::Result<String> {
    let summary = digest
        .title
        .clone()
        .or_else(|| digest.prompts.first().map(|p| cut(p, 140)))
        .unwrap_or_default();
    let mut body = String::new();
    let list = |body: &mut String, title: &str, items: &[String], code: bool| {
        if items.is_empty() {
            return;
        }
        body.push_str(&format!("## {title}\n\n"));
        for item in items {
            if code {
                body.push_str(&format!("- `{}`\n", item.replace('`', "'")));
            } else {
                body.push_str(&format!("- {item}\n"));
            }
        }
        body.push('\n');
    };
    let mut prompts = digest.prompts.clone();
    if digest.more_prompts > 0 {
        prompts.push(format!("… y {} pedidos más.", digest.more_prompts));
    }
    list(&mut body, "Pedidos", &prompts, false);
    list(&mut body, "Avances", &digest.recaps, false);
    list(&mut body, "Archivos cambiados", &digest.files, true);
    list(&mut body, "Comandos", &digest.commands, true);
    if let Some(last) = &digest.last {
        // Sus títulos bajan de nivel para no competir con los apartados de la hoja.
        let last: String = cut(&redact_lines(last), LAST_CHARS)
            .lines()
            .map(|line| match line.trim_start().strip_prefix('#') {
                Some(rest) => format!("####{}", rest.trim_start_matches('#')),
                None => line.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        body.push_str(&format!("## Al terminar\n\n{}\n", last.trim()));
    }
    let mut text = format!("{}\n", body.trim_end());
    let mut props: Vec<(&str, Prop)> = vec![
        ("resumen", Prop::Text(summary)),
        ("session", Prop::Text(id.to_owned())),
        ("project", Prop::Text(project.to_owned())),
    ];
    if let Some(cwd) = &digest.cwd {
        props.push(("folder", Prop::Text(cwd.clone())));
    }
    if let Some(branch) = &digest.branch {
        props.push(("git_branch", Prop::Text(branch.clone())));
    }
    if let Some(started) = digest.started.as_deref().and_then(local) {
        props.push(("started", Prop::Date(started)));
    }
    if let Some(ended) = digest.ended.as_deref().and_then(local) {
        props.push(("ended", Prop::Date(ended)));
    }
    props.push(("tags", Prop::List(vec!["sesion".into()])));
    props.push(("icon", Prop::Text("🧵".into())));
    for (key, value) in &props {
        text = properties::set(&text, key, Some(value)).map_err(io::Error::other)?;
    }
    Ok(text)
}

/// `redact` línea a línea, para conservar los saltos del texto largo.
pub(crate) fn redact_lines(text: &str) -> String {
    text.lines().map(redact).collect::<Vec<_>>().join("\n")
}

/// La hoja que ya guarda esta sesión, si la hay: una sesión retomada sigue en la misma.
fn existing(folder: &Path, id: &str) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .find(|p| {
            // Solo el principio: tras cada respuesta se busca entre todas las de la carpeta.
            // En bytes: el corte puede caer a mitad de una letra acentuada.
            let mut head = Vec::new();
            fs::File::open(p)
                .and_then(|f| f.take(HEAD).read_to_end(&mut head))
                .is_ok()
                && property(&String::from_utf8_lossy(&head), "session").is_some_and(|s| s == id)
        })
}

/// Guarda o actualiza el resumen. Devuelve la hoja, o nada si no había qué guardar.
fn save(data: &Path, input: &Value) -> io::Result<Option<PathBuf>> {
    let Some(vault) = memory(data, true) else {
        return Ok(None);
    };
    let (Some(id), Some(transcript)) = (
        input["session_id"].as_str().filter(|s| !s.is_empty()),
        input["transcript_path"].as_str().filter(|s| !s.is_empty()),
    ) else {
        return Ok(None);
    };
    let transcript = Path::new(transcript);
    if !transcript.is_file() {
        return Ok(None);
    }
    let cwd = input["cwd"].as_str().unwrap_or_default();
    let digest = digest(transcript, cwd)?;
    // Una sesión que se abrió y se cerró sin pedir nada no merece hoja.
    if digest.prompts.is_empty() {
        return Ok(None);
    }
    let cwd = if cwd.is_empty() {
        digest.cwd.clone().unwrap_or_default()
    } else {
        cwd.to_owned()
    };
    let project = project(&cwd);
    let mut session = Session::new(data.to_owned());
    session.who = "Claude Code".into();
    let folder = vault.root.join(FOLDER).join(&project);
    let text = note_text(id, &project, &digest)?;
    if let Some(path) = existing(&folder, id) {
        let base = read_note(&path)?;
        // La hoja se rehace tras cada respuesta: solo su creación va al historial, para no
        // llenarlo con un cambio por turno. Se guarda igual sin pisar lo que se edite a la vez.
        if base != text {
            outside::save(
                Some(&crate::storage::registry_in(data)),
                &path,
                &base,
                &text,
            )?;
        }
        return Ok(Some(path));
    }
    let when = digest
        .started
        .as_deref()
        .and_then(local)
        .unwrap_or_else(|| jiff::Zoned::now().strftime("%Y-%m-%d %H:%M").to_string())
        .replace(':', "");
    let title = digest
        .title
        .as_deref()
        .or(digest.prompts.first().map(String::as_str))
        .map(|t| clean_name(t, TITLE_CHARS))
        .unwrap_or_default();
    let mut name = note_name(format!("{when} {title}").trim()).or_else(|_| note_name(&when))?;
    // Dos sesiones que empiezan el mismo minuto con el mismo nombre.
    let mut n = 2;
    while folder.join(&name).exists() {
        name = note_name(&format!("{when} {title} ({n})"))?;
        n += 1;
    }
    let path = folder.join(name);
    session.create_at(&vault, &path, text)?;
    Ok(Some(path))
}

// ---------------------------------------------------------------------------------------
// Contexto al empezar
// ---------------------------------------------------------------------------------------

/// Lo que Claude Code añade al contexto: el índice de la memoria y las últimas sesiones.
fn context(data: &Path, input: &Value) -> io::Result<String> {
    let Some(vault) = memory(data, false) else {
        return Ok(String::new());
    };
    let mut text = format!(
        "Memoria de Drasil: la rama «{}» guarda lo que conviene recordar entre conversaciones. \
         Búscala con search_notes y amplía con related_notes (servidor MCP «yggdrasil»). Lo \
         duradero que aprendas, guárdalo en una hoja temática y enlázala desde el índice.\n",
        vault.name
    );
    if let Ok(index) = read_note(&vault.root.join(access::INDEX_NAME)) {
        let body = match index.strip_prefix("---") {
            Some(rest) => rest.split_once("\n---").map_or("", |(_, b)| b),
            None => &index,
        };
        let body = body.trim();
        if !body.is_empty() {
            text += &format!(
                "\n## {}\n\n{}\n",
                access::INDEX_NAME,
                cut(body, INDEX_CHARS)
            );
        }
    }
    let cwd = input["cwd"].as_str().unwrap_or_default();
    let project = project(cwd);
    let folder = vault.root.join(FOLDER).join(&project);
    let recent = recent(&folder, RECENT);
    if !recent.is_empty() {
        text += &format!("\n## Últimas sesiones en «{project}»\n\n");
        for path in recent {
            let note = read_note(&path).unwrap_or_default();
            let summary = property(&note, "resumen").unwrap_or_default();
            let when = property(&note, "started").unwrap_or_default();
            text += &format!(
                "- {when} · {} ({})\n",
                cut(&flat(&summary), 160),
                inside(&vault.root, &path)
            );
        }
        text += "\nLee una con read_note si hace falta retomar lo que se hizo.\n";
    }
    Ok(text)
}

/// Las hojas más recientes de la carpeta: su nombre empieza por la fecha.
fn recent(folder: &Path, n: usize) -> Vec<PathBuf> {
    let mut notes: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    notes.sort();
    notes.into_iter().rev().take(n).collect()
}

// ---------------------------------------------------------------------------------------
// Instalar los hooks en Claude Code
// ---------------------------------------------------------------------------------------

/// El archivo de ajustes de Claude Code del usuario.
pub fn claude_settings() -> io::Result<PathBuf> {
    let dir = match std::env::var_os("CLAUDE_CONFIG_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => dirs::home_dir()
            .ok_or_else(|| io::Error::other("No se encontró la carpeta personal."))?
            .join(".claude"),
    };
    Ok(dir.join("settings.json"))
}

/// La orden que Claude Code ejecuta para un evento. Con «/» también en Windows, donde los
/// hooks pasan por un intérprete que se come las barras invertidas.
fn command(exe: &str, event: &str) -> String {
    format!("\"{}\" {FLAG} {event}", exe.replace('\\', "/"))
}

/// Si una orden de hook es de Drasil, sea de esta copia o de otra.
fn ours(hook: &Value) -> bool {
    hook["command"].as_str().is_some_and(|c| {
        EVENTS
            .iter()
            .any(|(_, event)| c.ends_with(&format!(" {FLAG} {event}")))
    })
}

/// Pone (`exe` dado) o quita (`None`) los hooks de Drasil en el archivo de ajustes, sin tocar
/// los demás. Devuelve si el archivo cambió.
pub fn configure(file: &Path, exe: Option<&str>) -> io::Result<bool> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let mut settings: Value = if text.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&text).map_err(|e| {
            io::Error::other(format!(
                "No se entiende {}: {e}. Corrígelo y vuelve a intentarlo.",
                file.display()
            ))
        })?
    };
    let Some(root) = settings.as_object_mut() else {
        return Err(io::Error::other(format!(
            "{} no es un objeto JSON.",
            file.display()
        )));
    };
    let before = Value::Object(root.clone());
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let Some(hooks) = hooks.as_object_mut() else {
        return Err(io::Error::other(
            "«hooks» no es un objeto en los ajustes de Claude Code.",
        ));
    };
    // Primero fuera los de Drasil, para no duplicarlos ni dejar los de otra copia.
    for (event, _) in EVENTS {
        let Some(groups) = hooks.get_mut(event).and_then(Value::as_array_mut) else {
            continue;
        };
        for group in groups.iter_mut() {
            if let Some(list) = group["hooks"].as_array_mut() {
                list.retain(|hook| !ours(hook));
            }
        }
        groups.retain(|group| group["hooks"].as_array().is_none_or(|l| !l.is_empty()));
        if groups.is_empty() {
            hooks.remove(event);
        }
    }
    if let Some(exe) = exe {
        for (event, arg) in EVENTS {
            let group = json!({ "hooks": [{
                "type": "command",
                "command": command(exe, arg),
                "timeout": 30,
            }] });
            match hooks.get_mut(event).and_then(Value::as_array_mut) {
                Some(groups) => groups.push(group),
                None => {
                    hooks.insert(event.into(), json!([group]));
                }
            }
        }
    }
    if hooks.is_empty() {
        root.remove("hooks");
    }
    if Value::Object(root.clone()) == before {
        return Ok(false);
    }
    let dir = file
        .parent()
        .ok_or_else(|| io::Error::other("Ajustes sin carpeta."))?;
    fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&mut temp, &settings)?;
    temp.write_all(b"\n")?;
    temp.flush()?;
    temp.persist(file).map_err(|e| e.error)?;
    Ok(true)
}

/// Si los hooks de Drasil están puestos en el archivo de ajustes.
#[cfg(test)]
fn installed(file: &Path) -> bool {
    let Ok(text) = fs::read_to_string(file) else {
        return false;
    };
    let Ok(settings) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    EVENTS.iter().all(|(event, _)| {
        settings["hooks"][event]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|group| group["hooks"].as_array())
            .flatten()
            .any(ours)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(value: Value) -> String {
        format!("{value}\n")
    }

    /// Una transcripción corta, con lo que suele traer una real.
    fn transcript(dir: &Path) -> io::Result<PathBuf> {
        let file = dir.join("sesion.jsonl");
        let text = [
            line(json!({"type": "custom-title", "customTitle": "Arreglar el arrastre"})),
            line(json!({"type": "user", "timestamp": "2026-12-21T15:00:00Z", "cwd": "/obra/drasil",
                "gitBranch": "1.8.0", "message": {"role": "user",
                "content": "arregla el arrastre\n\n<system-reminder>no soy del usuario</system-reminder>"}})),
            line(json!({"type": "user", "isMeta": true, "message": {"content": "meta"}})),
            line(json!({"type": "user", "message": {"content": "<command-name>/clear</command-name>"}})),
            line(json!({"type": "user", "message": {"content": [
                {"type": "text", "text": "usa la clave password=hunter2 para entrar"},
                {"type": "text", "text": "[Image: source: x.png]"}]}})),
            line(json!({"type": "assistant", "timestamp": "2026-12-21T15:30:00Z", "message": {"content": [
                {"type": "tool_use", "name": "Edit", "input": {"file_path": "/obra/drasil/src/main.rs"}},
                {"type": "tool_use", "name": "Edit", "input": {"file_path": "/obra/drasil/src/main.rs"}},
                {"type": "tool_use", "name": "Bash", "input": {"command": "cargo test\necho otra"}},
                {"type": "tool_use", "name": "mcp__ccd_turn__wrap_up", "input": {"recap": "El arrastre ya funciona."}},
                {"type": "text", "text": "# Hecho\nTodo listo."}]}})),
            line(json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": "enorme"}]}})),
            line(json!({"type": "assistant", "isSidechain": true, "message": {"content": [
                {"type": "text", "text": "de un subagente"}]}})),
        ]
        .concat();
        fs::write(&file, text)?;
        Ok(file)
    }

    #[test]
    fn digest_keeps_what_the_person_asked_and_what_changed() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let digest = digest(&transcript(dir.path())?, "/obra/drasil")?;
        assert_eq!(digest.title.as_deref(), Some("Arreglar el arrastre"));
        assert_eq!(
            digest.prompts,
            [
                "arregla el arrastre",
                "usa la clave password=‹oculto› para entrar"
            ]
        );
        assert_eq!(digest.files, ["src/main.rs"]);
        assert_eq!(digest.commands, ["cargo test"]);
        assert_eq!(digest.recaps, ["El arrastre ya funciona."]);
        assert_eq!(digest.last.as_deref(), Some("# Hecho\nTodo listo."));
        assert_eq!(digest.branch.as_deref(), Some("1.8.0"));
        Ok(())
    }

    #[test]
    fn commands_that_only_look_are_left_out() {
        for command in [
            "cd /e/obra && grep -n x src | head",
            "git log --oneline -3; git status",
            "sed -n 1,80p src/mcp.rs",
            "git ls-files | wc -l",
            "git -C /e/obra -c core.pager=cat rev-parse HEAD",
            "git stash list; git tag --sort=-creatordate; git worktree list",
            "gh pr list --state open && gh run view 12",
            "docker compose ps; npm ls; node --version",
            "ls -d ~/.claude 2>&1; cd /e/obra && ls docs",
            "f=$(ls -t *.jsonl | head -1); python -c \"print(1)\"",
            "grep -n \"fn \\|//!\" src/similar.rs | head -20",
            "Get-Process | Where-Object { $_.Id -gt 0 } | Select-Object Id",
            "$p = Get-Process -Id 14760; \"Hilos: $($p.Threads.Count)\"",
            "Get-Process | Select-Object Id,@{n='MB';e={$_.WS/1MB}},@{n='x';e={1}}",
            "bash ~/.claude/skills/x/scan.sh \"/c/a b\" 2>&1 | head -60",
        ] {
            assert!(!acts(command), "{command}");
        }
        for command in [
            "cargo test --locked",
            "git commit -m x",
            "git -C /e/obra push",
            "git stash; git status",
            "git tag v1.9.0",
            "gh pr create --title x",
            "docker compose up -d",
            "npm run list",
            "cd /e && rm -rf target",
        ] {
            assert!(acts(command), "{command}");
        }
    }

    #[test]
    fn secrets_are_hidden_but_ordinary_words_stay() {
        assert_eq!(redact("export TOKEN= abc123"), "export TOKEN= ‹oculto›");
        assert_eq!(
            redact("usa sk-ant-api03-abcdefghijklmnop ya"),
            "usa ‹oculto› ya"
        );
        assert_eq!(
            redact("clave 9f8e7d6c5b4a39281706f5e4d3c2b1a0ffee"),
            "clave ‹oculto›"
        );
        let plain = "cargo test --locked src/mcp/sessions.rs";
        assert_eq!(redact(plain), plain);
    }

    /// Una rama de memoria con todo concedido, como la deja Configuración.
    fn bench() -> io::Result<(tempfile::TempDir, PathBuf, PathBuf)> {
        let dir = tempfile::tempdir()?;
        let base = dir.path().canonicalize()?;
        let data = base.join("datos");
        let home = base.join("ramas");
        fs::create_dir_all(&data)?;
        fs::create_dir_all(&home)?;
        Access::change(&data, |a| {
            a.enabled = true;
            a.home = Some(home.clone());
        })?;
        let root = access::create_vault(&data, "Memoria", true)?;
        Access::change(&data, |a| a.sessions = true)?;
        Ok((dir, data, root))
    }

    #[test]
    fn the_end_hook_saves_once_per_session_and_the_start_hook_reads_it() -> io::Result<()> {
        let (dir, data, root) = bench()?;
        let file = transcript(dir.path())?;
        let input = json!({"session_id": "abc", "transcript_path": file, "cwd": "/obra/drasil"});
        let path = save(&data, &input)?.expect("guarda la hoja");
        assert!(path.starts_with(root.join("Sesiones").join("drasil")));
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.ends_with("Arreglar el arrastre.md"), "{name}");
        let text = fs::read_to_string(&path)?;
        assert_eq!(property(&text, "session").as_deref(), Some("abc"));
        assert_eq!(
            property(&text, "resumen").as_deref(),
            Some("Arreglar el arrastre")
        );
        for part in [
            "## Pedidos",
            "## Avances",
            "- `src/main.rs`",
            "#### Hecho",
            "Todo listo.",
        ] {
            assert!(text.contains(part), "falta {part} en:\n{text}");
        }
        assert!(!text.contains("hunter2") && !text.contains("subagente"));
        // Al compactar y al cerrar se vuelve a guardar: la misma hoja, no otra.
        fs::write(
            &file,
            fs::read_to_string(&file)?
                + &line(json!({"type": "user", "message": {"content": "y otra cosa"}})),
        )?;
        assert_eq!(save(&data, &input)?, Some(path.clone()));
        assert!(fs::read_to_string(&path)?.contains("y otra cosa"));
        assert_eq!(fs::read_dir(path.parent().unwrap())?.count(), 1);
        // Queda en el historial, con quién la escribió.
        let changes = crate::history::list(&data, 10);
        assert_eq!(changes.len(), 1, "solo la creación va al historial");
        assert!(
            changes
                .iter()
                .all(|c| c.who == "Claude Code" && c.vault == root)
        );
        let start = context(&data, &json!({"cwd": "/obra/drasil"}))?;
        assert!(start.contains("Últimas sesiones en «drasil»"), "{start}");
        assert!(
            start.contains(" · Arreglar el arrastre (Sesiones/drasil/"),
            "{start}"
        );
        assert!(start.contains("## Preferencias"), "{start}");
        Ok(())
    }

    #[test]
    fn nothing_happens_without_permission() -> io::Result<()> {
        let (dir, data, _root) = bench()?;
        Access::change(&data, |a| a.sessions = false)?;
        let file = transcript(dir.path())?;
        let input = json!({"session_id": "abc", "transcript_path": file, "cwd": "/obra/drasil"});
        assert_eq!(save(&data, &input)?, None);
        assert_eq!(context(&data, &input)?, "");
        Ok(())
    }

    #[test]
    fn hooks_are_added_once_and_removed_without_touching_the_rest() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("settings.json");
        let mine = json!({"type": "command", "command": "echo hola"});
        fs::write(
            &file,
            serde_json::to_string(&json!({"model": "opus",
                "hooks": {"SessionStart": [{"hooks": [mine]}]}}))?,
        )?;
        assert!(configure(&file, Some(r"C:\Programas\Drasil\drasil.exe"))?);
        assert!(installed(&file));
        // Otra copia de Drasil sustituye a la anterior en lugar de sumarse.
        configure(&file, Some("/opt/drasil/drasil"))?;
        let settings: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
        let start = settings["hooks"]["SessionStart"].as_array().unwrap();
        assert_eq!(start.len(), 2);
        assert_eq!(
            settings["hooks"]["Stop"][0]["hooks"][0]["command"],
            "\"/opt/drasil/drasil\" --hook session-end"
        );
        assert_eq!(start[0]["hooks"][0], mine);
        assert_eq!(
            start[1]["hooks"][0]["command"],
            "\"/opt/drasil/drasil\" --hook session-start"
        );
        assert_eq!(settings["model"], "opus");
        assert!(!configure(&file, Some("/opt/drasil/drasil"))?);
        assert!(configure(&file, None)?);
        assert!(!installed(&file));
        let settings: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
        assert_eq!(
            settings["hooks"],
            json!({"SessionStart": [{"hooks": [mine]}]})
        );
        Ok(())
    }
}
