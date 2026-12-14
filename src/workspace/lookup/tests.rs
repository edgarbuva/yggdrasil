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
