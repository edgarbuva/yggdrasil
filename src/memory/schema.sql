BEGIN IMMEDIATE;
CREATE TABLE index_identity (token BLOB NOT NULL);
INSERT INTO index_identity VALUES (randomblob(16));
CREATE TABLE notas (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 vault TEXT NOT NULL,
 path TEXT NOT NULL,
 revision BLOB NOT NULL,
 UNIQUE(vault,path)
);
CREATE TABLE fragmentos (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 note INTEGER NOT NULL REFERENCES notas(id) ON DELETE CASCADE,
 position INTEGER NOT NULL,
 title TEXT NOT NULL,
 section TEXT NOT NULL,
 start INTEGER NOT NULL,
 body TEXT NOT NULL,
 UNIQUE(note,position)
);
CREATE VIRTUAL TABLE fragmentos_fts USING fts5(
 title, section, body, content='fragmentos', content_rowid='id',
 tokenize='unicode61 remove_diacritics 2', prefix='2 3'
);
CREATE TRIGGER add_fragment AFTER INSERT ON fragmentos BEGIN
 INSERT INTO fragmentos_fts(rowid,title,section,body) VALUES(new.id,new.title,new.section,new.body);
END;
CREATE TRIGGER drop_fragment AFTER DELETE ON fragmentos BEGIN
 INSERT INTO fragmentos_fts(fragmentos_fts,rowid,title,section,body)
 VALUES('delete',old.id,old.title,old.section,old.body);
END;
PRAGMA user_version=1;
COMMIT;
