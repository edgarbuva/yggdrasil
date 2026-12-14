use super::{Detail, PAGE, ScrollHandle, Search, memory};
use std::{fs, path::Path};
use yggdrasil::storage::{self, Scope, Vault};

#[test]
fn stale_responses_cannot_replace_newer_or_cleared_queries() {
    let mut s = Search::default();
    let first = s.begin("uno").unwrap();
    let second = s.begin("dos").unwrap();
    s.complete(second, Err(memory::Error::Stopped));
    s.complete(first, Err(memory::Error::Denied));
    assert!(matches!(s.result, Some(Err(memory::Error::Stopped))));
    let third = s.begin("á").unwrap();
    assert!(s.begin(" --- !").is_none());
    s.complete(third, Err(memory::Error::Stopped));
    assert!(s.result.is_none() && !s.pending);
}
fn fixture() -> memory::Result<(tempfile::TempDir, memory::Engine, Vec<Vault>)> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("vaults.json");
    let mut vaults = vec![];
    for (name, scope, decision) in [
        ("Trabajo", Scope::Global, "aprobado"),
        ("Estudios", Scope::Global, "descartado"),
        ("Cliente A", Scope::Isolated, "privado"),
        ("Cliente B", Scope::Isolated, "secreto"),
    ] {
        let v = Vault::new(dir.path().join(name), scope);
        fs::create_dir_all(&v.path)?;
        fs::write(
            v.path.join("Plan.md"),
            format!("# Configuración\n\nPostgreSQL {decision}"),
        )?;
        storage::register(&file, &v)?;
        vaults.push(v);
    }
    let (engine, _) = memory::Engine::start(file)?;
    Ok((dir, engine, vaults))
}

fn query(s: &memory::Session, q: &str, limit: usize) -> Search {
    let mut state = Search::default();
    let revision = state.begin(q).unwrap();
    state.limit = limit;
    state.complete(revision, s.search(q.to_owned(), limit + 1).wait());
    state
}

#[test]
fn lookup_matrix_keeps_fts_order_and_literal_evidence() -> memory::Result<()> {
    let (_dir, engine, vaults) = fixture()?;
    for (i, expected) in [(0, vec![0, 1]), (1, vec![0, 1]), (2, vec![2]), (3, vec![3])] {
        let session = engine.activate(vaults[i].id);
        let access = session.access()?;
        for term in [
            "postgre",
            "configuracion postgre",
            "Configuración PostgreSQL",
        ] {
            let state = query(&session, term, PAGE);
            let hits = &state.results().unwrap().hits;
            let names = hits
                .iter()
                .map(|h| access.name(h.reference.vault).unwrap())
                .collect::<Vec<_>>();
            println!(
                "{} · {term} → {names:?}",
                access.name(access.owner).unwrap()
            );
            assert_eq!(hits.len(), expected.len());
            for (hit, &j) in hits.iter().zip(&expected) {
                assert_eq!(hit.reference.vault, vaults[j].id);
                assert_eq!(hit.reference.path, Path::new("Plan.md"));
                assert_eq!(hit.title, "Plan");
                assert_eq!(hit.section, "Configuración");
                let evidence = session.resolve(hit.reference.clone()).wait()?.unwrap();
                assert_eq!(evidence.text, hit.excerpt);
                assert_eq!(
                    evidence.text,
                    fs::read_to_string(vaults[j].path.join("Plan.md"))?
                        .lines()
                        .last()
                        .unwrap()
                );
            }
        }
        assert!(
            query(&session, "ausente", PAGE)
                .results()
                .unwrap()
                .hits
                .is_empty()
        );
    }
    Ok(())
}

#[test]
fn review_removes_only_missing_detail_and_retry_recovers_index() -> memory::Result<()> {
    let (dir, engine, vaults) = fixture()?;
    let s = engine.activate(vaults[0].id);
    let mut state = query(&s, "postgre", PAGE);
    let refs = state
        .results()
        .unwrap()
        .hits
        .iter()
        .map(|h| h.reference.clone())
        .collect::<Vec<_>>();
    state.detail = Some(Detail {
        reference: refs[0].clone(),
        text: Some(s.resolve(refs[0].clone()).wait()?.unwrap().text),
        scroll: ScrollHandle::new(),
    });
    fs::remove_file(vaults[0].path.join("Plan.md"))?;
    let (_, valid) = s.review(&refs)?;
    let mut valid = valid.into_iter();
    state.retain(|_| valid.next().unwrap());
    assert!(state.detail.is_none());
    let results = state.results().unwrap();
    assert!(results.incomplete);
    assert_eq!(results.hits.len(), 1);
    assert_eq!(results.hits[0].reference, refs[1]);
    let db = dir.path().join("memory/global.db");
    let backup = db.with_extension("backup");
    fs::rename(&db, &backup)?;
    assert!(matches!(
        query(&s, "postgre", PAGE).result,
        Some(Err(memory::Error::Unavailable(..)))
    ));
    fs::rename(backup, db)?;
    assert_eq!(
        query(&s, "descartado", PAGE).results().unwrap().hits.len(),
        1
    );
    Ok(())
}

#[test]
fn more_results_preserve_the_prefix_and_show_each_hit_once() -> memory::Result<()> {
    let (_dir, engine, vaults) = fixture()?;
    let v = &vaults[2];
    let s = engine.activate(v.id);
    for count in [PAGE, PAGE + 1] {
        let text = (0..count)
            .map(|i| format!("hallazgo {i}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        fs::write(v.path.join("Plan.md"), text)?;
        engine.refresh(v.id).wait()?;
        let first = query(&s, "hallazgo", PAGE);
        assert_eq!(first.more, count > PAGE);
        let full = query(&s, "hallazgo", PAGE * 2);
        assert!(!full.more);
        let all = &full.results().unwrap().hits;
        assert_eq!(all.len(), count);
        assert_eq!(first.results().unwrap().hits.len(), PAGE);
        for (i, h) in all.iter().enumerate() {
            assert_eq!(h.excerpt.trim(), format!("hallazgo {i}"));
            if i < PAGE {
                assert_eq!(first.results().unwrap().hits[i].reference, h.reference);
            }
        }
    }
    Ok(())
}

#[test]
fn forgetting_a_global_source_rejects_already_computed_results() -> memory::Result<()> {
    let (dir, engine, vaults) = fixture()?;
    let session = engine.activate(vaults[0].id);
    let access = session.access()?;
    let mut state = Search::default();
    let rev = state.begin("postgre").unwrap();
    let waiting = session.search("postgre".into(), PAGE).wait()?;
    assert_eq!(waiting.hits.len(), 2);
    let records = storage::forget(&dir.path().join("vaults.json"), &vaults[1].path)?;
    state.refresh_access(&access, &session.registered_access(&records)?);
    state.complete(rev, Ok(waiting));
    assert!(matches!(state.result, Some(Err(memory::Error::Stale))));
    let again = query(&session, "postgre", PAGE);
    assert_eq!(again.results().unwrap().hits.len(), 1);
    Ok(())
}

#[test]
fn selection_tracks_references_across_searches() -> memory::Result<()> {
    let (_dir, engine, vaults) = fixture()?;
    let s = engine.activate(vaults[0].id);
    let mut chosen = super::Selection::default();
    for term in ["aprobado", "aprobado", "descartado"] {
        let search = query(&s, term, PAGE);
        chosen.add(search.results().unwrap().hits[0].reference.clone());
    }
    assert_eq!(chosen.refs.len(), 2);
    assert_eq!(chosen.refs[0].vault, vaults[0].id);
    chosen.preview = Some(s.context(chosen.refs.clone()).wait()?.fragments);
    fs::remove_file(vaults[0].path.join("Plan.md"))?;
    let mut valid = s.review(&chosen.refs)?.1.into_iter();
    chosen.retain(|_| valid.next().unwrap());
    assert_eq!(chosen.preview.unwrap()[0].reference.vault, vaults[1].id);
    Ok(())
}

#[test]
fn clipboard_is_untouched_on_omissions_and_failure_can_retry() -> memory::Result<()> {
    let (_dir, engine, vaults) = fixture()?;
    let session = engine.activate(vaults[0].id);
    let access = session.access()?;
    let mut s = super::Selection::default();
    for hit in session.search("PostgreSQL".into(), 10).wait()?.hits {
        s.add(hit.reference);
    }
    let mut clipboard = "previo".to_string();
    fs::remove_file(vaults[0].path.join("Plan.md"))?;
    let partial = session.context(s.refs.clone()).wait()?;
    assert_eq!(partial.omitted, 1);
    s.finish(partial, None, |_| panic!("partial write"));
    assert!(s.message.as_ref().unwrap().contains('1'));
    assert_eq!(s.refs.len(), 1);
    for success in [false, true] {
        let valid = session.context(s.refs.clone()).wait()?;
        let text = super::selection::citations(&access, &valid.fragments)?;
        s.finish(valid, Some(text), |text| {
            if success {
                clipboard = text.to_owned();
            }
            success
        });
        if !success {
            assert_eq!(clipboard, "previo");
            assert!(s.message.as_ref().unwrap().contains("Vuelve"));
        }
    }
    assert!(clipboard.contains("Estudios · Plan.md"));
    assert!(clipboard.contains("PostgreSQL descartado"));
    let before = clipboard.clone();
    fs::remove_file(vaults[1].path.join("Plan.md"))?;
    s.finish(session.context(s.refs.clone()).wait()?, None, |_| {
        panic!("empty write")
    });
    assert_eq!(clipboard, before);
    assert!(s.refs.is_empty());
    Ok(())
}

#[test]
fn citations_match_exact_saved_bytes_across_sessions() -> memory::Result<()> {
    let (_dir, engine, vaults) = fixture()?;
    let local = "🍂\r\n\r\nDecisión técnica\r\nsegunda línea\r\n\r\nIgual";
    let remote = "# Plan\r\n\r\nPrimero\r\n\r\n# Plan\r\n\r\nPendiente 🦀\r\n\r\nIgual";
    let a = vaults[0].path.join("Origen.md");
    let b = vaults[1].path.join("Destino.md");
    fs::write(&a, local)?;
    fs::write(&b, remote)?;
    engine.refresh(vaults[0].id).wait()?;
    let session = engine.activate(vaults[0].id);
    let mut selected = super::Selection::default();
    for term in ["pendiente", "decisión", "igual"] {
        for hit in session.search(term.into(), 10).wait()?.hits {
            selected.add(hit.reference);
        }
    }
    assert_eq!(selected.refs.len(), 4);
    let context = session.context(selected.refs.clone()).wait()?;
    assert_eq!(context.omitted, 0);
    let markdown = super::selection::citations(&session.access()?, &context.fragments)?;
    assert!(markdown.contains("Estudios · Destino.md · Plan"));
    assert!(markdown.contains("Trabajo · Origen.md"));
    assert!(!markdown.contains(vaults[0].path.to_string_lossy().as_ref()));
    assert_eq!(markdown.matches("Igual").count(), 2);
    let mut remaining = markdown.as_str();
    for e in context.fragments {
        let saved = if e.reference.vault == vaults[0].id {
            local
        } else {
            remote
        };
        let location = if e.reference.vault == vaults[0].id {
            session.locate(e.reference.clone())?.unwrap()
        } else {
            let (_, dest) = session.destination(e.reference.clone())?.unwrap();
            session.preview_arrival(dest)?.unwrap()
        };
        assert_eq!(location.evidence.range, e.range);
        assert_eq!(location.source, saved);
        let range = super::jump::editor_range(saved, &location.source, &e).unwrap();
        assert_eq!(&saved[range], e.text);
        assert!(super::jump::editor_range(&format!("{saved} borrador"), saved, &e).is_none());
        remaining = remaining.split_once(&e.text).unwrap().1;
    }
    assert_eq!(fs::read(&a)?, local.as_bytes());
    assert_eq!(fs::read(&b)?, remote.as_bytes());
    let (_, dest) = session.destination(selected.refs[0].clone())?.unwrap();
    fs::write(&b, "revisión distinta")?;
    assert!(session.preview_arrival(dest)?.is_none());
    assert_eq!(session.context(selected.refs).wait()?.omitted, 2);
    Ok(())
}

#[test]
fn markdown_fences_and_metadata_cannot_change_the_literal() -> memory::Result<()> {
    let (_dir, engine, vaults) = fixture()?;
    let session = engine.activate(vaults[0].id);
    let access = session.access()?;
    let mut e = session
        .resolve(
            session
                .search("aprobado".into(), 1)
                .wait()?
                .hits
                .remove(0)
                .reference,
        )
        .wait()?
        .unwrap();
    e.text = "~~~\r\n```\r\n~~~".into();
    e.section = "![imagen](url)".into();
    let quote =
        |item: &memory::Evidence| super::selection::citations(&access, std::slice::from_ref(item));
    let md = quote(&e)?;
    assert!(md.ends_with(&format!("````\n{}\n````", e.text)));
    assert!(!md.contains("![imagen]"));
    e.section.push('\0');
    assert!(quote(&e).is_err());
    Ok(())
}

/// Run alone on a desktop with a graphics backend. The window stays hidden.
#[test]
#[ignore = "requires a graphical desktop and a dedicated GPUI event loop"]
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn cancel_global_jump_in_workspace() {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let (_dir, engine, vaults) = fixture().unwrap();
    let vault = vaults[0].clone();
    let path = vault.path.join("Plan.md");
    let saved = fs::read_to_string(&path).unwrap();
    let session = engine.activate(vault.id);
    let mut search = query(&session, "descartado", PAGE);
    let reference = search.results().unwrap().hits[0].reference.clone();
    search.detail = Some(Detail {
        reference,
        text: Some("PostgreSQL descartado".into()),
        scroll: ScrollHandle::new(),
    });
    // A valid external edit now merges or gets a conflict copy. An unreadable
    // revision still requires a decision before leaving the workspace.
    fs::write(&path, [0xff]).unwrap();
    let origin = vault.id;
    let destination = vaults[1].id;
    let original_path = path.clone();
    let completed = Arc::new(AtomicBool::new(false));
    let done = completed.clone();
    gpui_platform::application()
        .with_assets(crate::assets::Assets)
        .run(move |cx| {
            theme::init(cx);
            motion::sync(cx);
            let opening = cx.open_window(
                WindowOptions {
                    show: false,
                    focus: false,
                    ..Default::default()
                },
                move |_, cx| {
                    cx.new(|cx| Workspace::new(vault, vec![], cx.focus_handle(), 264., false))
                },
            );
            cx.spawn(async move |cx| {
                let handle = opening.await.unwrap();
                handle
                    .update(cx, |v, w, cx| {
                        v.install(0, path.clone(), Ok(saved.clone()), false, w, cx);
                        let editor = v.panes.current().editor.clone().unwrap();
                        editor.update(cx, |e, cx| e.sync("borrador".into(), cx));
                        v.start_lookup(Some(session), w, cx);
                        let l = v.lookup.as_mut().unwrap();
                        l.field.update(cx, |e, cx| e.sync("descartado".into(), cx));
                        l.search = search;
                        v.open_fragment(w, cx);
                        assert!(v.editing.leaving.is_some());
                    })
                    .unwrap();
                let mut retried = false;
                for _ in 0..200 {
                    cx.background_executor()
                        .timer(Duration::from_millis(25))
                        .await;
                    if handle
                        .update(cx, |v, w, cx| {
                            if retried {
                                if v.vault.id != destination {
                                    return false;
                                }
                                assert!(v.lookup.is_none());
                                let editor = v.panes.current().editor.as_ref().unwrap().read(cx);
                                assert_eq!(
                                    editor.highlighted_text(),
                                    Some("PostgreSQL descartado")
                                );
                                return true;
                            }
                            if v.editing.pending.is_none() {
                                return false;
                            }
                            assert!(v.edit_key(&Keystroke::parse("escape").unwrap(), w, cx));
                            assert!(v.editing.pending.is_none());
                            assert_eq!(v.vault.id, origin);
                            assert_eq!(
                                v.panes
                                    .current()
                                    .editor
                                    .as_ref()
                                    .unwrap()
                                    .read(cx)
                                    .content
                                    .as_ref(),
                                "borrador"
                            );
                            let l = v.lookup.as_ref().unwrap();
                            assert_eq!(l.field.read(cx).content.as_ref(), "descartado");
                            assert!(l.search.detail.is_some());
                            assert_eq!(fs::read(&path).unwrap(), [0xff]);
                            fs::write(&path, &saved).unwrap();
                            v.open_fragment(w, cx);
                            assert!(v.editing.pending.is_some());
                            v.retry_exit(w, cx);
                            retried = true;
                            false
                        })
                        .unwrap()
                    {
                        done.store(true, Ordering::SeqCst);
                        break;
                    }
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    assert!(completed.load(Ordering::SeqCst));
    assert_eq!(fs::read_to_string(original_path).unwrap(), "borrador");
}

#[test]
fn committed_rule_revokes_foreign_hits_selection_and_queued_copy() -> memory::Result<()> {
    let (_dir, engine, vaults) = fixture()?;
    let session = engine.activate(vaults[0].id);
    let old = session.access()?;
    let mut search = query(&session, "PostgreSQL", PAGE);
    let mut selected = super::Selection::default();
    for h in &search.results().unwrap().hits {
        selected.add(h.reference.clone())
    }
    let foreign = selected
        .refs
        .iter()
        .find(|r| r.vault == vaults[1].id)
        .unwrap()
        .clone();
    search.detail = Some(Detail {
        reference: foreign.clone(),
        text: Some("descartado".into()),
        scroll: ScrollHandle::new(),
    });
    let delivery = session.delivery();
    selected.preview = Some(session.context(selected.refs.clone()).wait()?.fragments);
    let mut pending = Search::default();
    let rev = pending.begin("descartado").unwrap();
    let late = session.search("descartado".into(), PAGE).wait()?;
    let (all, purge) = engine
        .exclude(foreign.vault, foreign.path.clone(), true)
        .persisted()?;
    assert!(!delivery());
    let access = session.registered_access(&all)?;
    search.refresh_access(&old, &access);
    selected.retain(|r| access.includes(r));
    pending.refresh_access(&old, &access);
    pending.complete(rev, Ok(late));
    assert!(pending.results().is_none());
    assert!(search.detail.is_none());
    assert_eq!(search.results().unwrap().hits.len(), 1);
    assert_eq!(selected.refs.len(), 1);
    let preview = selected.preview.unwrap();
    assert_eq!(preview.len(), 1);
    assert_eq!(preview[0].reference.vault, vaults[0].id);
    assert!(session.resolve(foreign.clone()).wait()?.is_none());
    assert!(session.context(vec![foreign]).wait()?.fragments.is_empty());
    purge.wait()
}

#[test]
fn maintenance_matrix() -> memory::Result<()> {
    let (dir, engine, v) = fixture()?;
    let owner = v[0].id;
    let a = v[0].path.join("Plan.md");
    let b = v[1].path.join("Plan.md");
    fs::write(&a, "# Decisión\n\nPostgreSQL aprobado\n\nRepetido")?;
    fs::write(
        &b,
        "# Alternativa\n\nPostgreSQL descartado\n\nRepetido\n\n# Seguimiento\n\nPendiente validar respaldo",
    )?;
    fs::write(v[1].path.join("Privada.md"), "PostgreSQL confidencial")?;
    engine.exclude(v[1].id, "Privada.md".into(), true).wait()?;
    engine.refresh(owner).wait()?;
    let mut text = fs::read_to_string(&a)?;
    text.push_str(&"\n\nAnexo de pruebas sin coincidencias.".repeat(5000));
    fs::write(&a, &text)?;
    let start = std::time::Instant::now();
    engine.refresh(owner).wait()?;
    eprintln!(
        "edición {} bytes, actualización {:?}",
        text.len(),
        start.elapsed()
    );
    let total = text.len() + fs::read(&b)?.len();
    let session = engine.activate(owner);
    let check = || -> memory::Result<String> {
        let mut selection = super::Selection::default();
        for (query, count) in [
            ("PostgreSQL", 2),
            ("pendiente validar", 1),
            ("motor elegido", 0),
            ("calendario lunar", 0),
            ("confidencial", 0),
            ("repetido", 2),
        ] {
            let results = session.search(query.into(), 10).wait()?;
            assert_eq!(results.hits.len(), count, "{query}");
            for hit in results.hits {
                if query != "repetido" {
                    selection.add(hit.reference);
                }
            }
        }
        let context = session.context(selection.refs).wait()?;
        assert_eq!(context.omitted, 0);
        let mut items = context.fragments;
        items.sort_by_key(|e| e.section.clone());
        assert_eq!(
            items.iter().map(|e| e.section.as_str()).collect::<Vec<_>>(),
            ["Alternativa", "Decisión", "Seguimiento"]
        );
        for e in &items {
            let loc = if e.reference.vault == owner {
                session.locate(e.reference.clone())?.unwrap()
            } else {
                let (_, dest) = session.destination(e.reference.clone())?.unwrap();
                session.preview_arrival(dest)?.unwrap()
            };
            let range = super::jump::editor_range(&loc.source, &loc.source, e).unwrap();
            assert_eq!(&loc.source[range], e.text);
        }
        let md = super::selection::citations(&session.access()?, &items)?;
        eprintln!("3/3 aperturas, citas {} bytes de {total}", md.len());
        assert!(md.len() < total);
        Ok(md)
    };
    let before = check()?;
    let bad = v[0].path.join("Error.md");
    fs::write(&bad, [255])?;
    assert!(engine.rebuild(owner).wait().is_err());
    assert_eq!(check()?, before);
    fs::remove_file(bad)?;
    engine.rebuild(owner).wait()?;
    assert_eq!(check()?, before);
    let global = dir.path().join("memory/global.db");
    let bytes = fs::read(&global)?;
    for (vault, term) in [(&v[2], "privado"), (&v[3], "secreto")] {
        let s = engine.activate(vault.id);
        let path = dir.path().join(format!("memory/isolated/{}.db", vault.id));
        fs::write(path, b"CORRUPTO")?;
        assert!(s.search("PostgreSQL".into(), 10).wait().is_err());
        engine.rebuild(vault.id).wait()?;
        let result = s.search("PostgreSQL".into(), 10).wait()?;
        assert_eq!(result.hits.len(), 1);
        assert!(
            s.resolve(result.hits[0].reference.clone())
                .wait()?
                .unwrap()
                .text
                .contains(term)
        );
        assert_eq!(fs::read(&global)?, bytes);
    }
    Ok(())
}
