use super::*;
use crate::input::visual::property;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

struct Bench {
    _dir: tempfile::TempDir,
    session: Session,
    base: PathBuf,
    root: PathBuf,
}

/// Una bóveda «Notas» con permiso para escribir y otra «Privada» sin acceso.
fn setup() -> io::Result<Bench> {
    let dir = tempfile::tempdir()?;
    let base = dir.path().canonicalize()?;
    let data = base.join("datos");
    let (root, secret) = (base.join("Notas"), base.join("Privada"));
    for path in [&data, &root, &secret] {
        fs::create_dir(path)?;
    }
    fs::write(secret.join("clave.md"), "tesoro")?;
    fs::write(base.join("fuera.md"), "tesoro")?;
    let registry = storage::registry_in(&data);
    storage::register(
        &registry,
        &storage::Vault::new(root.clone(), storage::Scope::Global),
    )?;
    storage::register(
        &registry,
        &storage::Vault::new(secret.clone(), storage::Scope::Global),
    )?;
    Access::change(&data, |access| {
        access.enabled = true;
        access.set(&root, Level::Write);
    })?;
    Ok(Bench {
        _dir: dir,
        session: Session::new(data),
        base,
        root,
    })
}

impl Bench {
    fn run(&mut self, name: &str, mut args: Value) -> Result<String, String> {
        if args["vault"].is_null() {
            args["vault"] = "Notas".into();
        }
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": name, "arguments": args } });
        let reply = self.session.receive(&request.to_string()).unwrap();
        let result = &reply["result"];
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        if result["isError"] == json!(true) {
            Err(text)
        } else {
            Ok(text)
        }
    }

    fn allow(&self, edit: impl FnOnce(&mut Access)) {
        Access::change(&self.session.data, edit).unwrap();
    }
}

fn id(message: &str) -> String {
    let (_, rest) = message.split_once("Cambio ").unwrap();
    rest.split('.').next().unwrap().to_owned()
}

#[test]
fn speaks_the_protocol() -> io::Result<()> {
    let mut b = setup()?;
    let hello = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "clientInfo": { "name": "claude" } } });
    let reply = b.session.receive(&hello.to_string()).unwrap();
    assert_eq!(reply["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(b.session.who, "claude");
    let notice = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert!(b.session.receive(notice).is_none());
    assert_eq!(b.session.receive("{").unwrap()["error"]["code"], -32700);
    let odd = r#"{"jsonrpc":"2.0","id":"x","method":"raro"}"#;
    assert_eq!(b.session.receive(odd).unwrap()["error"]["code"], -32601);
    for tool in tools::all() {
        let result = b.run(tool["name"].as_str().unwrap(), json!({}));
        assert_ne!(result, Err("No existe esa herramienta.".into()));
    }
    Ok(())
}

#[test]
fn stays_inside_what_was_granted() -> io::Result<()> {
    let mut b = setup()?;
    let outside = b.base.join("fuera.md");
    let absolute = outside.to_string_lossy().into_owned();
    let bad = [
        "../fuera.md",
        "a/../../fuera.md",
        "..\\fuera.md",
        ".git/x.md",
        "",
        &absolute,
    ];
    // En Unix una ruta absoluta se lee como una ruta de la bóveda, que no existe.
    for path in bad {
        let read = b.run("read_note", json!({ "path": path }));
        assert!(read.is_err(), "{path}");
    }
    for path in &bad[..5] {
        let made = b.run("create_note", json!({ "path": path, "content": "x" }));
        assert!(made.is_err(), "{path}");
    }
    assert_eq!(fs::read_to_string(&outside)?, "tesoro");
    let secret = json!({ "vault": "Privada", "path": "clave.md" });
    assert!(b.run("read_note", secret).is_err());
    let vaults = b.run("list_vaults", json!({})).unwrap();
    assert!(!vaults.contains("Privada"));
    // Sin bóveda concreta busca en todas las permitidas, y solo en esas.
    let found = b.run("search_notes", json!({ "vault": 0, "query": "tesoro" }));
    assert_eq!(found.unwrap(), "Sin resultados.");
    assert!(b.run("create_vault", json!({ "name": "Otra" })).is_err());
    fs::write(b.root.join("a.md"), "x")?;
    let denied = b.run("delete_note", json!({ "path": "a.md" }));
    assert!(denied.unwrap_err().contains("permitido"));
    assert!(b.root.join("a.md").exists());
    let root = b.root.clone();
    b.allow(|access| access.set(&root, Level::Read));
    let denied = b.run("create_note", json!({ "path": "b.md" }));
    assert!(denied.unwrap_err().contains("solo lectura"));
    assert_eq!(b.run("read_note", json!({ "path": "a.md" })).unwrap(), "x");
    // Apagarla corta también las sesiones abiertas.
    b.allow(|access| access.enabled = false);
    let denied = b.run("read_note", json!({ "path": "a.md" }));
    assert!(denied.unwrap_err().contains("apagada"));
    Ok(())
}

#[cfg(unix)]
fn link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(to, from)
}

/// Una unión no necesita permisos especiales, a diferencia de un enlace simbólico.
#[cfg(windows)]
fn link(from: &Path, to: &Path) -> io::Result<()> {
    let plain = |path: &Path| path.display().to_string().replace(r"\\?\", "");
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J", &plain(from), &plain(to)])
        .output()?;
    assert!(made.status.success());
    Ok(())
}

#[test]
fn links_lead_nowhere() -> io::Result<()> {
    let mut b = setup()?;
    link(&b.root.join("enlace"), &b.base)?;
    assert!(b.root.join("enlace/fuera.md").exists());
    let path = json!({ "path": "enlace/fuera.md" });
    assert!(b.run("read_note", path).is_err());
    let path = json!({ "path": "enlace/nueva.md" });
    assert!(b.run("create_note", path).is_err());
    assert!(!b.base.join("nueva.md").exists());
    let notes = b.run("list_notes", json!({})).unwrap();
    assert!(!notes.contains("fuera"));
    Ok(())
}

#[test]
fn a_base_answers_with_formulas_and_summaries() {
    let mut b = setup().unwrap();
    for (name, pages) in [("Uno", 100), ("Dos", 250)] {
        let text = format!("---\npaginas: {pages}\n---\n");
        fs::write(b.root.join(format!("{name}.md")), text).unwrap();
    }
    let definition = "filters: paginas > 0\nformulas:\n  doble: paginas * 2\nviews:\n  - type: table\n    \
                      order: [file.name, paginas, formula.doble]\n    summaries:\n      paginas: Sum\n";
    let reply = b
        .run(
            "query_base",
            json!({ "definition": definition, "limit": 1 }),
        )
        .unwrap();
    let reply: Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(reply["rows"].as_array().unwrap().len(), 1);
    // De las dos hojas, aunque la página solo traiga una.
    let sum = &reply["summaries"]["paginas"];
    assert_eq!(sum["value"].to_string().trim_matches('"'), "350", "{reply}");
    let twice = reply["rows"][0]["values"]["formula.doble"].to_string();
    assert!(["200", "500"].contains(&twice.trim_matches('"')), "{reply}");
}

#[test]
fn highlights_are_read_only_from_a_pdf_in_the_vault() {
    let mut b = setup().unwrap();
    fs::write(b.root.join("a.pdf"), crate::highlights::tests::sample()).unwrap();
    fs::write(b.root.join("b.txt"), "x").unwrap();
    let mut ask = |args: Value| b.run("read_highlights", args);
    let first: Value =
        serde_json::from_str(&ask(json!({ "path": "a.pdf", "limit": 3 })).unwrap()).unwrap();
    assert_eq!(first["total"], 4);
    assert_eq!(first["highlights"][0]["text"], "ñandú corre");
    assert_eq!(first["highlights"][2]["kind"], "nota");
    let rest = ask(json!({ "path": "a.pdf", "cursor": first["cursor"] })).unwrap();
    let rest: Value = serde_json::from_str(&rest).unwrap();
    assert_eq!(rest["highlights"].as_array().unwrap().len(), 1);
    assert!(rest["cursor"].is_null());
    for path in ["b.txt", "no.pdf", "../a.pdf", ""] {
        assert!(ask(json!({ "path": path })).is_err(), "{path}");
    }
}

#[test]
fn attachments_are_listed_by_kind_note_and_page() {
    let mut b = setup().unwrap();
    fs::create_dir_all(b.root.join("adjuntos/.oculta")).unwrap();
    fs::create_dir(b.root.join("Notas")).unwrap();
    for (name, days) in [("foto uno.png", 3), ("Grabación.m4a", 1), ("a.pdf", 2)] {
        let path = b.root.join("adjuntos").join(name);
        fs::write(&path, "12345").unwrap();
        let at = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86400);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }
    fs::write(b.root.join("adjuntos/.oculta/x.png"), "x").unwrap();
    fs::write(
        b.root.join("Notas/Hoja.md"),
        "![f](<../adjuntos/foto uno.png>) y [pdf](../adjuntos/a.pdf#page=2) [f](../../fuera.md)",
    )
    .unwrap();
    let mut ask = |args: Value| -> Value {
        serde_json::from_str(&b.run("list_attachments", args).unwrap()).unwrap()
    };
    let names = |v: &Value| -> Vec<String> {
        let all = v["attachments"].as_array().unwrap();
        let name = |a: &Value| a["path"].as_str().unwrap().to_owned();
        all.iter().map(name).collect()
    };
    let first = ask(json!({ "limit": 2 }));
    assert_eq!(names(&first), ["adjuntos/Grabación.m4a", "adjuntos/a.pdf"]);
    assert_eq!(
        (first["total"].as_u64(), first["total_bytes"].as_u64()),
        (Some(3), Some(15))
    );
    let rest = ask(json!({ "limit": 2, "cursor": first["cursor"] }));
    assert_eq!(names(&rest), ["adjuntos/foto uno.png"]);
    assert!(rest["cursor"].is_null());
    assert_eq!(
        names(&ask(json!({ "kind": "audio" }))),
        ["adjuntos/Grabación.m4a"]
    );
    let used = ask(json!({ "note": "Notas/Hoja" }));
    assert_eq!(names(&used), ["adjuntos/a.pdf", "adjuntos/foto uno.png"]);
    assert!(b.run("list_attachments", json!({ "kind": "x" })).is_err());
    assert!(
        b.run("list_attachments", json!({ "note": "../fuera" }))
            .is_err()
    );
}

#[test]
fn imports_only_what_another_app_exported() {
    let mut b = setup().unwrap();
    let vault = b.base.join("Obsidian");
    fs::create_dir_all(vault.join(".obsidian")).unwrap();
    fs::write(vault.join("Idea.md"), "[[Otra]]\n").unwrap();
    let out = b.run("import", json!({ "source": vault })).unwrap();
    let out: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(out["folder"], "Importado de Obsidian");
    assert_eq!(
        (out["notes"].as_u64(), out["failed"].as_u64()),
        (Some(1), Some(0))
    );
    let report = json!({ "path": out["report"] });
    assert!(b.run("read_note", report).unwrap().contains("«Otra»"));
    let changes = b.run("list_changes", json!({})).unwrap();
    assert!(changes.contains("Importado de Obsidian"), "{changes}");
    // Una carpeta cualquiera, una rama sin permiso, lo que la contiene y los datos de la app.
    let loose = b.base.join("Suelta");
    fs::create_dir(&loose).unwrap();
    fs::write(loose.join("a.md"), "x").unwrap();
    let secret = b.base.join("Privada");
    fs::create_dir(secret.join(".obsidian")).unwrap();
    for source in [loose, secret, b.base.clone(), b.session.data.clone()] {
        assert!(b.run("import", json!({ "source": source })).is_err());
    }
    assert!(b.run("import", json!({ "source": "Obsidian" })).is_err());
    assert_eq!(fs::read_dir(&b.root).unwrap().count(), 1);
}

#[test]
fn builds_and_dresses_a_vault() -> io::Result<()> {
    let mut b = setup()?;
    let path = "Proyectos/Web/Plan.md";
    let plan = b.root.join(path);
    b.run("create_folder", json!({ "path": "Proyectos/Web" }))
        .unwrap();
    let note = json!({ "path": "Proyectos/Web/Plan", "content": "hola\n", "icon": "🌱" });
    b.run("create_note", note.clone()).unwrap();
    assert_eq!(fs::read_to_string(&plan)?, "---\nicon: 🌱\n---\nhola\n");
    assert!(b.run("create_note", note).is_err());
    b.run("set_look", json!({ "path": path, "cover": "color-bosque" }))
        .unwrap();
    let cover = |plan: &Path| property(&fs::read_to_string(plan).unwrap(), "cover");
    assert_eq!(cover(&plan).as_deref(), Some("color-bosque"));
    let bad = json!({ "path": path, "icon": "dos 🌱" });
    assert!(b.run("set_look", bad).is_err());
    let bad = json!({ "path": path, "cover": "../x.png" });
    assert!(b.run("set_look", bad).is_err());
    let photo = b.base.join("foto.png");
    fs::write(&photo, PNG)?;
    b.run("add_image", json!({ "source": photo })).unwrap();
    b.run(
        "set_look",
        json!({ "path": path, "cover": "adjuntos/foto.png" }),
    )
    .unwrap();
    assert_eq!(cover(&plan).as_deref(), Some("adjuntos/foto.png"));
    let other = b.session.data.join("settings.json");
    assert!(b.run("add_image", json!({ "source": other })).is_err());
    let moved = b
        .run("move_note", json!({ "from": path, "to": "Archivo/Plan" }))
        .unwrap();
    let listed = b.run("list_notes", json!({ "folder": "Archivo" }));
    assert_eq!(listed.unwrap(), "Archivo/Plan.md 🌱");
    let found = b.run("search_notes", json!({ "query": "HOLÁ" }));
    assert!(found.unwrap().contains("Archivo/Plan.md"));
    b.run("undo_change", json!({ "id": id(&moved) })).unwrap();
    assert!(plan.is_file());
    Ok(())
}

#[test]
fn never_overwrites_what_a_person_wrote() -> io::Result<()> {
    let mut b = setup()?;
    let path = b.root.join("a.md");
    fs::write(&path, "uno\r\n\r\ndos\r\n\r\ntres\r\n")?;
    let replace = json!({ "path": "a.md", "content": "uno\n\ndos\n\ntres IA\n" });
    assert!(b.run("replace_note", replace.clone()).is_err());
    b.run("read_note", json!({ "path": "a.md" })).unwrap();
    fs::write(&path, "uno mío\r\n\r\ndos\r\n\r\ntres\r\n")?;
    let done = b.run("replace_note", replace).unwrap();
    assert!(done.contains("Se unió"));
    let both = "uno mío\r\n\r\ndos\r\n\r\ntres IA\r\n";
    assert_eq!(fs::read_to_string(&path)?, both);
    let edit = |old: &str, new: &str| json!({ "path": "a.md", "old": old, "new": new });
    let edited = b.run("edit_note", edit("dos\n", "dos IA\n")).unwrap();
    let twice = b.run("edit_note", edit("IA", ""));
    assert!(twice.unwrap_err().contains("2 veces"));
    b.run("edit_note", edit("", "fin\n")).unwrap();
    b.run("undo_change", json!({ "id": id(&edited) })).unwrap();
    assert_eq!(fs::read_to_string(&path)?, format!("{both}fin\r\n"));
    Ok(())
}

#[test]
fn images_come_only_from_where_they_may() -> io::Result<()> {
    let mut b = setup()?;
    let (base, root) = (b.base.clone(), b.root.clone());
    let mut add = |path: &Path| b.run("add_image", json!({ "source": path }));
    let secret = base.join("Privada/foto.png");
    fs::write(&secret, PNG)?;
    assert!(add(&secret).unwrap_err().contains("permiso"));
    // Ni con otro nombre ni a través de un enlace.
    let disguised = base.join("clave.png");
    fs::write(&disguised, "contraseña")?;
    assert!(add(&disguised).unwrap_err().contains("no es una imagen"));
    let door = base.join("puerta");
    link(&door, &base.join("Privada"))?;
    assert!(add(&door.join("foto.png")).unwrap_err().contains("permiso"));
    #[cfg(windows)]
    for path in [
        r"\\equipo\c\a.png",
        r"\\?\UNC\equipo\c\a.png",
        r"\\?\GLOBALROOT\Device\Mup\equipo\c\a.png",
        r"\\.\UNC\equipo\c\a.png",
        "//equipo/c/a.png",
    ] {
        assert!(
            add(Path::new(path)).unwrap_err().contains("de este equipo"),
            "{path}"
        );
    }
    assert!(!root.join("adjuntos").exists());
    Ok(())
}

#[test]
fn undoing_does_not_follow_new_links() -> io::Result<()> {
    let mut b = setup()?;
    let away = b.base.join("lejos");
    fs::create_dir(&away)?;
    b.run(
        "create_note",
        json!({ "path": "sub/a.md", "content": "uno" }),
    )
    .unwrap();
    let edited = b
        .run(
            "edit_note",
            json!({ "path": "sub/a.md", "old": "uno", "new": "dos" }),
        )
        .unwrap();
    let moved = b
        .run("move_note", json!({ "from": "sub/a.md", "to": "b.md" }))
        .unwrap();
    // La carpeta se cambia por un enlace a otra con una nota igual.
    fs::remove_dir(b.root.join("sub"))?;
    link(&b.root.join("sub"), &away)?;
    assert!(b.run("undo_change", json!({ "id": id(&moved) })).is_err());
    assert!(b.root.join("b.md").exists() && !away.join("a.md").exists());
    fs::write(away.join("a.md"), "dos")?;
    assert!(b.run("undo_change", json!({ "id": id(&edited) })).is_err());
    assert_eq!(fs::read_to_string(away.join("a.md"))?, "dos");
    // Tampoco al recuperar una nota borrada.
    let mut gone = Change::new(&b.root, "sub/c.md", Action::Delete, "prueba");
    gone.before = Some("tres".into());
    let (gone, ()) = gone.run(&b.session.data, |_| Ok(()))?;
    assert!(b.run("undo_change", json!({ "id": gone })).is_err());
    let mut bad = Change::new(&b.root, "../c.md", Action::Delete, "prueba");
    bad.before = Some("tres".into());
    let (bad, ()) = bad.run(&b.session.data, |_| Ok(()))?;
    assert!(b.run("undo_change", json!({ "id": bad })).is_err());
    assert!(!away.join("c.md").exists() && !b.base.join("c.md").exists());
    Ok(())
}

/// Una memoria pequeña: el índice enlaza con Ana y con Web; Web enlaza con Ana y con Precios.
fn memory(bench: &Bench) -> io::Result<()> {
    fs::create_dir(bench.root.join("Personas"))?;
    fs::create_dir(bench.root.join("Proyectos"))?;
    fs::write(
        bench.root.join("Índice.md"),
        "Empieza aquí.\n\n- [[Ana]]\n- [[Web]]\n- [[Falta]]\n",
    )?;
    fs::write(
        bench.root.join("Personas/Ana.md"),
        "---\nresumen: Diseñadora; prefiere reuniones cortas\n---\nTrabaja en [[Web]].\n",
    )?;
    fs::write(
        bench.root.join("Proyectos/Web.md"),
        "La web nueva, con [[Ana]].\n\nCostes en [[Precios]].\n",
    )?;
    fs::write(bench.root.join("Precios.md"), "Tarifas de 2026.\n")?;
    fs::write(bench.root.join("Suelta.md"), "Nadie me enlaza.\n")?;
    Ok(())
}

#[test]
fn note_links_lists_outgoing_missing_and_incoming_links() -> io::Result<()> {
    let mut bench = setup()?;
    memory(&bench)?;
    let text = bench
        .run("note_links", json!({ "path": "Proyectos/Web.md" }))
        .unwrap();
    assert!(text.contains("- Personas/Ana"), "{text}");
    assert!(text.contains("- Precios"), "{text}");
    // Entran desde el índice y desde Ana, con la frase donde se nombra.
    assert!(text.contains("- Índice: Web"), "{text}");
    assert!(text.contains("- Personas/Ana: Trabaja en Web."), "{text}");
    let index = bench
        .run("note_links", json!({ "path": "Índice.md" }))
        .unwrap();
    assert!(index.contains("Falta (no existe"), "{index}");
    let alone = bench
        .run("note_links", json!({ "path": "Suelta.md" }))
        .unwrap();
    assert!(alone.contains("huérfana"), "{alone}");
    assert!(bench.run("note_links", json!({ "path": "No.md" })).is_err());
    Ok(())
}

#[test]
fn related_notes_reach_two_steps_with_a_summary() -> io::Result<()> {
    let mut bench = setup()?;
    memory(&bench)?;
    let text = bench
        .run("related_notes", json!({ "path": "Precios.md" }))
        .unwrap();
    let (near, far) = text.split_once("A dos pasos").expect(&text);
    assert!(
        near.contains("- Proyectos/Web — La web nueva, con Ana."),
        "{text}"
    );
    // Ana e Índice están a dos pasos, por Web; Ana trae su resumen.
    assert!(
        far.contains("- Personas/Ana (por Web) — Diseñadora; prefiere reuniones cortas"),
        "{text}"
    );
    assert!(far.contains("- Índice (por Web)"), "{text}");
    let only = bench
        .run(
            "related_notes",
            json!({ "path": "Precios.md", "depth": "1" }),
        )
        .unwrap();
    assert!(!only.contains("A dos pasos"), "{only}");
    let alone = bench
        .run("related_notes", json!({ "path": "Suelta.md" }))
        .unwrap();
    assert!(alone.contains("no tiene enlaces"), "{alone}");
    Ok(())
}

#[test]
fn read_notes_reads_several_at_once() -> io::Result<()> {
    let mut bench = setup()?;
    memory(&bench)?;
    let text = bench
        .run(
            "read_notes",
            json!({ "paths": ["Precios.md", "No.md", "Suelta.md"] }),
        )
        .unwrap();
    assert!(
        text.contains("===== Precios.md\nTarifas de 2026."),
        "{text}"
    );
    assert!(
        text.contains("===== No.md\n(No existe esa hoja.)"),
        "{text}"
    );
    assert!(text.contains("===== Suelta.md\nNadie me enlaza."), "{text}");
    let many: Vec<String> = (0..11).map(|n| format!("{n}.md")).collect();
    assert!(bench.run("read_notes", json!({ "paths": many })).is_err());
    // Fuera de la bóveda no se lee nada.
    assert!(
        bench
            .run("read_notes", json!({ "paths": ["../fuera.md"] }))
            .is_err()
    );
    Ok(())
}

#[test]
fn link_notes_adds_one_related_link_and_never_twice() -> io::Result<()> {
    let mut bench = setup()?;
    memory(&bench)?;
    let first = bench
        .run(
            "link_notes",
            json!({ "from": "Suelta.md", "to": "Personas/Ana.md", "why": "la conocí ahí" }),
        )
        .unwrap();
    assert!(first.contains("Cambio"), "{first}");
    let text = fs::read_to_string(bench.root.join("Suelta.md"))?;
    assert_eq!(
        text,
        "Nadie me enlaza.\n\n## Relacionado\n\n- [[Ana]]: la conocí ahí\n"
    );
    bench
        .run(
            "link_notes",
            json!({ "from": "Suelta.md", "to": "Precios.md" }),
        )
        .unwrap();
    let text = fs::read_to_string(bench.root.join("Suelta.md"))?;
    assert!(
        text.ends_with("- [[Ana]]: la conocí ahí\n- [[Precios]]\n"),
        "{text}"
    );
    let again = bench
        .run(
            "link_notes",
            json!({ "from": "Suelta.md", "to": "Precios.md" }),
        )
        .unwrap();
    assert!(again.contains("ya enlaza"), "{again}");
    // Ahora Ana sabe que Suelta la enlaza.
    let back = bench
        .run("note_links", json!({ "path": "Personas/Ana.md" }))
        .unwrap();
    assert!(back.contains("- Suelta: Ana: la conocí ahí"), "{back}");
    assert!(
        bench
            .run(
                "link_notes",
                json!({ "from": "Suelta.md", "to": "Suelta.md" })
            )
            .is_err()
    );
    Ok(())
}

#[test]
fn related_section_keeps_what_follows() {
    let text = "Hola\n\n## Relacionado\n\n- [[A]]\n\n## Otra\n\nfin\n";
    assert_eq!(
        graph::add_related(text, "- [[B]]"),
        "Hola\n\n## Relacionado\n\n- [[A]]\n- [[B]]\n\n## Otra\n\nfin\n"
    );
}

#[test]
fn comments_mark_text_list_and_resolve() -> io::Result<()> {
    let mut bench = setup()?;
    fs::write(bench.root.join("Plan.md"), "Lanzamos en marzo.\n")?;
    let added = bench
        .run(
            "add_comment",
            json!({ "path": "Plan.md", "quote": "en marzo", "text": "¿No era abril?" }),
        )
        .unwrap();
    assert!(added.ends_with("Comentario 1."), "{added}");
    let text = fs::read_to_string(bench.root.join("Plan.md"))?;
    assert!(text.starts_with("Lanzamos <mark data-comment=\"1\">en marzo</mark>."));
    let list = bench
        .run("list_comments", json!({ "path": "Plan.md" }))
        .unwrap();
    assert!(list.contains("1. IA · "), "{list}");
    assert!(list.contains("sobre «en marzo»: ¿No era abril?"), "{list}");
    let replied = bench
        .run(
            "add_comment",
            json!({ "path": "Plan.md", "reply_to": "1", "text": "Era marzo" }),
        )
        .unwrap();
    assert!(replied.ends_with("Comentario 2."), "{replied}");
    let list = bench
        .run("list_comments", json!({ "path": "Plan.md" }))
        .unwrap();
    assert!(list.contains("2. IA · "), "{list}");
    assert!(list.contains("en respuesta a 1: Era marzo"), "{list}");
    bench
        .run("resolve_comment", json!({ "path": "Plan.md", "id": "1" }))
        .unwrap();
    let list = bench
        .run("list_comments", json!({ "path": "Plan.md" }))
        .unwrap();
    assert_eq!(list, "Todos los comentarios están resueltos.");
    assert!(
        bench
            .run("resolve_comment", json!({ "path": "Plan.md", "id": "1" }))
            .is_err()
    );
    assert!(
        bench
            .run(
                "add_comment",
                json!({ "path": "Plan.md", "quote": "no está", "text": "x" })
            )
            .is_err()
    );
    Ok(())
}

const TIENDA: &str = "CREATE TABLE clientes (\n    id int PRIMARY KEY,\n    nombre text\n);\n\nCREATE TABLE pedidos (\n    id int PRIMARY KEY,\n    cliente_id int REFERENCES clientes(id)\n);\n";

#[test]
fn reads_the_schema_of_a_sql_file() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(b.root.join("tienda.sql"), TIENDA)?;
    let text = b
        .run("read_schema", json!({ "path": "tienda.sql" }))
        .unwrap();
    let schema: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(schema["tables"][0]["name"], "clientes");
    assert_eq!(schema["tables"][0]["columns"][0]["name"], "id");
    assert_eq!(schema["tables"][0]["columns"][0]["type"], "int");
    assert_eq!(schema["tables"][0]["columns"][0]["primary"], true);
    assert_eq!(schema["tables"][0]["columns"][1]["nullable"], true);
    assert_eq!(schema["relations"][0]["from"], "pedidos.cliente_id");
    assert_eq!(schema["relations"][0]["to"], "clientes.id");
    assert!(b.run("read_schema", json!({ "path": "nota.md" })).is_err());
    Ok(())
}

#[test]
fn edit_schema_is_all_or_nothing() -> io::Result<()> {
    let mut b = setup()?;
    let path = b.root.join("tienda.sql");
    fs::write(&path, TIENDA)?;
    let edits = json!([
        { "op": "add_table", "name": "productos" },
        { "op": "drop_column", "table": "nadie", "name": "x" },
    ]);
    let failed = b.run(
        "edit_schema",
        json!({ "path": "tienda.sql", "edits": edits }),
    );
    assert!(failed.unwrap_err().contains("nadie"));
    assert_eq!(fs::read_to_string(&path)?, TIENDA);
    let edits = json!([
        { "op": "add_table", "name": "productos" },
        { "op": "add_column", "table": "productos",
          "column": { "name": "precio", "type": "decimal(10,2)" } },
    ]);
    let done = b
        .run(
            "edit_schema",
            json!({ "path": "tienda.sql", "edits": edits }),
        )
        .unwrap();
    assert!(done.contains("Cambio "), "{done}");
    let text = fs::read_to_string(&path)?;
    assert!(text.contains("CREATE TABLE productos"), "{text}");
    assert!(text.contains("precio decimal(10,2)"), "{text}");
    assert!(text.starts_with(TIENDA));
    Ok(())
}

#[test]
fn sql_files_are_listed_and_editable() -> io::Result<()> {
    let mut b = setup()?;
    b.run(
        "create_note",
        json!({ "path": "bd/tienda.sql", "content": TIENDA }),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(b.root.join("bd/tienda.sql"))?, TIENDA);
    let listed = b.run("list_notes", json!({ "folder": "bd" })).unwrap();
    assert_eq!(listed, "bd/tienda.sql");
    let read = b
        .run("read_note", json!({ "path": "bd/tienda.sql" }))
        .unwrap();
    assert_eq!(read, TIENDA);
    b.run(
        "edit_note",
        json!({ "path": "bd/tienda.sql", "old": "nombre text", "new": "nombre varchar(80)" }),
    )
    .unwrap();
    let new = TIENDA.replace("nombre text", "nombre varchar(80)");
    b.run("read_note", json!({ "path": "bd/tienda.sql" }))
        .unwrap();
    b.run(
        "replace_note",
        json!({ "path": "bd/tienda.sql", "content": format!("{new}-- fin\n") }),
    )
    .unwrap();
    let text = fs::read_to_string(b.root.join("bd/tienda.sql"))?;
    assert_eq!(text, format!("{new}-- fin\n"));
    assert!(!b.root.join("bd/tienda.sql.md").exists());
    Ok(())
}

#[test]
fn undo_reverts_a_schema_edit() -> io::Result<()> {
    let mut b = setup()?;
    let path = b.root.join("tienda.sql");
    fs::write(&path, TIENDA)?;
    let edits = json!([{ "op": "rename_table", "from": "clientes", "to": "compradores" }]);
    let done = b
        .run(
            "edit_schema",
            json!({ "path": "tienda.sql", "edits": edits }),
        )
        .unwrap();
    assert!(fs::read_to_string(&path)?.contains("compradores"));
    b.run("undo_change", json!({ "id": id(&done) })).unwrap();
    assert_eq!(fs::read_to_string(&path)?, TIENDA);
    Ok(())
}

#[test]
fn edits_field_is_an_array_of_objects() {
    let tools = tools::all();
    let edit = tools.iter().find(|t| t["name"] == "edit_schema").unwrap();
    let edits = &edit["inputSchema"]["properties"]["edits"];
    assert_eq!(edits["type"], "array");
    assert_eq!(edits["items"]["type"], "object");
    let read = tools.iter().find(|t| t["name"] == "read_schema").unwrap();
    assert_eq!(read["annotations"]["readOnlyHint"], true);
}

#[test]
fn creates_and_reads_a_canvas() -> io::Result<()> {
    let mut b = setup()?;
    let made = b
        .run(
            "create_canvas",
            json!({
                "path": "Ideas/Lluvia",
                "items": [
                    { "id": "a", "type": "Nota", "text": "Idea", "x": 0, "y": 0 },
                    { "id": "b", "type": "Óvalo", "text": "Meta" },
                ],
                "links": [{ "from": "a", "to": "b" }],
            }),
        )
        .unwrap();
    assert!(made.contains("Ideas/Lluvia.ycanvas"), "{made}");
    let file = fs::read_to_string(b.root.join("Ideas").join("Lluvia.ycanvas"))?;
    let doc: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(doc["version"], 1);
    assert_eq!(doc["objects"].as_object().unwrap().len(), 3);
    let read = b
        .run("read_canvas", json!({ "path": "Ideas/Lluvia" }))
        .unwrap();
    assert!(read.contains("Nota") && read.contains("Idea") && read.contains("Meta"));
    assert!(read.contains('→'), "{read}");
    let listed = b.run("list_notes", json!({})).unwrap();
    assert!(
        listed.contains("Ideas/Lluvia.ycanvas (tablero)"),
        "{listed}"
    );
    Ok(())
}

#[test]
fn canvas_cards_lead_to_notes_files_and_webs() -> io::Result<()> {
    let mut b = setup()?;
    fs::create_dir_all(b.root.join("Ñu"))?;
    fs::write(b.root.join("Ñu/Año.md"), "")?;
    fs::write(b.root.join("guía.pdf"), "%PDF-1.4")?;
    b.run(
        "create_canvas",
        json!({
            "path": "Mapa",
            "items": [
                { "id": "n", "type": "note", "path": "Ñu/Año" },
                { "id": "f", "type": "file", "path": "guía.pdf", "text": "La guía" },
                { "id": "w", "type": "link", "url": "https://jsoncanvas.org" },
            ],
            "links": [{ "from": "n", "to": "f" }],
        }),
    )
    .unwrap();
    let doc: Value = serde_json::from_str(&fs::read_to_string(b.root.join("Mapa.ycanvas"))?)?;
    let objects: Vec<&Value> = doc["objects"].as_object().unwrap().values().collect();
    assert!(
        objects
            .iter()
            .any(|o| o["file"] == "Ñu/Año.md" && o["text"] == "Año")
    );
    assert!(
        objects
            .iter()
            .any(|o| o["file"] == "guía.pdf" && o["text"] == "La guía")
    );
    assert!(objects.iter().any(|o| o["url"] == "https://jsoncanvas.org"));
    let read = b.run("read_canvas", json!({ "path": "Mapa" })).unwrap();
    assert!(
        read.contains("Tarjeta de hoja") && read.contains("Ñu/Año.md"),
        "{read}"
    );
    assert!(
        read.contains("Tarjeta de archivo") && read.contains("Tarjeta web"),
        "{read}"
    );
    // En JSON Canvas son tarjetas file y link.
    b.run(
        "create_canvas",
        json!({ "path": "Mapa.canvas", "items": [
            { "type": "note", "path": "Ñu/Año.md" },
            { "type": "link", "url": "https://a.b" },
        ] }),
    )
    .unwrap();
    let canvas: Value = serde_json::from_str(&fs::read_to_string(b.root.join("Mapa.canvas"))?)?;
    assert_eq!(canvas["nodes"][0]["type"], "file");
    assert_eq!(canvas["nodes"][0]["file"], "Ñu/Año.md");
    assert!(canvas["nodes"][0]["color"].is_null());
    assert_eq!(canvas["nodes"][1]["type"], "link");
    // Lo que no existe o no es una web no entra, y no se crea nada.
    for bad in [
        json!({ "type": "note", "path": "Nadie" }),
        json!({ "type": "note", "path": "guía.pdf" }),
        json!({ "type": "file", "path": "../fuera.pdf" }),
        json!({ "type": "link", "url": "javascript:alert(1)" }),
        json!({ "type": "file" }),
    ] {
        assert!(
            b.run(
                "create_canvas",
                json!({ "path": "Malo", "items": [bad.clone()] })
            )
            .is_err(),
            "{bad}"
        );
    }
    assert!(!b.root.join("Malo.ycanvas").exists());
    Ok(())
}

#[test]
fn json_canvas_boards_are_created_and_read() -> io::Result<()> {
    let mut b = setup()?;
    let made = b
        .run(
            "create_canvas",
            json!({
                "path": "Mapas/Año.canvas",
                "items": [
                    { "id": "a", "type": "Nota", "text": "Idea ñ", "x": 0, "y": 0 },
                    { "id": "b", "type": "Rombo", "text": "Meta", "fill": "#44cf6e" },
                ],
                "links": [{ "from": "a", "to": "b" }],
            }),
        )
        .unwrap();
    assert!(made.contains("Mapas/Año.canvas"), "{made}");
    let doc: Value = serde_json::from_str(&fs::read_to_string(b.root.join("Mapas/Año.canvas"))?)?;
    assert_eq!(doc["nodes"][0]["type"], "text");
    assert_eq!(doc["nodes"][0]["color"], "3");
    assert_eq!(doc["nodes"][1]["color"], "4");
    assert_eq!(doc["edges"].as_array().unwrap().len(), 1);
    assert!(
        b.run("create_canvas", json!({ "path": "Mapas/Año.canvas" }))
            .is_err()
    );

    fs::write(
        b.root.join("Obsidian.canvas"),
        r#"{"nodes":[{"id":"n","type":"file","file":"Ideas.md","x":0,"y":0,"width":200,"height":100},{"id":"v","type":"vídeo","x":0,"y":0}],"edges":[]}"#,
    )?;
    let read = b
        .run("read_canvas", json!({ "path": "Obsidian.canvas" }))
        .unwrap();
    assert!(
        read.contains("Ideas.md") && read.contains("1 elemento"),
        "{read}"
    );
    let listed = b.run("list_notes", json!({})).unwrap();
    assert!(listed.contains("Obsidian.canvas (tablero)"), "{listed}");
    Ok(())
}

#[test]
fn a_canvas_is_never_overwritten_and_rejects_bad_input() -> io::Result<()> {
    let mut b = setup()?;
    b.run("create_canvas", json!({ "path": "Vacio.ycanvas" }))
        .unwrap();
    assert!(
        b.run("create_canvas", json!({ "path": "Vacio" }))
            .unwrap_err()
            .contains("Ya existe")
    );
    assert!(
        b.run(
            "create_canvas",
            json!({ "path": "Malo", "items": [{ "type": "Dragón" }] })
        )
        .is_err()
    );
    assert!(
        b.run(
            "create_canvas",
            json!({ "path": "Malo", "items": [{ "id": "a" }], "links": [{ "from": "a", "to": "z" }] })
        )
        .is_err()
    );
    assert!(!b.root.join("Malo.ycanvas").exists());
    assert!(
        b.run("create_canvas", json!({ "path": "../fuera" }))
            .is_err()
    );
    Ok(())
}

#[test]
fn read_canvas_survives_non_ascii_ids() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(
        b.root.join("Raro.ycanvas"),
        r#"{"version":1,"objects":{"ñññññññññ":{"type":"Nota","text":"x"},"é":{"type":"Flecha","start":"ááááááááá","end":"ö"}}}"#,
    )?;
    let read = b.run("read_canvas", json!({ "path": "Raro" })).unwrap();
    assert!(read.contains("Nota"), "{read}");
    Ok(())
}

#[test]
fn the_daily_note_is_created_with_its_template_and_grows() -> io::Result<()> {
    let mut b = setup()?;
    fs::create_dir(b.root.join("Plantillas"))?;
    fs::write(
        b.root.join("Plantillas/Día.md"),
        "# {{titulo}}\n\n## Tareas\n",
    )?;
    storage::revise(&b.session.data, crate::journal::DAILY_TEMPLATE, |_| {
        json!("día")
    })?;
    let read = b
        .run(
            "daily_note",
            json!({ "date": "2026-12-17", "create": false }),
        )
        .unwrap();
    assert!(read.contains("\"exists\":false"));
    assert!(!b.root.join("Diario").exists());
    let made = b
        .run("daily_note", json!({ "date": "2026-12-17" }))
        .unwrap();
    let made: Value = serde_json::from_str(&made)?;
    assert_eq!(made["path"], "Diario/2026-12-17.md");
    assert_eq!(made["created"], true);
    assert_eq!(made["content"], "# 2026-12-17\n\n## Tareas\n");
    b.run(
        "daily_note",
        json!({ "date": "2026-12-17", "append": "- revisar", "under": "Tareas" }),
    )
    .unwrap();
    b.run(
        "daily_note",
        json!({ "date": "2026-12-17", "append": "Fin." }),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(b.root.join("Diario/2026-12-17.md"))?,
        "# 2026-12-17\n\n## Tareas\n\n- revisar\n\nFin.\n"
    );
    assert!(b.run("daily_note", json!({ "date": "17/12" })).is_err());
    Ok(())
}

#[test]
fn notes_can_start_from_a_template_or_be_unique() -> io::Result<()> {
    let mut b = setup()?;
    fs::create_dir(b.root.join("Plantillas"))?;
    fs::write(
        b.root.join("Plantillas/Reunión.md"),
        "# {{titulo}}\n\nAsisten:",
    )?;
    let list = b.run("list_templates", json!({})).unwrap();
    assert!(list.contains("\"name\":\"Reunión\""));
    b.run(
        "create_note",
        json!({ "path": "Equipo/Lunes", "template": "reunión", "content": "Ana" }),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(b.root.join("Equipo/Lunes.md"))?,
        "# Lunes\n\nAsisten:\n\nAna"
    );
    assert!(
        b.run("create_note", json!({ "path": "x", "template": "Otra" }))
            .is_err()
    );
    let made = b
        .run("create_note", json!({ "unique": true, "content": "idea" }))
        .unwrap();
    let name = made
        .split('«')
        .nth(1)
        .unwrap()
        .split('»')
        .next()
        .unwrap()
        .to_owned();
    assert_eq!(name.len(), "202612170905.md".len());
    assert_eq!(fs::read_to_string(b.root.join(&name))?, "idea");
    assert!(
        b.run("create_note", json!({ "unique": true, "path": "a" }))
            .is_err()
    );
    assert!(b.run("create_note", json!({})).is_err());
    Ok(())
}

#[test]
fn outlines_sections_random_notes_and_bookmarks() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(
        b.root.join("Larga.md"),
        "---\nicon: 📘\n---\n# Inicio\n\nuno\n\n## Ñandú\n\ndos\n\n# Final\n",
    )?;
    let outline: Value =
        serde_json::from_str(&b.run("read_outline", json!({ "path": "Larga" })).unwrap())?;
    assert_eq!(
        outline["headings"][1],
        json!({ "level": 2, "line": 8, "title": "Ñandú" })
    );
    let part = b
        .run("read_note", json!({ "path": "Larga", "section": "ñandu" }))
        .unwrap();
    assert_eq!(part, "## Ñandú\n\ndos");
    let random: Value = serde_json::from_str(&b.run("random_note", json!({})).unwrap())?;
    assert_eq!(random["path"], "Larga.md");
    b.run(
        "add_bookmark",
        json!({ "path": "Larga", "heading": "Final" }),
    )
    .unwrap();
    b.run("add_bookmark", json!({ "query": "receta" })).unwrap();
    assert!(
        b.run("add_bookmark", json!({ "path": "Larga", "heading": "No" }))
            .is_err()
    );
    assert!(
        b.run("add_bookmark", json!({ "heading": "Final" }))
            .is_err()
    );
    let marks = b.run("list_bookmarks", json!({})).unwrap();
    assert!(marks.contains("Larga › Final") && marks.contains("Buscar «receta»"));
    Ok(())
}

#[test]
fn footnotes_take_the_next_number_and_undo_at_once() -> io::Result<()> {
    let mut b = setup()?;
    let note = b.root.join("Año ñandú.md");
    fs::write(&note, "El ñandú corre[^1]. Otro ñandú.\n\n[^1]: Mucho.\n")?;
    let added = b
        .run(
            "add_footnote",
            json!({ "path": "Año ñandú", "after": "El ñandú", "text": "Un ave." }),
        )
        .unwrap();
    assert!(added.contains("[^2]"), "{added}");
    assert_eq!(
        fs::read_to_string(&note)?,
        "El ñandú[^2] corre[^1]. Otro ñandú.\n\n[^1]: Mucho.\n[^2]: Un ave.\n"
    );
    let twice = json!({ "path": "Año ñandú", "after": "ñandú", "text": "x" });
    assert!(b.run("add_footnote", twice).unwrap_err().contains("veces"));
    let missing = json!({ "path": "Año ñandú", "after": "avestruz", "text": "x" });
    assert!(b.run("add_footnote", missing).is_err());
    let empty = json!({ "path": "Año ñandú", "after": "corre", "text": " " });
    assert!(b.run("add_footnote", empty).is_err());
    b.run("undo_change", json!({ "id": id(&added) })).unwrap();
    assert_eq!(
        fs::read_to_string(&note)?,
        "El ñandú corre[^1]. Otro ñandú.\n\n[^1]: Mucho.\n"
    );
    Ok(())
}

#[test]
fn block_ref_names_a_block_once_and_read_note_reads_it() -> io::Result<()> {
    let mut b = setup()?;
    let note = b.root.join("Año ñandú.md");
    fs::write(
        &note,
        "# Ideas\n\nUna idea suelta.\n\n- El ñandú corre ^nandu\n  - rápido\n",
    )?;
    let made = b
        .run(
            "block_ref",
            json!({ "path": "Año ñandú", "text": "idea suelta" }),
        )
        .unwrap();
    let name = made
        .split("#^")
        .nth(1)
        .and_then(|rest| rest.split("]]").next())
        .unwrap()
        .to_owned();
    assert!(made.contains(&format!("[[Año ñandú#^{name}]]")), "{made}");
    assert!(fs::read_to_string(&note)?.contains(&format!("Una idea suelta. ^{name}\n")));
    // Un bloque con nombre se devuelve tal cual, sin tocar la nota.
    let again = b
        .run(
            "block_ref",
            json!({ "path": "Año ñandú", "text": "ñandú corre" }),
        )
        .unwrap();
    assert!(again.contains("[[Año ñandú#^nandu]]"), "{again}");
    let read = b
        .run(
            "read_note",
            json!({ "path": "Año ñandú", "block": "^nandu" }),
        )
        .unwrap();
    assert_eq!(read, "- El ñandú corre\n  - rápido");
    let by_id = b
        .run("read_note", json!({ "path": "Año ñandú", "block": name }))
        .unwrap();
    assert_eq!(by_id, "Una idea suelta.");
    assert!(
        b.run(
            "read_note",
            json!({ "path": "Año ñandú", "block": "^nada" })
        )
        .unwrap_err()
        .contains("^nada")
    );
    assert!(
        b.run("block_ref", json!({ "path": "Año ñandú", "text": "Ideas" }))
            .is_err(),
        "un título no es un bloque"
    );
    assert!(
        b.run(
            "block_ref",
            json!({ "path": "Año ñandú", "text": "avestruz" })
        )
        .is_err()
    );
    b.run("undo_change", json!({ "id": id(&made) })).unwrap();
    assert!(!fs::read_to_string(&note)?.contains(&name));
    Ok(())
}

#[test]
fn bases_query_paginate_and_create_without_overwriting() -> io::Result<()> {
    let mut b = setup()?;
    let books = b.root.join("Libros");
    fs::create_dir(&books)?;
    fs::write(books.join("Año ñandú.md"), "---\npaginas: 320\n---\n")?;
    fs::write(books.join("B.md"), "---\npaginas: 120\n---\n")?;
    fs::write(books.join("C.md"), "---\npaginas: 900\n---\n")?;
    let yaml = "filters: file.inFolder(\"Libros\")\nviews:\n  - type: table\n    name: Todas\n    order: [file.name, paginas]\n    sort:\n      - property: paginas\n        direction: DESC\n";
    let made = b
        .run(
            "create_base",
            json!({ "path": "Vistas/Lecturas", "definition": yaml }),
        )
        .unwrap();
    assert!(
        made.contains("Vistas/Lecturas.base") && made.contains("Cambio"),
        "{made}"
    );
    let again = json!({ "path": "Vistas/Lecturas", "definition": yaml });
    assert!(
        b.run("create_base", again)
            .unwrap_err()
            .contains("Ya existe")
    );

    let page: Value = serde_json::from_str(
        &b.run(
            "query_base",
            json!({ "path": "Vistas/Lecturas", "limit": 2 }),
        )
        .unwrap(),
    )?;
    assert_eq!(page["total"], 3);
    assert_eq!(page["view"], "Todas");
    assert_eq!(page["rows"].as_array().unwrap().len(), 2);
    assert_eq!(page["rows"][0]["values"]["file.name"], "C");
    assert_eq!(page["rows"][1]["path"], "Libros/Año ñandú.md");
    assert_eq!(page["columns"][1]["key"], "paginas");
    assert_eq!(page["next_cursor"], "2");
    let rest: Value = serde_json::from_str(
        &b.run(
            "query_base",
            json!({ "path": "Vistas/Lecturas.base", "limit": 2, "cursor": "2" }),
        )
        .unwrap(),
    )?;
    assert_eq!(rest["rows"].as_array().unwrap().len(), 1);
    assert!(rest.get("next_cursor").is_none());

    let inline: Value = serde_json::from_str(
        &b.run(
            "query_base",
            json!({ "definition": "views: [{type: table}]" }),
        )
        .unwrap(),
    )?;
    assert!(inline["total"].as_u64().unwrap() >= 3);
    assert!(b.run("query_base", json!({})).is_err());
    // Control negativo: una expresión rota no da filas, da el error.
    let broken = json!({ "definition": "filters: 'paginas >'\nviews: [{type: table}]" });
    assert!(
        b.run("query_base", broken)
            .unwrap_err()
            .contains("posición")
    );

    let object = json!({
        "path": "Vistas/Objeto",
        "definition": { "views": [{ "type": "table", "name": "Ñu", "order": ["file.name"] }] }
    });
    b.run("create_base", object).unwrap();
    let written = fs::read_to_string(b.root.join("Vistas/Objeto.base"))?;
    assert!(
        crate::bases::Base::parse(&written)
            .unwrap()
            .view(Some("Ñu"))
            .is_some()
    );

    b.run("undo_change", json!({ "id": id(&made) })).unwrap();
    assert!(!b.root.join("Vistas/Lecturas.base").exists());
    Ok(())
}

#[test]
fn tags_list_search_change_and_rename_at_once() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(b.root.join("Japón.md"), "Templos #viaje/japón y #idea\n")?;
    fs::write(
        b.root.join("Lista.md"),
        "---\ntags: [viaje]\n---\nPendiente\n",
    )?;
    fs::write(b.root.join("Otra.md"), "Sin etiquetas, `#código`\n")?;
    let listed: Value = serde_json::from_str(&b.run("list_tags", json!({})).unwrap())?;
    let viaje = listed["tags"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["tag"] == "viaje")
        .unwrap();
    assert_eq!(viaje["notes"], 2);
    assert_eq!(viaje["children"][0]["tag"], "viaje/japón");
    let only: Value = serde_json::from_str(
        &b.run("list_tags", json!({ "prefix": "#viaje/japón" }))
            .unwrap(),
    )?;
    assert_eq!(only["tags"][0]["notes"], 1);
    let found = b.run("search_notes", json!({ "tag": "viaje" })).unwrap();
    assert!(found.contains("Japón.md") && found.contains("Lista.md") && !found.contains("Otra"));
    assert!(b.run("search_notes", json!({ "tag": "mal tag" })).is_err());

    b.run(
        "tag_note",
        json!({ "path": "Otra", "add": "nueva, #ñu", "remove": [] }),
    )
    .unwrap();
    let otra = fs::read_to_string(b.root.join("Otra.md"))?;
    assert!(otra.starts_with("---\ntags: [nueva, ñu]\n---\n"), "{otra}");
    assert!(b.run("tag_note", json!({ "path": "Otra" })).is_err());

    let renamed = b
        .run("rename_tag", json!({ "from": "#viaje", "to": "viajes" }))
        .unwrap();
    assert!(renamed.contains("2 hojas"), "{renamed}");
    assert_eq!(
        fs::read_to_string(b.root.join("Japón.md"))?,
        "Templos #viajes/japón y #idea\n"
    );
    assert!(fs::read_to_string(b.root.join("Lista.md"))?.contains("tags: [viajes]"));
    assert!(
        b.run("rename_tag", json!({ "from": "nada", "to": "x" }))
            .is_err()
    );
    let undone = b.run("undo_change", json!({ "id": id(&renamed) })).unwrap();
    assert!(undone.contains("2 cambios"), "{undone}");
    assert_eq!(
        fs::read_to_string(b.root.join("Japón.md"))?,
        "Templos #viaje/japón y #idea\n"
    );
    assert!(fs::read_to_string(b.root.join("Lista.md"))?.contains("tags: [viaje]"));
    Ok(())
}

#[test]
fn read_note_gives_one_item_with_its_children() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(
        b.root.join("Lista.md"),
        "# Casa\n- Cocina\n  - [ ] Ñoquis\n\n  - Sartén\n- Baño\n  - Toallas\n# Otra\n- Cocina vieja\n",
    )?;
    let read = |b: &mut Bench, args: Value| b.run("read_note", args);
    let cocina = read(&mut b, json!({ "path": "Lista", "item": "cocina" })).unwrap();
    assert_eq!(cocina, "- Cocina\n  - [ ] Ñoquis\n\n  - Sartén");
    let noquis = read(&mut b, json!({ "path": "Lista", "item": "ñoq" })).unwrap();
    assert_eq!(noquis, "  - [ ] Ñoquis");
    let vieja = read(
        &mut b,
        json!({ "path": "Lista", "section": "Otra", "item": "Cocina" }),
    );
    assert_eq!(vieja.unwrap(), "- Cocina vieja");
    assert!(read(&mut b, json!({ "path": "Lista", "item": "coc" })).is_err());
    assert!(read(&mut b, json!({ "path": "Lista", "item": "Garaje" })).is_err());
    Ok(())
}

#[test]
fn merging_and_extracting_fix_links_and_undo_at_once() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(b.root.join("Año.md"), "# Año\nIdeas, ver [[Ñu]]\n")?;
    fs::write(
        b.root.join("Ñu.md"),
        "---\ntags: [animal]\n---\nCome pasto\n",
    )?;
    fs::write(b.root.join("Índice.md"), "- [[Ñu|el ñu]]\n- [[Año]]\n")?;
    assert!(
        b.run("merge_notes", json!({ "from": "Año", "into": "Año" }))
            .is_err()
    );
    let merged = b
        .run("merge_notes", json!({ "from": "Ñu", "into": "Año" }))
        .unwrap();
    assert!(merged.contains("1 hojas más"), "{merged}");
    assert!(!b.root.join("Ñu.md").exists());
    let ano = fs::read_to_string(b.root.join("Año.md"))?;
    assert_eq!(
        ano,
        "---\ntags: [animal]\n---\n# Año\nIdeas, ver [[Año]]\n\n## Ñu\n\nCome pasto\n"
    );
    assert_eq!(
        fs::read_to_string(b.root.join("Índice.md"))?,
        "- [[Año|el ñu]]\n- [[Año]]\n"
    );
    let undone = b.run("undo_change", json!({ "id": id(&merged) })).unwrap();
    assert!(undone.contains("3 cambios"), "{undone}");
    assert!(b.root.join("Ñu.md").exists());
    assert_eq!(
        fs::read_to_string(b.root.join("Año.md"))?,
        "# Año\nIdeas, ver [[Ñu]]\n"
    );
    assert_eq!(
        fs::read_to_string(b.root.join("Índice.md"))?,
        "- [[Ñu|el ñu]]\n- [[Año]]\n"
    );

    fs::write(
        b.root.join("Largo.md"),
        "Intro\n## Receta\nHarina y [[Año]]\n## Fin\nAdiós\n",
    )?;
    let out = b
        .run(
            "extract_note",
            json!({ "path": "Largo", "section": "Receta", "to": "Cocina/Receta" }),
        )
        .unwrap();
    assert_eq!(
        fs::read_to_string(b.root.join("Largo.md"))?,
        "Intro\n[[Receta]]\n## Fin\nAdiós\n"
    );
    assert_eq!(
        fs::read_to_string(b.root.join("Cocina/Receta.md"))?,
        "## Receta\nHarina y [[Año]]\n"
    );
    assert!(
        b.run(
            "extract_note",
            json!({ "path": "Largo", "text": "Adiós", "to": "Cocina/Receta" })
        )
        .is_err()
    );
    assert!(
        b.run("extract_note", json!({ "path": "Largo", "to": "Otra" }))
            .is_err()
    );
    b.run("undo_change", json!({ "id": id(&out) })).unwrap();
    assert!(!b.root.join("Cocina/Receta.md").exists());
    assert_eq!(
        fs::read_to_string(b.root.join("Largo.md"))?,
        "Intro\n## Receta\nHarina y [[Año]]\n## Fin\nAdiós\n"
    );
    Ok(())
}

#[test]
fn a_locked_app_answers_nothing() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(b.root.join("Año.md"), "Hola\n")?;
    let data = b.session.data.clone();
    crate::lock::set(&data, "secreto ñu", 0)?;
    let refused = b.run("read_note", json!({ "path": "Año" })).unwrap_err();
    assert!(refused.contains("bloqueada"), "{refused}");
    assert!(b.run("list_vaults", json!({})).is_err());
    crate::lock::beat(&data);
    assert_eq!(
        b.run("read_note", json!({ "path": "Año" })).unwrap(),
        "Hola\n"
    );
    Ok(())
}

#[test]
fn types_are_listed_and_notes_are_created_with_their_fields() -> io::Result<()> {
    let mut b = setup()?;
    let types = b.root.join(".yggdrasil/types");
    fs::create_dir_all(&types)?;
    fs::write(
        types.join("persona.md"),
        "---\nempresa: texto\ncumpleaños: fecha\nestado: pendiente\n---\n## Sobre {{titulo}}\n",
    )?;
    fs::write(b.root.join("Acme.md"), "")?;
    let listed: Value = serde_json::from_str(&b.run("list_types", json!({})).unwrap())?;
    assert_eq!(listed["types"][0]["tag"], "#persona");
    assert_eq!(listed["types"][0]["fields"][1]["type"], "fecha");
    assert_eq!(listed["types"][0]["fields"][2]["default"], "pendiente");

    b.run(
        "create_note",
        json!({
            "path": "Gente/Ana.md",
            "type": "Persona",
            "properties": { "cumpleaños": "1990-05-01", "trabajo": "[[Acme]]" },
            "content": "Conocida en 2024.",
        }),
    )
    .unwrap();
    let text = fs::read_to_string(b.root.join("Gente/Ana.md"))?;
    assert_eq!(
        text,
        "---\ntags: [persona]\ncumpleaños: 1990-05-01\nestado: pendiente\ntrabajo: \"[[Acme]]\"\n---\n## Sobre Ana\n\nConocida en 2024."
    );
    // El campo se valida con su tipo, y nada se crea.
    let error = b
        .run(
            "create_note",
            json!({ "path": "Luis.md", "type": "persona", "properties": { "cumpleaños": "ayer" } }),
        )
        .unwrap_err();
    assert!(error.contains("cumpleaños"), "{error}");
    assert!(!b.root.join("Luis.md").exists());
    // Un campo obligatorio se pide antes de crear nada.
    fs::write(
        b.root.join(".yggdrasil/types/cliente.md"),
        "---\nempresa: texto obligatorio\n---\n",
    )?;
    let listed: Value = serde_json::from_str(&b.run("list_types", json!({})).unwrap())?;
    assert_eq!(listed["types"][0]["fields"][0]["required"], true);
    let ask = |props: Value| json!({ "path": "Zeta.md", "type": "cliente", "properties": props });
    let error = b.run("create_note", ask(json!({}))).unwrap_err();
    assert!(error.contains("empresa"), "{error}");
    assert!(!b.root.join("Zeta.md").exists());
    b.run("create_note", ask(json!({ "empresa": "Zeta" })))
        .unwrap();
    let error = b
        .run(
            "create_note",
            json!({ "path": "Luis.md", "properties": { "jefe": "[[Nadie]]" } }),
        )
        .unwrap_err();
    assert!(error.contains("«Nadie»"), "{error}");
    assert!(
        b.run("create_note", json!({ "path": "X.md", "type": "nada" }))
            .is_err()
    );
    assert!(
        b.run(
            "create_note",
            json!({ "path": "X.md", "type": "persona", "template": "otra" })
        )
        .is_err()
    );
    // Sin tipo, las propiedades se escriben como vienen.
    b.run(
        "create_note",
        json!({ "path": "Libre.md", "properties": { "horas": 3 } }),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(b.root.join("Libre.md"))?,
        "---\nhoras: 3\n---\n"
    );
    Ok(())
}

#[test]
fn a_kanban_base_reports_its_columns_and_groups() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(b.root.join("A.md"), "---\nestado: hecho\n---\n")?;
    fs::write(
        b.root.join("B.md"),
        "---\nestado: pendiente\nfecha: 2026-05-04\n---\n",
    )?;
    let kanban =
        "views:\n  - type: kanban\n    groupBy: estado\n    groups: [pendiente, en curso, hecho]\n";
    let out: Value = serde_json::from_str(
        &b.run("query_base", json!({ "definition": kanban }))
            .unwrap(),
    )?;
    assert_eq!(out["type"], "kanban");
    assert_eq!(out["group_by"]["key"], "estado");
    assert_eq!(
        out["group_by"]["columns"][1],
        json!({ "value": "en curso", "count": 0 })
    );
    assert_eq!(out["group_by"]["columns"][2]["count"], 1);
    assert!(
        out["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["group"] == "pendiente")
    );
    let calendar = "views:\n  - type: calendar\n    date: fecha\n";
    let out: Value = serde_json::from_str(
        &b.run("query_base", json!({ "definition": calendar }))
            .unwrap(),
    )?;
    assert_eq!(out["type"], "calendar");
    assert!(
        out["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["group"] == "2026-05-04")
    );
    assert!(out["group_by"].is_null());
    Ok(())
}

#[test]
fn links_in_properties_must_exist_and_bases_follow_them() -> io::Result<()> {
    let mut b = setup()?;
    fs::create_dir(b.root.join("Proyectos"))?;
    fs::create_dir(b.root.join("Tareas"))?;
    fs::write(
        b.root.join("Proyectos/Alfa.md"),
        "---\nestado: activo\n---\n",
    )?;
    fs::write(b.root.join("Tareas/Uno.md"), "Sin propiedades.\n")?;
    let set = |value: Value| json!({ "path": "Tareas/Uno.md", "key": "proyecto", "value": value });
    let error = b.run("set_property", set(json!("[[Nadie]]"))).unwrap_err();
    assert!(error.contains("«Nadie»"), "{error}");
    let error = b
        .run("set_property", set(json!(["[[Alfa]]", "[[Nadie]]"])))
        .unwrap_err();
    assert!(
        error.contains("«Nadie»") && !error.contains("«Alfa»"),
        "{error}"
    );
    assert!(!fs::read_to_string(b.root.join("Tareas/Uno.md"))?.contains("proyecto"));
    b.run("set_property", set(json!("[[Alfa|el proyecto]]")))
        .unwrap();
    // El texto sin corchetes no es un enlace: no se valida.
    b.run(
        "set_property",
        json!({ "path": "Tareas/Uno.md", "key": "cliente", "value": "Nadie" }),
    )
    .unwrap();

    let table: Value = serde_json::from_str(
        &b.run(
            "query_base",
            json!({ "definition": "filters:\n  and:\n    - file.inFolder(\"Tareas\")\n    - proyecto.estado == \"activo\"\nviews:\n  - type: table\n    order: [file.name, proyecto.estado]\n" }),
        )
        .unwrap(),
    )?;
    assert_eq!(table["total"], 1);
    assert_eq!(table["rows"][0]["values"]["proyecto.estado"], "activo");
    Ok(())
}

#[test]
fn properties_are_read_typed_changed_listed_searched_and_renamed() -> io::Result<()> {
    let mut b = setup()?;
    let carpeta = b.root.join("Años");
    fs::create_dir(&carpeta)?;
    fs::write(
        carpeta.join("Ñandú.md"),
        "---\nestado: hecho\nprecio: 3.50\nraro:\n  a: 1\n---\nTexto del ñandú.\n",
    )?;
    fs::write(
        b.root.join("Otra.md"),
        "---\nestado: pendiente\n---\nNada.\n",
    )?;
    let read: Value = serde_json::from_str(
        &b.run(
            "read_note",
            json!({ "path": "Años/Ñandú.md", "properties": true }),
        )
        .unwrap(),
    )?;
    assert_eq!(read["properties"]["precio"], 3.5);
    assert_eq!(read["properties"]["estado"], "hecho");
    assert_eq!(read["text"], "Texto del ñandú.\n");

    // El tipo se mantiene: «tres» no es un número.
    assert!(
        b.run(
            "set_property",
            json!({ "path": "Años/Ñandú.md", "key": "precio", "value": "tres" })
        )
        .is_err()
    );
    let set = b
        .run(
            "set_property",
            json!({ "path": "Años/Ñandú.md", "key": "fecha", "value": "2026-03-14", "type": "fecha" }),
        )
        .unwrap();
    let text = fs::read_to_string(carpeta.join("Ñandú.md"))?;
    assert!(text.contains("fecha: 2026-03-14\n---") && text.contains("raro:\n  a: 1\n"));
    b.run("undo_change", json!({ "id": id(&set) })).unwrap();
    assert!(!fs::read_to_string(carpeta.join("Ñandú.md"))?.contains("fecha"));
    assert!(
        b.run(
            "set_property",
            json!({ "path": "Años/Ñandú.md", "key": "fecha", "value": "14/03", "type": "fecha" })
        )
        .is_err()
    );

    let listed: Value = serde_json::from_str(&b.run("list_properties", json!({})).unwrap())?;
    let estado = listed["properties"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == "estado")
        .unwrap()
        .clone();
    assert_eq!(estado["notes"], 2);

    let found = b
        .run(
            "search_notes",
            json!({ "where": ["estado = hecho", "precio < 10"] }),
        )
        .unwrap();
    assert!(found.contains("Ñandú.md") && !found.contains("Otra.md"));
    assert!(b.run("search_notes", json!({ "where": "= mal" })).is_err());

    let renamed = b
        .run("rename_property", json!({ "from": "estado", "to": "fase" }))
        .unwrap();
    assert!(fs::read_to_string(b.root.join("Otra.md"))?.contains("fase: pendiente"));
    let first = renamed.contains("2 hojas");
    assert!(first, "{renamed}");
    Ok(())
}

#[test]
fn unlinked_mentions_are_found_and_linked_in_place() -> io::Result<()> {
    let mut b = setup()?;
    fs::create_dir(b.root.join("Aves"))?;
    fs::write(
        b.root.join("Aves/Ñandú.md"),
        "---\naliases: [avestruz americana]\n---\nCorre.\n",
    )?;
    fs::write(
        b.root.join("Viaje.md"),
        "Vimos un ñandu.\n\n`Ñandú` en código.\nY una Avestruz Americana.\n",
    )?;
    fs::write(
        b.root.join("Ya.md"),
        "Enlazado: [[Ñandú]] y ñandú suelto.\n",
    )?;
    let found: Value = serde_json::from_str(
        &b.run("unlinked_mentions", json!({ "path": "Aves/Ñandú.md" }))
            .unwrap(),
    )?;
    let all = found["mentions"].as_array().unwrap();
    // Ya.md ya enlaza: no sale aunque vuelva a nombrarla.
    assert_eq!(all.len(), 2, "{found}");
    assert!(all.iter().all(|m| m["note"] == "Viaje.md"));
    assert_eq!(all[1]["line"], 4);

    let done = b
        .run(
            "link_mention",
            json!({ "path": "Viaje.md", "to": "Aves/Ñandú.md", "line": 4 }),
        )
        .unwrap();
    let text = fs::read_to_string(b.root.join("Viaje.md"))?;
    assert!(text.contains("Y una [[Ñandú|Avestruz Americana]].") && text.contains("un ñandu."));
    assert!(
        b.run(
            "link_mention",
            json!({ "path": "Viaje.md", "to": "Aves/Ñandú.md", "line": 3 })
        )
        .is_err()
    );
    b.run("undo_change", json!({ "id": id(&done) })).unwrap();
    assert!(!fs::read_to_string(b.root.join("Viaje.md"))?.contains("[["));
    Ok(())
}

#[test]
fn related_notes_can_suggest_similar_notes_that_are_not_linked() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(
        b.root.join("Ñandú.md"),
        "El ñandú corre por la pampa con sus plumas. [[Enlazada]] #aves\n",
    )?;
    fs::write(
        b.root.join("Avestruz.md"),
        "El avestruz corre como el ñandú, plumas y pampa no. #aves\n",
    )?;
    fs::write(b.root.join("Enlazada.md"), "La pampa y el ñandú corre.\n")?;
    fs::write(b.root.join("Pan.md"), "Harina, agua y levadura.\n")?;
    let found = b
        .run(
            "related_notes",
            json!({ "path": "Ñandú.md", "unlinked_only": true }),
        )
        .unwrap();
    assert!(
        found.contains("Avestruz.md") && found.contains("#aves"),
        "{found}"
    );
    assert!(!found.contains("Enlazada.md") && !found.contains("Pan.md"));
    Ok(())
}

#[test]
fn the_journal_is_read_by_ranges_and_pages() -> io::Result<()> {
    let mut b = setup()?;
    for day in ["2026-03-10", "2026-03-11", "2026-03-12", "2026-03-20"] {
        b.run(
            "daily_note",
            json!({ "date": day, "append": format!("Día {day}, ñandú") }),
        )
        .unwrap();
    }
    let week: Value = serde_json::from_str(
        &b.run(
            "read_journal",
            json!({ "from": "2026-03-10", "to": "2026-03-16", "limit": 2 }),
        )
        .unwrap(),
    )?;
    let dates: Vec<&str> = week["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["date"].as_str().unwrap())
        .collect();
    assert_eq!(dates, ["2026-03-12", "2026-03-11"]);
    assert!(week["days"][0]["text"].as_str().unwrap().contains("ñandú"));
    let rest: Value = serde_json::from_str(
        &b.run(
            "read_journal",
            json!({ "from": "2026-03-10", "to": "2026-03-16", "cursor": week["cursor"] }),
        )
        .unwrap(),
    )?;
    assert_eq!(rest["days"][0]["date"], "2026-03-10");
    assert!(rest["cursor"].is_null());
    assert!(
        b.run(
            "read_journal",
            json!({ "from": "2026-04-01", "to": "2026-03-01" })
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn old_versions_can_be_read_and_compared_but_not_restored() -> io::Result<()> {
    let mut bench = setup()?;
    fs::write(bench.root.join("Añil.md"), "uno\ndos\ntres\n")?;
    let args = json!({ "path": "Añil.md" });
    let none: Value = serde_json::from_str(&bench.run("list_snapshots", args.clone()).unwrap())?;
    assert_eq!(none["total"], 0);
    bench
        .run(
            "edit_note",
            json!({ "path": "Añil.md", "old": "dos", "new": "dos mío" }),
        )
        .unwrap();
    let all: Value = serde_json::from_str(&bench.run("list_snapshots", args).unwrap())?;
    assert_eq!(all["total"], 1);
    let at = all["snapshots"][0]["at"].as_str().unwrap().to_owned();
    let read = |diff: bool| json!({ "path": "Añil.md", "at": at, "diff": diff });
    assert_eq!(
        bench.run("read_snapshot", read(false)).unwrap(),
        "uno\ndos\ntres\n"
    );
    assert_eq!(
        bench.run("read_snapshot", read(true)).unwrap(),
        "  uno\n- dos\n+ dos mío\n  tres"
    );
    // Al mover la nota, sus copias van con ella; y nunca se sale de la bóveda.
    bench
        .run("move_note", json!({ "from": "Añil.md", "to": "Otra.md" }))
        .unwrap();
    let moved = json!({ "path": "Otra.md", "at": at });
    assert!(bench.run("read_snapshot", moved).is_ok());
    for bad in [
        json!({ "path": "Otra.md", "at": "../../settings" }),
        json!({ "path": "Otra.md", "at": "7" }),
        json!({ "path": "../fuera.md", "at": at }),
        json!({ "path": "clave.md", "vault": "Privada", "at": at }),
    ] {
        assert!(bench.run("read_snapshot", bad).is_err());
    }
    Ok(())
}

#[test]
fn checks_formulas_with_the_app_engine() -> io::Result<()> {
    let mut bench = setup()?;
    let check = |bench: &mut Bench, args: Value| -> Value {
        serde_json::from_str(&bench.run("check_formula", args).unwrap()).unwrap()
    };
    let good = check(&mut bench, json!({ "latex": r"$\frac{a}{b}$" }));
    assert_eq!(good["ok"], true);
    assert_eq!(good["latex"], r"\frac{a}{b}");
    let block = check(
        &mut bench,
        json!({ "latex": r"\sum_{i=1}^n i", "display": true }),
    );
    assert_eq!(block["display"], true);
    let bad = check(&mut bench, json!({ "latex": r"\nocomando{x} ñ" }));
    assert_eq!(bad["ok"], false);
    assert!(bad["error"].as_str().unwrap().contains("nocomando"));
    assert!(bench.run("check_formula", json!({})).is_err());
    // Las macros de la bóveda cuentan.
    let without = check(&mut bench, json!({ "latex": r"\nocampo^n" }));
    assert_eq!(without["ok"], false);
    fs::create_dir_all(bench.root.join(".yggdrasil"))?;
    fs::write(
        bench.root.join(crate::math::VAULT_MACROS),
        r"\newcommand{\nocampo}{\mathbb{K}}",
    )?;
    let with = check(&mut bench, json!({ "latex": r"\nocampo^n" }));
    assert_eq!(with["ok"], true, "{with}");
    Ok(())
}

#[test]
fn searches_inside_formulas() -> io::Result<()> {
    let mut bench = setup()?;
    fs::write(
        bench.root.join("Campos.md"),
        "El gradiente.\n\n$$\\nabla f = 0$$\n\nY $\\nabla\\cdot E$ en línea.\n",
    )?;
    fs::write(
        bench.root.join("Texto.md"),
        "Aquí se dice nabla sin fórmula.\n",
    )?;
    let found = bench
        .run(
            "search_notes",
            json!({ "query": r"\nabla", "formulas": true }),
        )
        .unwrap();
    assert!(found.contains("Campos.md:3"), "{found}");
    assert!(found.contains("Campos.md:5"), "{found}");
    assert!(!found.contains("Texto"), "{found}");
    assert!(
        bench
            .run("search_notes", json!({ "formulas": true }))
            .is_err()
    );
    Ok(())
}

#[test]
fn templates_are_saved_in_the_system_folder() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(
        b.root.join("Reunión del lunes.md"),
        "# {{titulo}}\n\n## Acuerdos\n",
    )?;
    let made = b
        .run(
            "save_template",
            json!({ "name": "Año ñandú", "content": "## {{fecha}}" }),
        )
        .unwrap();
    assert!(
        made.contains("Año ñandú") && made.contains("Cambio"),
        "{made}"
    );
    let dir = b.root.join(".yggdrasil").join("templates");
    assert_eq!(
        fs::read_to_string(dir.join("Año ñandú.md"))?,
        "## {{fecha}}"
    );
    // Desde una nota: una copia, y la nota se queda donde estaba.
    let copied = b
        .run("save_template", json!({ "from": "Reunión del lunes" }))
        .unwrap();
    assert!(copied.contains("Reunión del lunes"), "{copied}");
    assert!(b.root.join("Reunión del lunes.md").is_file());
    assert!(dir.join("Reunión del lunes.md").is_file());
    let again = json!({ "name": "año ñandú", "content": "x" });
    assert!(
        b.run("save_template", again)
            .unwrap_err()
            .contains("Ya hay")
    );
    let listed: Value = serde_json::from_str(&b.run("list_templates", json!({})).unwrap())?;
    assert_eq!(listed["folder"], ".yggdrasil/templates");
    assert_eq!(listed["templates"].as_array().map(Vec::len), Some(2));
    Ok(())
}

#[test]
fn a_vault_gets_its_own_name_and_icon() -> io::Result<()> {
    let mut b = setup()?;
    let done = b
        .run(
            "set_vault_look",
            json!({ "title": "Bitácora", "icon": "🌋" }),
        )
        .unwrap();
    assert!(done.contains("🌋 Bitácora"), "{done}");
    let listed: Value = serde_json::from_str(&b.run("list_vaults", json!({})).unwrap())?;
    let row = &listed["vaults"][0];
    assert_eq!(
        (row["vault"].as_str(), row["title"].as_str()),
        (Some("Notas"), Some("Bitácora"))
    );
    assert_eq!(row["icon"], "🌋");
    // Las herramientas siguen usando el nombre de la carpeta.
    assert!(b.run("list_notes", json!({})).is_ok());
    assert!(b.run("set_vault_look", json!({ "icon": "x" })).is_err());
    b.allow(|access| access.set(&b.root, Level::Read));
    assert!(b.run("set_vault_look", json!({ "title": "Otra" })).is_err());
    Ok(())
}

#[test]
fn a_note_gets_a_status_and_is_found_by_it() -> io::Result<()> {
    let mut b = setup()?;
    fs::write(b.root.join("Viaje.md"), "# Viaje\n")?;
    fs::write(b.root.join("Casa.md"), "---\nstatus: done\n---\n# Casa\n")?;
    let done = b
        .run(
            "set_status",
            json!({ "path": "Viaje.md", "status": "En espera" }),
        )
        .unwrap();
    assert!(done.contains("en espera"), "{done}");
    let text = fs::read_to_string(b.root.join("Viaje.md"))?;
    assert!(text.starts_with("---\nestado: en espera\n---\n"), "{text}");
    let found = b
        .run("search_notes", json!({ "status": "en espera" }))
        .unwrap();
    assert!(
        found.contains("Viaje.md") && !found.contains("Casa.md"),
        "{found}"
    );
    // El `status` de otra app también cuenta.
    let found = b
        .run("search_notes", json!({ "status": "completada" }))
        .unwrap();
    assert!(found.contains("Casa.md"), "{found}");
    assert!(b.run("search_notes", json!({ "status": "quizá" })).is_err());
    assert!(
        b.run("set_status", json!({ "path": "Viaje.md", "status": "x" }))
            .is_err()
    );
    b.run("set_status", json!({ "path": "Viaje.md", "status": "" }))
        .unwrap();
    assert_eq!(fs::read_to_string(b.root.join("Viaje.md"))?, "# Viaje\n");
    Ok(())
}

#[test]
fn the_changes_and_who_is_connected_can_be_listed() -> io::Result<()> {
    let mut b = setup()?;
    let empty = b.run("list_changes", json!({})).unwrap();
    assert!(empty.contains("Ningún cambio"), "{empty}");
    b.run(
        "create_note",
        json!({ "path": "Viaje.md", "text": "# Viaje\n" }),
    )
    .unwrap();
    let listed = b.run("list_changes", json!({})).unwrap();
    // La sesión de prueba ya usó herramientas: está conectada.
    assert!(listed.contains("Conectados: IA (trabajando)"), "{listed}");
    assert!(listed.contains("Viaje.md"), "{listed}");
    Ok(())
}
