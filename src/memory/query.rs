use super::*;
use rusqlite::{OptionalExtension, Row};
use std::collections::HashMap;

const FIELDS: &str = "SELECT n.vault,n.id,f.id,n.revision,n.path,f.title,f.section,f.start,f.body FROM fragmentos f JOIN notas n ON n.id=f.note";

fn evidence(
    row: &Row<'_>,
    s: &Session,
    all: &[Vault],
    identity: [u8; 16],
) -> rusqlite::Result<Evidence> {
    let start: usize = row.get(7)?;
    let text: String = row.get(8)?;
    let vault =
        Uuid::parse_str(&row.get::<_, String>(0)?).map_err(|_| rusqlite::Error::InvalidQuery)?;
    let version = |id| {
        all.iter()
            .find(|v| v.id == id)
            .map(|v| v.scope_version)
            .ok_or(rusqlite::Error::InvalidQuery)
    };
    let reference = Reference {
        identity,
        vault,
        scope_version: version(vault)?,
        owner_version: version(s.vault)?,
        note: row.get(1)?,
        fragment: row.get(2)?,
        revision: row.get(3)?,
        path: PathBuf::from(row.get::<_, String>(4)?),
        session: (s.generation, s.vault),
        engine: s.engine.id,
    };
    Ok(Evidence {
        reference,
        title: row.get(5)?,
        section: row.get(6)?,
        range: start..start.saturating_add(text.len()),
        text,
    })
}

struct Validation<'a> {
    identity: [u8; 16],
    all: &'a [Vault],
    t: Target,
    session: &'a Session,
    revisions: HashMap<(Uuid, PathBuf), Option<[u8; 32]>>,
}
impl Validation<'_> {
    fn valid_note(&mut self, vault: Uuid, path: PathBuf, revision: [u8; 32]) -> bool {
        if target(self.all, vault).ok() != Some(self.t) {
            return false;
        }
        let Some(v) = self.all.iter().find(|v| v.id == vault) else {
            return false;
        };
        let key = (v.id, path.clone());
        if let Some(hash) = self.revisions.get(&key) {
            return hash.as_ref() == Some(&revision);
        }
        let hash = index::source(self.all, v, &path).map(|s| digest(&s));
        self.revisions.insert(key, hash);
        if hash != Some(revision) {
            if relative(&path) && v.path.is_dir() {
                self.session
                    .engine
                    .notify(Change::Saved(v.path.join(&path)));
            }
            return false;
        }
        true
    }
}

impl Store {
    fn query<T>(
        &self,
        s: &Session,
        action: impl FnOnce(&Connection, &mut Validation) -> Result<T>,
    ) -> Result<T> {
        let all = storage::load(&self.file)?;
        let t = target(&all, s.vault)?;
        let db = self.read_db(t)?;
        let snapshot = scoped(t, db.unchecked_transaction().map_err(Error::from))?;
        let mut check = Validation {
            identity: scoped(t, index::identity(&snapshot))?,
            all: &all,
            t,
            session: s,
            revisions: HashMap::new(),
        };

        let out = scoped(t, action(&snapshot, &mut check))?;
        drop(snapshot);
        let (_lock, current) = storage::locked_vaults(&self.file)?;
        // A different vault changing scope cannot invalidate unrelated
        // results. Changes to roots still require rechecking nested notes.
        let roots = |v: &Vault| (v.id, v.path.clone());
        if all != current
            && (!all.iter().map(roots).eq(current.iter().map(roots))
                || all.iter().any(|v| {
                    (v.id == s.vault || check.revisions.keys().any(|(id, _)| *id == v.id))
                        && !current.contains(v)
                }))
        {
            return Err(Error::Stale);
        }
        s.check()?;
        Ok(out)
    }
    pub(super) fn search(&self, s: &Session, text: &str, limit: usize) -> Result<Results> {
        self.query(s, |db, check| {
            let status = s.engine.status(check.t);
            let mut out = Results {
                target: check.t,
                hits: vec![],
                incomplete: status
                    .scan
                    .as_ref()
                    .is_some_and(|r| r.phase == Phase::Failed)
                    || check.all.iter().any(|v| {
                        target(check.all, v.id).ok() == Some(check.t)
                            && (fs::read_dir(&v.path).is_err()
                                || status.writes.get(&v.id) == Some(&Phase::Failed)
                                || status
                                    .scan
                                    .as_ref()
                                    .and_then(|r| r.counts.get(&v.id))
                                    .is_some_and(|(_, ok)| !ok))
                    }),
            };
            // Quote each term so punctuation and FTS operators remain literal input.
            let terms = text
                .split(|c: char| !c.is_alphanumeric())
                .filter(|p| !p.is_empty())
                .map(|p| format!(r#""{p}"*"#))
                .collect::<Vec<_>>()
                .join(" AND ");
            if terms.is_empty() || limit == 0 {
                return Ok(out);
            }

            db.execute_batch("CREATE TEMP TABLE allowed(vault TEXT PRIMARY KEY)")?;
            for v in check
                .all
                .iter()
                .filter(|v| target(check.all, v.id).ok() == Some(check.t))
            {
                db.execute("INSERT INTO allowed VALUES(?)", [v.id.to_string()])?;
            }
            // Filter matching notes before ranking. A revoked or stale candidate
            // must not consume the requested limit or contribute a returned count.
            db.execute_batch("CREATE TEMP TABLE eligible(note INTEGER PRIMARY KEY)")?;
            let mut candidates = db.prepare(
                "SELECT DISTINCT n.vault,n.id,n.revision,n.path
                 FROM fragmentos_fts JOIN fragmentos f ON f.id=fragmentos_fts.rowid
                 JOIN notas n ON n.id=f.note JOIN allowed a ON a.vault=n.vault
                 WHERE fragmentos_fts MATCH ?",
            )?;
            let mut rows = candidates.query([&terms])?;
            let mut admit = db.prepare("INSERT INTO eligible VALUES(?)")?;
            while let Some(row) = rows.next()? {
                s.check()?;
                let vault =
                    Uuid::parse_str(&row.get::<_, String>(0)?).map_err(|_| Error::Denied)?;
                let note: i64 = row.get(1)?;
                let path = PathBuf::from(row.get::<_, String>(3)?);
                if !index::allowed(check.all, vault, &path) {
                    continue;
                }
                if check.valid_note(vault, path, row.get(2)?) {
                    admit.execute([note])?;
                } else {
                    out.incomplete = true;
                }
            }
            let sql = format!(
                "{FIELDS} JOIN eligible a ON a.note=n.id
                 JOIN fragmentos_fts ON fragmentos_fts.rowid=f.id
                 WHERE fragmentos_fts MATCH ?
                 ORDER BY bm25(fragmentos_fts,8,4,1), n.id,f.position"
            );
            let mut stmt = db.prepare(&sql)?;
            for row in stmt.query_map([terms], |r| evidence(r, s, check.all, check.identity))? {
                s.check()?;
                let e = row?;
                out.hits.push(Hit {
                    reference: e.reference,
                    title: e.title,
                    section: e.section,
                    excerpt: e.text.chars().take(240).collect(),
                });
                if out.hits.len() == limit {
                    break;
                }
            }
            Ok(out)
        })
    }
    pub(super) fn context(&self, s: &Session, refs: Vec<Reference>) -> Result<Context> {
        self.query(s, |db, check| {
            let mut stmt =
                db.prepare(&format!("{FIELDS} WHERE f.id=? AND n.id=? AND n.vault=?"))?;
            let total = refs.len();
            let mut fragments = vec![];
            for r in refs {
                if r.engine != s.engine.id
                    || r.session != (s.generation, s.vault)
                    || target(check.all, r.vault).ok() != Some(check.t)
                {
                    continue;
                }
                if let Some(e) = stmt
                    .query_row(params![r.fragment, r.note, r.vault.to_string()], |row| {
                        evidence(row, s, check.all, check.identity)
                    })
                    .optional()?
                    && e.reference == r
                    && check.valid_note(r.vault, r.path, r.revision)
                {
                    fragments.push(e);
                }
            }
            Ok(Context {
                omitted: total - fragments.len(),
                fragments,
            })
        })
    }
}
