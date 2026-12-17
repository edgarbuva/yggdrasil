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
    let location = s.locate(r.clone()).unwrap().unwrap();
    assert_eq!(
        &location.source[location.evidence.range],
        location.evidence.text
    );
    fs::write(&p, "versión actual").unwrap();
    assert!(s.locate(r.clone()).unwrap().is_none());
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

#[test]
fn scope_roundtrip_preserves_files_and_revokes_old_results() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("vaults.json");
    let work = vault(&file, dir.path().join("Trabajo"), Scope::Global);
    let study = vault(&file, dir.path().join("Estudios"), Scope::Global);
    let client = vault(&file, dir.path().join("Cliente A"), Scope::Isolated);
    let notes = [
        (&work, "laboral"),
        (&study, "academico"),
        (&client, "contrato"),
    ];
    for (v, text) in notes {
        fs::write(v.path.join("Plan.md"), text)?;
    }
    let (engine, _) = Engine::start(file.clone())?;
    let s = engine.activate(study.id);
    let old = hits(&s, "laboral").remove(0).reference;
    assert!(hits(&s, "contrato").is_empty());
    let late = s.search("laboral".into(), 10);
    let unaffected = s.search("academico".into(), 10);
    engine.run(|_| Ok(())).wait()?;
    let before = fs::read(&file)?;
    change_scope(&file, &work, Scope::Global)?;
    assert_eq!(before, fs::read(&file)?);
    change_scope(&file, &work, Scope::Isolated)?;
    assert!(matches!(late.wait(), Err(Error::Stale)));
    assert_eq!(unaffected.wait()?.hits.len(), 1);
    assert!(s.resolve(old.clone()).wait()?.is_none());
    assert!(hits(&s, "laboral").is_empty());
    assert_eq!(hits(&s, "academico").len(), 1);
    change_scope(&file, &client, Scope::Global)?;
    assert_eq!(hits(&s, "contrato").len(), 1);
    let (again, _) = Engine::start(file.clone())?;
    let isolated = again.activate(work.id);
    assert!(hits(&isolated, "contrato").is_empty());
    assert!(hits(&isolated, "academico").is_empty());
    assert_eq!(hits(&isolated, "laboral").len(), 1);
    let records = storage::load(&file)?;
    for (v, text) in notes {
        assert!(records.iter().any(|r| r.id == v.id && r.path == v.path));
        assert_eq!(fs::read_to_string(v.path.join("Plan.md"))?, text);
    }
    change_scope(&file, &records[0], Scope::Global)?;
    assert!(s.resolve(old).wait()?.is_none());
    assert_eq!(hits(&s, "laboral").len(), 1);
    Ok(())
}

#[test]
fn pending_change_survives_restart_and_failed_retries() -> Result<()> {
    let (dir, a, engine, _) = setup();
    let file = dir.path().join("vaults.json");
    let b = vault(&file, dir.path().join("B"), Scope::Global);
    fs::write(a.path.join("Plan.md"), "privado")?;
    fs::write(b.path.join("Plan.md"), "visible")?;
    engine.refresh(a.id).wait()?;
    let mut stale = a.clone();
    stale.path.push("otra");
    assert!(change_scope(&file, &stale, Scope::Isolated).is_err());
    assert_eq!(hits(&engine.activate(b.id), "privado").len(), 1);
    let bad = a.path.join("bad.md");
    fs::write(&bad, [255])?;
    assert!(change_scope(&file, &a, Scope::Isolated).is_err());
    let pending = storage::load(&file)?[0].clone();
    assert_eq!(pending.destination, Some(Scope::Isolated));
    fs::remove_file(bad)?;
    assert!(change_scope(&file, &a, Scope::Global).is_err());
    assert_eq!(storage::load(&file)?[0], pending);
    let (restart, _) = Engine::start(file.clone())?;
    let other = restart.activate(b.id);
    assert!(hits(&other, "privado").is_empty());
    assert_eq!(hits(&other, "visible").len(), 1);
    let broken = dir
        .path()
        .join("memory/isolated")
        .join(format!("{}.db", a.id));
    fs::create_dir_all(&broken)?;
    assert!(change_scope(&file, &pending, Scope::Isolated).is_err());
    assert!(hits(&other, "privado").is_empty());
    assert!(
        restart
            .activate(a.id)
            .search("privado".into(), 1)
            .wait()
            .is_err()
    );
    fs::remove_dir(&broken)?;
    let global = dir.path().join("memory/global.db");
    let db = Connection::open(&global)?;
    db.execute_batch(
        "CREATE TRIGGER fail BEFORE DELETE ON notas BEGIN SELECT RAISE(ABORT,'blocked'); END;",
    )?;
    assert!(change_scope(&file, &pending, Scope::Isolated).is_err());
    assert_eq!(storage::load(&file)?[0], pending);
    db.execute_batch("DROP TRIGGER fail")?;
    drop(db);
    let (restart, _) = Engine::start(file.clone())?;
    let other = restart.activate(b.id);
    assert!(hits(&other, "privado").is_empty());
    change_scope(&file, &pending, Scope::Isolated)?;
    assert_eq!(hits(&other, "visible").len(), 1);
    assert!(hits(&other, "privado").is_empty());
    assert_eq!(hits(&restart.activate(a.id), "privado").len(), 1);
    assert_eq!(
        Connection::open(global)?.query_row(
            "SELECT count(*) FROM notas WHERE vault=?",
            [a.id.to_string()],
            |r| r.get::<_, usize>(0)
        )?,
        0
    );
    Ok(())
}

#[test]
fn only_one_confirmation_can_start_a_transition() -> Result<()> {
    let (dir, v, engine, s) = setup();
    let file = dir.path().join("vaults.json");
    fs::write(v.path.join("Plan.md"), "registro")?;
    engine.refresh(v.id).wait()?;
    let bytes = fs::read(&file)?;
    let barrier = std::sync::Barrier::new(2);
    let start = || {
        barrier.wait();
        storage::begin_change(&file, &v, Scope::Isolated)
    };
    let results = thread::scope(|scope| {
        let a = scope.spawn(start);
        let b = start();
        [a.join().unwrap(), b]
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    let records = storage::load(&file)?;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].scope_version, 1);
    assert_eq!(records[0].destination, Some(Scope::Isolated));
    assert_ne!(fs::read(&file)?, bytes);
    assert!(matches!(
        s.search("registro".into(), 1).wait(),
        Err(Error::Denied)
    ));
    Ok(())
}

#[test]
fn excluded_or_changed_sources_cannot_survive_delivery_or_detail() -> Result<()> {
    let (_dir, a, engine, s) = setup();
    let first = a.path.join("A.md");
    fs::write(&first, "acuerdo privado")?;
    fs::write(a.path.join("B.md"), "acuerdo publico")?;
    engine.refresh(a.id).wait()?;
    let refs = hits(&s, "acuerdo")
        .into_iter()
        .map(|h| h.reference)
        .collect::<Vec<_>>();
    assert_eq!(refs.len(), 2);
    let late = s.search("privado".into(), 20);
    engine.exclude(a.id, "A.md".into(), true).wait()?;
    assert!(matches!(late.wait(), Err(Error::Stale)));
    let (_, valid) = s.review(&refs)?;
    for (r, visible) in refs.iter().zip(valid) {
        assert_eq!(visible, r.path == Path::new("B.md"));
        assert_eq!(s.resolve(r.clone()).wait()?.is_some(), visible);
    }
    let result = s.search("acuerdo".into(), 20).wait()?;
    assert!(!result.incomplete);
    assert_eq!(result.hits.len(), 1);
    engine.exclude(a.id, "A.md".into(), false).wait()?;
    fs::write(&first, "otra revisión")?;
    let result = s.search("acuerdo".into(), 20).wait()?;
    assert!(result.incomplete);
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.hits[0].reference.path, Path::new("B.md"));
    engine.run(|_| Ok(())).wait()?;
    Ok(())
}

#[test]
fn global_handoff_rechecks_scope_after_safe_exit() -> Result<()> {
    let (dir, a, engine, s) = setup();
    let file = dir.path().join("vaults.json");
    let b = vault(&file, dir.path().join("B"), Scope::Global);
    let path = b.path.join("Plan.md");
    fs::write(
        &path,
        "# Plan\r\n\r\n🍂 decisión\r\n\r\n# Plan\r\n\r\nsegundo pendiente",
    )?;
    engine.refresh(b.id).wait()?;
    let r = hits(&s, "pendiente").remove(0).reference;
    let (_, preview) = s.destination(r.clone())?.unwrap();
    let arrived = s.preview_arrival(preview)?.unwrap();
    assert!(s.resolve(arrived.evidence.reference).wait()?.is_none());
    let (_, cancelled) = s.destination(r.clone())?.unwrap();
    drop(cancelled);
    assert!(s.locate(r.clone())?.is_some());
    let (_, dest) = s.destination(r.clone())?.unwrap();
    let next = engine.activate(b.id);
    assert!(next.resolve(r).wait()?.is_none());
    let l = next.arrive(dest)?.unwrap();
    assert_eq!(&l.source[l.evidence.range], "segundo pendiente");
    let s = engine.activate(a.id);
    let (_, dest) = s
        .destination(hits(&s, "pendiente").remove(0).reference)?
        .unwrap();
    change_scope(&file, &b, Scope::Isolated)?;
    assert!(matches!(s.preview_arrival(dest), Err(Error::Denied)));
    Ok(())
}

#[test]
fn exclusion_commit_rejects_suspended_nested_and_invalid_registry() -> Result<()> {
    let (dir, a, engine, s) = setup();
    let file = dir.path().join("vaults.json");
    let child = vault(&file, a.path.join("anidada"), Scope::Isolated);
    let unchanged = fs::read(&file)?;
    assert!(
        engine
            .exclude(a.id, "anidada/Nota.md".into(), true)
            .persisted()
            .is_err()
    );
    assert_eq!(fs::read(&file)?, unchanged);
    engine.exclude(a.id, "privada".into(), true).wait()?;
    fs::create_dir(a.path.join("privada"))?;
    let path = a.path.join("privada/Nueva.md");
    fs::write(&path, "confidencial")?;
    engine.notify(Change::Saved(path.clone())).wait()?;
    assert!(hits(&s, "confidencial").is_empty());
    assert_eq!(fs::read_to_string(&path)?, "confidencial");
    storage::begin_change(&file, &child, Scope::Global)?;
    let before = fs::read(&file)?;
    assert!(
        engine
            .exclude(child.id, "Nota.md".into(), true)
            .persisted()
            .is_err()
    );
    assert_eq!(before, fs::read(&file)?);
    fs::write(&file, "{")?;
    assert!(
        engine
            .exclude(a.id, "privada".into(), false)
            .persisted()
            .is_err()
    );
    assert_eq!(fs::read_to_string(&file)?, "{");
    Ok(())
}

#[test]
fn rules_outlive_paths_rebuild_restart_and_scope_change() -> Result<()> {
    let (dir, a, engine, _) = setup();
    let file = dir.path().join("vaults.json");
    let rel = PathBuf::from("privada/Plan.md");
    let note = a.path.join(&rel);
    fs::create_dir(note.parent().unwrap())?;
    fs::write(&note, "primera")?;
    engine.exclude(a.id, rel.clone(), true).wait()?;
    engine.exclude(a.id, "privada".into(), true).wait()?;
    fs::remove_file(&note)?;
    engine.rebuild(a.id).wait()?;
    let vault = storage::load(&file)?.remove(0);
    assert_eq!(vault.exclusions().len(), 2);
    change_scope(&file, &vault, Scope::Isolated)?;
    let (engine, _) = Engine::start(file.clone())?;
    let s = engine.activate(a.id);
    fs::write(&note, "última")?;
    engine.exclude(a.id, "privada".into(), false).wait()?;
    assert!(hits(&s, "última").is_empty());
    engine.exclude(a.id, "privada".into(), true).wait()?;
    engine.exclude(a.id, rel.clone(), false).wait()?;
    assert_eq!(
        participation(&storage::load(&file)?, a.id, &rel),
        Participation::Inherited("privada".into())
    );
    assert!(hits(&s, "última").is_empty());
    engine.exclude(a.id, "privada".into(), false).wait()?;
    assert_eq!(hits(&s, "última").len(), 1);
    assert!(hits(&s, "primera").is_empty());
    Ok(())
}

fn logical_rows(path: &Path, term: &str) -> Result<(usize, usize, usize)> {
    let db = Connection::open(path)?;
    Ok(db.query_row(
        "SELECT (SELECT count(*) FROM notas), (SELECT count(*) FROM fragmentos),
        (SELECT count(*) FROM fragmentos_fts WHERE fragmentos_fts MATCH ?)",
        [term],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?)
}

#[test]
fn failed_purge_stays_restricted_and_retries_after_restart() -> Result<()> {
    let (dir, a, engine, s) = setup();
    let file = dir.path().join("vaults.json");
    let b = vault(&file, dir.path().join("otra"), Scope::Global);
    let private = a.path.join("Plan.md");
    fs::write(&private, "secreto")?;
    fs::write(b.path.join("Plan.md"), "publico")?;
    engine.refresh(a.id).wait()?;
    let r = hits(&s, "secreto").remove(0).reference;
    let path = dir.path().join("memory/global.db");
    let db = Connection::open(&path)?;
    db.execute_batch(
        "CREATE TRIGGER fallo BEFORE DELETE ON notas BEGIN SELECT RAISE(ABORT,'fallo'); END;",
    )?;
    let (records, purge) = engine.exclude(a.id, "Plan.md".into(), true).persisted()?;
    assert_eq!(
        participation(&records, a.id, Path::new("Plan.md")),
        Participation::Explicit
    );
    assert!(purge.wait().is_err());
    assert!(s.resolve(r.clone()).wait()?.is_none());
    assert_eq!(s.context(vec![r]).wait()?.omitted, 1);
    assert!(hits(&s, "secreto").is_empty());
    assert_eq!(logical_rows(&path, "secreto")?, (2, 2, 1));
    drop(engine);
    drop(s);
    let (engine, _) = Engine::start(file)?;
    assert!(engine.cleanup().wait().is_err());
    assert!(hits(&engine.activate(b.id), "secreto").is_empty());
    db.execute_batch("DROP TRIGGER fallo")?;
    engine.cleanup().wait()?;
    assert_eq!(logical_rows(&path, "secreto")?, (1, 1, 0));
    assert_eq!(logical_rows(&path, "publico")?, (1, 1, 1));
    assert_eq!(fs::read_to_string(private)?, "secreto");
    Ok(())
}

#[test]
fn forgotten_isolated_index_is_purged_but_offline_and_suspended_are_kept() -> Result<()> {
    let (dir, a, engine, _) = setup();
    let file = dir.path().join("vaults.json");
    let b = vault(&file, dir.path().join("cliente"), Scope::Isolated);
    let c = vault(&file, dir.path().join("otro"), Scope::Isolated);
    let index = |v: &Vault| dir.path().join(format!("memory/isolated/{}.db", v.id));
    for v in [&a, &b, &c] {
        fs::write(v.path.join("Plan.md"), "proyecto")?
    }
    engine.notify(Change::Registry).wait()?;
    engine.exclude(b.id, "Plan.md".into(), true).wait()?;
    assert_eq!(logical_rows(&index(&b), "proyecto")?, (0, 0, 0));
    engine.exclude(b.id, "Plan.md".into(), false).wait()?;
    let offline = dir.path().join("no-disponible");
    fs::rename(&c.path, &offline)?;
    assert!(
        engine
            .notify(Change::Saved(c.path.join("Plan.md")))
            .wait()
            .is_err()
    );
    assert_eq!(
        engine.status(Target::Isolated(c.id)).writes.get(&c.id),
        Some(&Phase::Failed)
    );
    engine.cleanup().wait()?;
    assert_eq!(logical_rows(&index(&c), "proyecto")?, (1, 1, 1));
    fs::rename(&offline, &c.path)?;
    storage::begin_change(&file, &c, Scope::Global)?;
    storage::forget(&file, &b.path)?;
    let (again, _) = Engine::start(file)?;
    again.cleanup().wait()?;
    assert_eq!(logical_rows(&index(&b), "proyecto")?, (0, 0, 0));
    assert_eq!(logical_rows(&index(&c), "proyecto")?, (1, 1, 1));
    assert_eq!(
        logical_rows(&dir.path().join("memory/global.db"), "proyecto")?,
        (1, 1, 1)
    );
    assert_eq!(fs::read_to_string(b.path.join("Plan.md"))?, "proyecto");
    Ok(())
}

#[test]
fn unreadable_revision_cannot_replace_index_during_rebuild() -> Result<()> {
    let (dir, v, engine, _) = setup();
    let path = v.path.join("Plan.md");
    fs::write(&path, "vigente")?;
    engine.refresh(v.id).wait()?;
    fs::write(&path, [0xff])?;
    assert!(engine.rebuild(v.id).wait().is_err());
    assert_eq!(
        logical_rows(&dir.path().join("memory/global.db"), "vigente")?,
        (1, 1, 1)
    );
    Ok(())
}

#[test]
fn private_move_requires_consent_and_nested_moves_retire_both_indexes() -> Result<()> {
    let (dir, a, engine, s) = setup();
    let file = dir.path().join("vaults.json");
    let b = vault(&file, a.path.join("privada/Cliente"), Scope::Isolated);
    let c = vault(&file, dir.path().join("Trabajo"), Scope::Global);
    let private = a.path.join("privada/Plan.md");
    let public = a.path.join("Plan.md");
    let nested = b.path.join("Plan.md");
    let other = c.path.join("Plan.md");
    let global = dir.path().join("memory/global.db");
    let isolated = dir.path().join(format!("memory/isolated/{}.db", b.id));
    fs::write(&other, "testigo")?;
    engine.notify(Change::Registry).wait()?;
    engine.exclude(a.id, "privada".into(), true).wait()?;
    fs::write(&private, "confidencial")?;
    engine.notify(Change::Saved(private.clone())).wait()?;
    assert!(hits(&s, "confidencial").is_empty());
    let move_note = |src: &Path, dst: &Path, accept: bool| -> Result<bool> {
        let moved = guarded_move(&file, src, dst, accept, || {
            storage::move_exclusive(src, dst)
        })?
        .is_some();
        if moved {
            engine
                .notify(Change::Moved(src.into(), dst.into()))
                .wait()?;
        }
        Ok(moved)
    };
    let before = fs::read(&file)?;
    assert!(!move_note(&private, &public, false)?);
    assert!(!move_note(&private, &nested, false)?);
    assert_eq!(fs::read(&file)?, before);
    assert_eq!(fs::read_to_string(&private)?, "confidencial");
    assert!(!public.exists() && !nested.exists());
    assert!(move_note(&private, &public, true)?);
    let r = hits(&s, "confidencial").remove(0).reference;
    assert!(move_note(&public, &private, false)?);
    assert!(s.resolve(r.clone()).wait()?.is_none());
    assert_eq!(s.context(vec![r]).wait()?.omitted, 1);
    assert_eq!(logical_rows(&global, "confidencial")?, (1, 1, 0));
    assert!(move_note(&private, &nested, true)?);
    assert_eq!(logical_rows(&isolated, "confidencial")?, (1, 1, 1));
    assert!(hits(&s, "confidencial").is_empty());
    assert!(move_note(&nested, &public, false)?);
    assert_eq!(logical_rows(&isolated, "confidencial")?, (0, 0, 0));
    assert_eq!(logical_rows(&global, "confidencial")?, (2, 2, 1));
    engine.exclude(a.id, "Plan.md".into(), true).wait()?;
    let renamed = a.path.join("Nuevo.md");
    assert!(!move_note(&public, &renamed, false)?);
    assert!(move_note(&public, &renamed, true)?);
    fs::remove_file(&renamed)?;
    engine.notify(Change::Removed(renamed)).wait()?;
    fs::write(&public, "confidencial")?;
    engine.rebuild(a.id).wait()?;
    assert_eq!(logical_rows(&global, "testigo")?, (1, 1, 1));
    let current = storage::load(&file)?
        .into_iter()
        .find(|v| v.id == a.id)
        .unwrap();
    change_scope(&file, &current, Scope::Isolated)?;
    assert!(hits(&engine.activate(a.id), "confidencial").is_empty());
    assert_eq!(fs::read_to_string(other)?, "testigo");
    Ok(())
}

#[test]
fn missing_registry_cannot_silently_enable_a_private_move() -> Result<()> {
    let (dir, v, engine, _) = setup();
    let file = dir.path().join("vaults.json");
    let from = v.path.join("Plan.md");
    let to = v.path.join("Nuevo.md");
    fs::write(&from, "privada")?;
    engine.exclude(v.id, "Plan.md".into(), true).wait()?;
    fs::remove_file(&file)?;
    assert!(
        guarded_move(&file, &from, &to, false, || storage::move_exclusive(
            &from, &to
        ))
        .is_err()
    );
    assert_eq!(fs::read_to_string(from)?, "privada");
    assert!(!to.exists());
    Ok(())
}

#[test]
fn diagnostics_survive_late_observation_and_rejected_requests() -> Result<()> {
    let (_dir, v, engine, _) = setup();
    fs::write(v.path.join("A.md"), "público")?;
    fs::write(v.path.join("B.md"), "privado")?;
    engine.exclude(v.id, "B.md".into(), true).wait()?;
    engine.refresh(v.id).wait()?;
    engine.notify(Change::Saved(v.path.join("A.md"))).wait()?;
    let status = engine.status(Target::Global);
    assert_eq!(status.scan.unwrap().counts[&v.id], (1, true));
    assert_eq!(status.writes[&v.id], Phase::Finished);
    let missing = Uuid::new_v4();
    assert!(engine.rebuild(missing).wait().is_err());
    assert_eq!(
        engine.rejected(Some(missing)),
        Some((Operation::Rebuild, Error::Denied.to_string()))
    );
    Ok(())
}

#[test]
fn inspection_filters_names_and_distinguishes_corruption_from_suspension() -> Result<()> {
    let (dir, a, engine, _) = setup();
    let file = dir.path().join("vaults.json");
    let b = vault(&file, dir.path().join("Otra"), Scope::Global);
    let c = vault(&file, dir.path().join("Privada"), Scope::Isolated);
    engine.notify(Change::Registry).wait()?;
    let (global, health) = engine.inspect(&a)?;
    assert_eq!(health, Health::Ready);
    assert_eq!(global.sources, [(a.id, "A".into()), (b.id, "Otra".into())]);
    let (local, health) = engine.inspect(&c)?;
    assert_eq!(health, Health::Ready);
    assert_eq!(local.sources, [(c.id, "Privada".into())]);
    fs::write(
        dir.path().join(format!("memory/isolated/{}.db", c.id)),
        [0xcc; 4096],
    )?;
    assert_eq!(engine.inspect(&c)?.1, Health::Unavailable);
    assert_eq!(engine.inspect(&a)?.1, Health::Ready);
    storage::begin_change(&file, &b, Scope::Isolated)?;
    assert!(matches!(engine.inspect(&b), Err(Error::Suspended)));
    assert_eq!(engine.inspect(&a)?.0.sources.len(), 1);
    Ok(())
}

#[test]
fn concurrent_global_requests_join_and_scoped_retries_never_redirect() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("vaults.json");
    let a = vault(&file, dir.path().join("A"), Scope::Global);
    let b = vault(&file, dir.path().join("B"), Scope::Global);
    let c = vault(&file, dir.path().join("C"), Scope::Isolated);
    let (engine, events) = Engine::start(file.clone())?;
    engine.run(|_| Ok(())).wait()?;
    events.try_iter().for_each(drop);
    let scope = engine.inspect(&a)?.0;
    let (tx, rx) = mpsc::channel();
    let barrier = engine.run(move |_| {
        rx.recv().unwrap();
        Ok(())
    });
    let first = engine.maintain(scope.clone(), Operation::Refresh);
    let second = engine.refresh(b.id);
    let isolated = engine.refresh(c.id);
    tx.send(()).unwrap();
    barrier.wait()?;
    first.wait()?;
    second.wait()?;
    isolated.wait()?;
    let started = events
        .try_iter()
        .filter_map(|p| match p {
            Progress::Started(t, Operation::Refresh) => Some(t),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(started, [Target::Global, Target::Isolated(c.id)]);
    change_scope(&file, &a, Scope::Isolated)?;
    assert!(matches!(
        engine.maintain(scope, Operation::Rebuild).wait(),
        Err(Error::Stale)
    ));
    let current = storage::load(&file)?
        .into_iter()
        .find(|v| v.id == a.id)
        .unwrap();
    let scope = engine.inspect(&current)?.0;
    storage::begin_change(&file, &current, Scope::Global)?;
    assert!(engine.maintain(scope, Operation::Refresh).wait().is_err());
    assert!(
        !events
            .try_iter()
            .any(|p| matches!(p, Progress::Started(..)))
    );
    Ok(())
}

#[test]
fn refresh_reconciles_external_edits_offline_sources_and_concurrent_save() -> Result<()> {
    let (dir, a, engine, s) = setup();
    let b = vault(
        &dir.path().join("vaults.json"),
        dir.path().join("B"),
        Scope::Global,
    );
    for name in ["edit", "move", "delete"] {
        fs::write(a.path.join(format!("{name}.md")), name)?;
    }
    fs::write(b.path.join("b.md"), "offline")?;
    engine.refresh(a.id).wait()?;
    let path = a.path.join("edit.md");
    fs::write(&path, "changed")?;
    fs::rename(a.path.join("move.md"), a.path.join("new.md"))?;
    fs::remove_file(a.path.join("delete.md"))?;
    fs::write(a.path.join("add.md"), "added")?;
    fs::rename(&b.path, dir.path().join("away"))?;
    assert!(engine.refresh(a.id).wait().is_err());
    let result = s.search("changed".into(), 10).wait()?;
    assert!(result.incomplete);
    assert_eq!(result.hits.len(), 1);
    assert!(hits(&s, "offline").is_empty() && hits(&s, "delete").is_empty());
    assert_eq!(hits(&s, "move")[0].reference.path, Path::new("new.md"));
    assert_eq!(hits(&s, "added").len(), 1);
    fs::rename(dir.path().join("away"), &b.path)?;
    let (writer, events) = Engine::start(dir.path().join("vaults.json"))?;
    writer.run(|_| Ok(())).wait()?;
    events.try_iter().for_each(drop);
    fs::write(&path, "intermedia")?;
    let (started, received) = mpsc::channel();
    let (resume, paused) = mpsc::channel();
    writer
        .run(move |_| {
            index::BEFORE_PUBLISH.set(Some(Box::new(move || {
                started.send(()).unwrap();
                paused.recv().unwrap();
            })));
            Ok(())
        })
        .wait()?;
    writer.notify(Change::Opened(a.id));
    received
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    assert!(matches!(
        events.recv().unwrap(),
        Progress::Started(Target::Global, Operation::Refresh)
    ));
    let joined = writer.refresh(b.id);
    {
        let _guard = note_mutation();
        fs::write(&path, format!("{}\n\nultimo", "contenido ".repeat(20000)))?;
    }
    writer.notify(Change::Saved(path));
    resume.send(()).unwrap();
    assert!(joined.wait().is_err());
    writer.refresh(a.id).wait()?;
    assert_eq!(
        events
            .try_iter()
            .filter(|e| matches!(e, Progress::Started(_, Operation::Refresh)))
            .count(),
        1
    );
    assert_eq!(hits(&s, "ultimo").len(), 1);
    assert!(hits(&s, "changed").is_empty());
    Ok(())
}

#[test]
fn replacement_rejects_reused_rows_and_preserves_failed_target() -> Result<()> {
    let (dir, a, engine, _) = setup();
    let file = dir.path().join("vaults.json");
    let b = vault(&file, dir.path().join("B"), Scope::Isolated);
    fs::write(b.path.join("Plan.md"), "aislado")?;
    fs::write(b.path.join("Privado.md"), "secreto")?;
    engine.exclude(b.id, "Privado.md".into(), true).wait()?;
    engine.rebuild(b.id).wait()?;
    let s = engine.activate(b.id);
    let old = hits(&s, "aislado").remove(0).reference;
    let pending = s.search("aislado".into(), 1);
    let delivery = s.delivery();
    engine.rebuild(a.id).wait()?;
    assert!(delivery());
    let global = dir.path().join("memory/global.db");
    let data = fs::read(&global)?;
    let db = dir.path().join(format!("memory/isolated/{}.db", b.id));
    fs::write(&db, b"corrupto")?;
    let bad = b.path.join("mal.md");
    fs::write(&bad, [255])?;
    let registry = fs::read(&file)?;
    assert!(engine.rebuild(b.id).wait().is_err());
    assert_eq!(fs::read(&db)?, b"corrupto");
    assert_eq!(fs::read(&file)?, registry);
    fs::remove_file(bad)?;
    let journal = db.with_extension("db-journal");
    fs::write(&journal, b"pendiente")?;
    assert!(engine.rebuild(b.id).wait().is_err());
    assert_eq!(fs::read(&db)?, b"corrupto");
    fs::remove_file(journal)?;
    engine.rebuild(b.id).wait()?;
    assert!(!delivery());
    assert!(matches!(pending.wait(), Err(Error::Stale)));
    assert_eq!(s.review(std::slice::from_ref(&old))?.1, [false]);
    let new = hits(&s, "aislado").remove(0).reference;
    assert_eq!((old.note, old.fragment), (new.note, new.fragment));
    assert!(s.resolve(old).wait()?.is_none());
    assert!(hits(&s, "secreto").is_empty());
    assert_eq!(fs::read(global)?, data);
    Ok(())
}

#[test]
fn fresh_request_does_not_inherit_a_stale_startup_scan() -> Result<()> {
    let (dir, a, engine, s) = setup();
    engine.run(|_| Ok(())).wait()?;
    fs::write(a.path.join("original.md"), "original")?;
    let (send, recv) = mpsc::channel();
    let (ready, started) = mpsc::channel();
    engine
        .run(move |_| {
            index::BEFORE_PUBLISH.set(Some(Box::new(move || {
                ready.send(()).unwrap();
                recv.recv().unwrap();
            })));
            Ok(())
        })
        .wait()?;
    let scan = engine.notify(Change::Registry);
    started
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    let b = vault(
        &dir.path().join("vaults.json"),
        dir.path().join("B"),
        Scope::Global,
    );
    fs::write(b.path.join("new.md"), "incorporada")?;
    let fresh = engine.refresh(a.id);
    send.send(()).unwrap();
    assert!(matches!(scan.wait(), Err(Error::Stale)));
    fresh.wait()?;
    assert_eq!(hits(&s, "incorporada").len(), 1);
    Ok(())
}

#[test]
fn canvas_and_embedded_attachments_stay_out_of_memory() {
    let (_dir, vault, engine, session) = setup();
    fs::write(vault.path.join("Referencia.md"), "testigomarkdown").unwrap();
    fs::write(vault.path.join("Mapa.ycanvas"), r#"{"version":1,"objects":{"x":{"text":"privadocanvas"},"y":{"text":"privadoadjunto.md","data":"data:text/plain;base64,YQ=="}}}"#).unwrap();
    engine.refresh(vault.id).wait().unwrap();
    for rebuild in [false, true] {
        if rebuild {
            engine.rebuild(vault.id).wait().unwrap();
        }
        assert_eq!(hits(&session, "testigomarkdown").len(), 1);
        assert!(hits(&session, "privadocanvas").is_empty());
        assert!(hits(&session, "privadoadjunto").is_empty());
    }
}
