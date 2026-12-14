use super::*;
use std::time::Instant;

fn vault(file: &Path, root: PathBuf, scope: Scope) -> Vault {
    fs::create_dir_all(&root).unwrap();
    let v = Vault::new(root, scope);
    storage::register(file, &v).unwrap();
    v
}
fn setup() -> (tempfile::TempDir, Vault, Engine, Session) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("vaults.json");
    let a = vault(&file, dir.path().join("A"), Scope::Global);
    let (engine, _) = Engine::start(file).unwrap();
    let s = engine.activate(a.id);
    (dir, a, engine, s)
}
fn hits(s: &Session, q: &str) -> Vec<Hit> {
    s.search(q.into(), 50).wait().unwrap().hits
}

#[test]
fn literal_sections_and_order() {
    let text = "# Raíz\r\n\r\n## Plan\r\n\r\nuno\r\n\r\n```rs\r\n# falso\r\n```\r\n\r\n## Plan\r\n\r\n|A|B|\r\n|-|-|\r\n|1|2|";
    let f = markdown::fragments(text);
    assert_eq!(f.len(), 6);
    assert!(f[5].text.contains("|1|2|"));
    for b in &f[1..] {
        assert_eq!(b.section, "Raíz / Plan");
        assert_eq!(&text[b.start..b.start + b.text.len()], b.text);
    }
    assert_eq!(
        markdown::fragments("uno\n\ndos")
            .iter()
            .map(|b| b.text.trim())
            .collect::<Vec<_>>(),
        ["uno", "dos"]
    );
}

#[test]
fn matrix_nested_pending_aliases_and_session_invalidation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("vaults.json");
    let pending = root.join("A/pending");
    fs::create_dir_all(&pending).unwrap();
    fs::write(&file, serde_json::to_vec(&vec![&pending]).unwrap()).unwrap();
    let a = vault(&file, root.join("A"), Scope::Global);
    let b = vault(&file, root.join("B"), Scope::Global);
    let c = vault(&file, a.path.join("C"), Scope::Isolated);
    let d = vault(&file, root.join("D"), Scope::Isolated);
    for v in [&a.path, &b.path, &c.path, &d.path, &pending] {
        fs::write(v.join("Same.md"), "deploy").unwrap();
    }
    fs::write(a.path.join("invalid.md"), [0xff]).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&d.path, a.path.join("alias")).unwrap();
    let (engine, _) = Engine::start(file.clone()).unwrap();
    let session = engine.activate(a.id);
    let global = hits(&session, "deploy");
    assert_eq!(global.len(), 2);
    assert!(global.iter().any(|h| h.reference.vault == b.id));
    let late = session.search("deploy".into(), 1);
    let isolated = engine.activate(c.id);
    assert!(matches!(late.wait(), Err(Error::Stale)));
    let one = hits(&isolated, "deploy");
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].reference.vault, c.id);
    let mut wrong = one[0].reference.clone();
    wrong.vault = d.id;
    assert!(isolated.resolve(wrong).wait().unwrap().is_none());
    assert!(
        isolated
            .resolve(global[0].reference.clone())
            .wait()
            .unwrap()
            .is_none()
    );
    let p = storage::load(&file).unwrap()[0].id;
    assert!(matches!(
        engine.activate(p).search("deploy".into(), 10).wait(),
        Err(Error::Pending)
    ));
    storage::forget(&file, &b.path).unwrap();
    assert_eq!(hits(&engine.activate(a.id), "deploy").len(), 1);
}

#[test]
fn revision_replay_move_delete_exclusion() {
    let (_dir, a, engine, s) = setup();
    let p = a.path.join("primera.md");
    let dest = a.path.join("sub/nueva.md");
    fs::create_dir(dest.parent().unwrap()).unwrap();
    fs::write(&p, "versión inicial").unwrap();
    engine.notify(Change::Saved(p.clone())).wait().unwrap();
    let r = hits(&s, "inicial")[0].reference.clone();
    fs::write(&p, "versión actual").unwrap();
    assert_eq!(s.context(vec![r.clone()]).wait().unwrap().omitted, 1);
    for _ in 0..2 {
        engine.notify(Change::Saved(p.clone())).wait().unwrap();
    }
    assert!(hits(&s, "inicial").is_empty());
    let actual = hits(&s, "actual");
    assert_eq!(actual.len(), 1);
    let before = actual[0].reference.clone();
    engine.refresh(a.id).wait().unwrap();
    assert_eq!(hits(&s, "actual")[0].reference, before);
    fs::rename(&p, &dest).unwrap();
    engine
        .notify(Change::Moved(p.clone(), dest.clone()))
        .wait()
        .unwrap();
    engine
        .notify(Change::Moved(p, dest.clone()))
        .wait()
        .unwrap();
    let moved = hits(&s, "nueva");
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].reference.note, r.note);
    assert!(s.resolve(before).wait().unwrap().is_none());
    engine.exclude(a.id, "sub".into(), true).wait().unwrap();
    engine.notify(Change::Saved(dest.clone())).wait().unwrap();
    engine.rebuild(a.id).wait().unwrap();
    assert!(hits(&s, "actual").is_empty());
    engine.exclude(a.id, "sub".into(), false).wait().unwrap();
    assert_eq!(hits(&s, "actual").len(), 1);
    fs::remove_file(&dest).unwrap();
    engine.notify(Change::Removed(dest)).wait().unwrap();
    assert!(hits(&s, "actual").is_empty());
    assert!(engine.exclude(a.id, "../x".into(), true).wait().is_err());
}

#[test]
fn spanish_prefixes_order_and_external_changes() {
    let (_dir, a, engine, s) = setup();
    let p = a.path.join("Config.MD");
    fs::write(&p, "Configuración de API y BD en PostgreSQL. Año 2026").unwrap();
    fs::write(a.path.join("B.md"), "BD pendiente").unwrap();
    engine.refresh(a.id).wait().unwrap();
    for term in ["configuración", "configuracion", "año", "ano", "postgre"] {
        assert_eq!(hits(&s, term).len(), 1);
    }
    assert!(hits(&s, "* \"").is_empty());
    let refs = hits(&s, "BD")
        .into_iter()
        .map(|h| h.reference)
        .collect::<Vec<_>>();
    assert_eq!(refs.len(), 2);
    fs::write(&p, "otros datos").unwrap();
    let valid = s.search("BD".into(), 1).wait().unwrap();
    assert_eq!(valid.hits[0].reference.path, Path::new("B.md"));
    let ctx = s.context(refs).wait().unwrap();
    assert_eq!(ctx.fragments.len(), 1);
    assert_eq!(ctx.omitted, 1);
    assert_eq!(ctx.fragments[0].text, "BD pendiente");
    assert_eq!(hits(&s, "otros").len(), 1);
}

#[test]
fn isolation_corruption_and_recovery() {
    let (dir, a, engine, _) = setup();
    let file = dir.path().join("vaults.json");
    let c = vault(&file, dir.path().join("Cliente"), Scope::Isolated);
    fs::write(a.path.join("A.md"), "global").unwrap();
    let p = c.path.join("C.md");
    fs::write(&p, "aislado").unwrap();
    engine.notify(Change::Registry).wait().unwrap();
    let global = dir.path().join("memory/global.db");
    let data = fs::read(&global).unwrap();
    let bad = dir.path().join(format!("memory/isolated/{}.db", c.id));
    fs::write(&bad, [0xaa; 4096]).unwrap();
    let session = engine.activate(c.id);
    assert!(
        matches!(session.search("global".into(),5).wait(),Err(Error::Unavailable(Target::Isolated(id),_)) if id==c.id)
    );
    let start = Instant::now();
    let job = engine.rebuild(c.id);
    fs::write(&p, "actualizado").unwrap();
    engine.notify(Change::Saved(p)).wait().unwrap();
    job.wait().unwrap();
    assert_eq!(hits(&session, "actualizado").len(), 1);
    assert!(hits(&session, "global").is_empty());
    assert_eq!(fs::read(global).unwrap(), data);
    eprintln!("Reconstrucción y guardado: {:?}", start.elapsed());
}

#[test]
fn failed_transaction_rolls_back_fts_and_restart_recovers() {
    let (dir, a, engine, s) = setup();
    let p = a.path.join("plan.md");
    fs::write(&p, "pendiente").unwrap();
    engine.refresh(a.id).wait().unwrap();
    let db = Connection::open(dir.path().join("memory/global.db")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER interrupt BEFORE INSERT ON fragmentos
        WHEN new.position=1 BEGIN SELECT RAISE(ABORT, 'interrupt'); END;",
    )
    .unwrap();
    fs::write(&p, "publicado\n\nconfirmado").unwrap();
    assert!(matches!(
        engine.notify(Change::Saved(p.clone())).wait(),
        Err(Error::Unavailable(Target::Global, _))
    ));
    let count = |q: &str| {
        db.query_row(
            "SELECT COUNT(*) FROM fragmentos_fts WHERE fragmentos_fts MATCH ?",
            [q],
            |r| r.get::<_, usize>(0),
        )
        .unwrap()
    };
    assert_eq!(count("pendiente"), 1);
    assert_eq!(count("publicado"), 0);
    assert_eq!(fs::read_to_string(&p).unwrap(), "publicado\n\nconfirmado");
    db.execute_batch("DROP TRIGGER interrupt").unwrap();
    drop(db);
    drop(s);
    drop(engine);
    let (engine, _) = Engine::start(dir.path().join("vaults.json")).unwrap();
    let session = engine.activate(a.id);
    assert_eq!(hits(&session, "publicado").len(), 1);
    assert!(hits(&session, "pendiente").is_empty());
    for _ in 0..2 {
        engine.rebuild(a.id).wait().unwrap();
        assert_eq!(hits(&session, "confirmado").len(), 1);
    }
}

#[test]
fn nested_registration_revokes_previously_global_results() {
    let (dir, a, engine, s) = setup();
    let nested = a.path.join("client");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("deploy.md"), "privado").unwrap();
    engine.refresh(a.id).wait().unwrap();
    let r = hits(&s, "privado")[0].reference.clone();
    let client = vault(&dir.path().join("vaults.json"), nested, Scope::Isolated);
    assert!(s.resolve(r).wait().unwrap().is_none());
    assert!(hits(&s, "privado").is_empty());
    engine.notify(Change::Registry).wait().unwrap();
    let db = Connection::open(dir.path().join("memory/global.db")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM notas", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(hits(&engine.activate(client.id), "privado").len(), 1);
}

#[test]
fn delayed_save_reads_latest_revision_and_rejects_revoked_vault() {
    let (dir, a, engine, s) = setup();
    let p = a.path.join("plan.md");
    fs::write(&p, "anterior").unwrap();
    let (tx, rx) = mpsc::channel();
    let barrier = engine.run(move |_| {
        rx.recv().unwrap();
        Ok(())
    });
    let delayed = engine.notify(Change::Saved(p.clone()));
    fs::write(&p, "actual").unwrap();
    let latest = engine.notify(Change::Saved(p.clone()));
    tx.send(()).unwrap();
    barrier.wait().unwrap();
    latest.wait().unwrap();
    delayed.wait().unwrap();
    assert!(hits(&s, "anterior").is_empty());
    let r = hits(&s, "actual")[0].reference.clone();
    engine.notify(Change::Saved(p)).wait().unwrap();
    assert_eq!(hits(&s, "actual")[0].reference, r);
    storage::forget(&dir.path().join("vaults.json"), &a.path).unwrap();
    assert!(matches!(s.resolve(r).wait(), Err(Error::Denied)));
}

#[test]
fn missing_root_does_not_erase_index_or_block_other_sources() {
    let (dir, a, engine, s) = setup();
    let b = vault(
        &dir.path().join("vaults.json"),
        dir.path().join("B"),
        Scope::Global,
    );
    for v in [&a, &b] {
        fs::write(v.path.join("p.md"), "prueba").unwrap();
    }
    engine.refresh(a.id).wait().unwrap();
    let tmp = dir.path().join("offline");
    fs::rename(&b.path, &tmp).unwrap();
    assert!(engine.refresh(a.id).wait().is_err());
    assert_eq!(hits(&s, "prueba").len(), 1);
    fs::rename(&tmp, &b.path).unwrap();
    engine.refresh(a.id).wait().unwrap();
    assert_eq!(hits(&s, "prueba").len(), 2);
}

#[test]
fn ordered_context_keeps_conflicting_sources_and_ranges() {
    let (_dir, a, engine, s) = setup();
    for (file, body) in [("a.md", "sí"), ("b.md", "no")] {
        fs::write(
            a.path.join(file),
            format!("# Acuerdo\n\nMigrar hoy: {body}"),
        )
        .unwrap();
    }
    engine.refresh(a.id).wait().unwrap();
    let mut refs = hits(&s, "migrar")
        .into_iter()
        .map(|h| h.reference)
        .collect::<Vec<_>>();
    assert_eq!(refs.len(), 2);
    refs.reverse();
    let out = s.context(refs.clone()).wait().unwrap();
    assert_eq!(out.omitted, 0);
    assert_eq!(out.fragments.len(), 2);
    for (f, r) in out.fragments.iter().zip(refs) {
        assert_eq!(f.section, "Acuerdo");
        assert_eq!(f.reference, r);
        let source = fs::read_to_string(a.path.join(r.path)).unwrap();
        assert_eq!(source[f.range.clone()], f.text);
    }
}
