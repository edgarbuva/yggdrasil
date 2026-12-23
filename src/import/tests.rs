use super::{Origin, Outcome, Progress, archive::Source, clean, detect, enml, evernote, run, tag};
use flate2::{Compression, Crc, write::DeflateEncoder};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

struct Bench {
    _dir: tempfile::TempDir,
    root: PathBuf,
    from: PathBuf,
}

fn bench() -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (root, from) = (base.join("Rama"), base.join("Origen"));
    fs::create_dir(&root).unwrap();
    fs::create_dir(&from).unwrap();
    Bench {
        _dir: dir,
        root,
        from,
    }
}

fn put(root: &Path, path: &str, text: impl AsRef<[u8]>) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn go(root: &Path, source: &Path) -> io::Result<Outcome> {
    run(root, source, &Progress::default())
}

fn read(out: &Outcome, path: &str) -> String {
    fs::read_to_string(out.folder.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Un ZIP con lo justo: cada archivo comprimido y el índice.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut index) = (Vec::new(), Vec::new());
    for (i, (name, bytes)) in files.iter().enumerate() {
        let mut crc = Crc::new();
        crc.update(bytes);
        // Uno sí y otro no, para probar las dos maneras.
        let (method, data) = if i % 2 == 0 {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(bytes).unwrap();
            (8u16, encoder.finish().unwrap())
        } else {
            (0, bytes.to_vec())
        };
        let mut shared = Vec::new();
        shared.extend(20u16.to_le_bytes());
        shared.extend(0x800u16.to_le_bytes());
        shared.extend(method.to_le_bytes());
        shared.extend([0; 4]);
        shared.extend(crc.sum().to_le_bytes());
        shared.extend((data.len() as u32).to_le_bytes());
        shared.extend((bytes.len() as u32).to_le_bytes());
        shared.extend((name.len() as u16).to_le_bytes());
        shared.extend(0u16.to_le_bytes());
        index.extend(b"PK\x01\x02\x14\x00");
        index.extend(&shared);
        index.extend([0; 10]);
        index.extend((out.len() as u32).to_le_bytes());
        index.extend(name.as_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(&shared);
        out.extend(name.as_bytes());
        out.extend(data);
    }
    let start = out.len() as u32;
    out.extend(&index);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend([(files.len() as u16).to_le_bytes(); 2].concat());
    out.extend((index.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0; 2]);
    out
}

#[test]
fn obsidian_keeps_its_folders_and_its_links() {
    let b = bench();
    put(&b.root, "Plan.md", "el mío\n");
    put(&b.from, ".obsidian/app.json", "{}");
    put(&b.from, ".trash/Vieja.md", "borrada");
    put(
        &b.from,
        "Diario/Hoy.md",
        "---\nup: \"[[Plan]]\"\n---\nVe a [[Plan]], [[Plan#Meta|la meta]] y [[Trabajo/Lista]].\n\n\
         ![[foto uno.png|300]]\n\n![[Plan]]\n\n[la lista](../Trabajo/Lista.md) y [web](https://a.es/b.md)\n\n\
         `[[Plan]]` y [[No existe]] y [[informe.pdf]]\n\n> [!note] Ojo\n",
    );
    put(
        &b.from,
        "Trabajo/Plan.md",
        "Con ![x](../Fotos/foto%20uno.png)\n",
    );
    put(&b.from, "Trabajo/Lista.md", "[[#Aquí]]\n");
    put(&b.from, "Fotos/foto uno.png", b"\x89PNG");
    put(&b.from, "informe.pdf", "pdf");
    put(
        &b.from,
        "Mapa.canvas",
        r#"{"nodes":[{"id":"a","type":"file","file":"Trabajo/Plan.md"}],"edges":[]}"#,
    );
    assert_eq!(detect(&b.from).unwrap(), Origin::Obsidian);
    let out = go(&b.root, &b.from).unwrap();
    assert_eq!((out.notes, out.files, out.failed), (3, 3, 0));
    assert_eq!(out.folder, b.root.join("Importado de Obsidian"));
    let today = read(&out, "Diario/Hoy.md");
    // «Plan» ya era una hoja de la rama: el enlace dice cuál de las dos es.
    assert!(
        today.contains("Ve a [[Trabajo/Plan|Plan]], [[Trabajo/Plan#Meta|la meta]]"),
        "{today}"
    );
    assert!(
        today.contains("![foto uno](<../Fotos/foto uno.png>)"),
        "{today}"
    );
    assert!(today.contains("![[Trabajo/Plan]]"), "{today}");
    assert!(
        today.contains("[[Lista|la lista]] y [web](https://a.es/b.md)"),
        "{today}"
    );
    assert!(
        today.contains("`[[Plan]]` y [[No existe]] y [informe.pdf](../informe.pdf)"),
        "{today}"
    );
    // Lo que ya estaba bien no se toca.
    assert_eq!(
        read(&out, "Trabajo/Plan.md"),
        "Con ![x](../Fotos/foto%20uno.png)\n"
    );
    assert_eq!(read(&out, "Trabajo/Lista.md"), "[[#Aquí]]\n");
    assert!(read(&out, "Mapa.canvas").contains("Importado de Obsidian/Trabajo/Plan.md"));
    assert!(!out.folder.join(".trash").exists() && !out.folder.join(".obsidian").exists());
    assert_eq!(
        fs::read_to_string(b.root.join("Plan.md")).unwrap(),
        "el mío\n"
    );
    let report = fs::read_to_string(&out.report).unwrap();
    assert!(
        report.contains("- 3 hojas\n- 3 archivos adjuntos"),
        "{report}"
    );
    assert!(report.contains("«No existe», en «Hoy»") && report.contains("se ven como citas: 1"));

    // Otra vez: otra carpeta, sin tocar la primera.
    let again = go(&b.root, &b.from).unwrap();
    assert_eq!(again.folder, b.root.join("Importado de Obsidian 2"));
    assert!(read(&again, "Diario/Hoy.md").contains("[["));
    assert_eq!(read(&out, "Diario/Hoy.md"), today);
}

#[test]
fn notion_pages_lose_their_ids_and_tables_become_bases() {
    let b = bench();
    let id = |n: u32| format!("{n:032x}");
    let page = format!(
        "# Tareas de casa\n\nVe a [Pintar](Tareas/Pintar%20{}.md)\n\n<aside>\n💡 Ojo\n</aside>\n",
        id(2)
    );
    let row = "# Pintar\n\nEstado: Hecho\nFecha: March 3, 2026 3:30 PM\nPagado: Yes\nTags: casa, fin de semana\nHoras: 4\n\nTexto: normal\n\n![Untitled](Pintar/Untitled.png)\n";
    let names = [
        format!("Export-abc/Casa {}.md", id(1)),
        format!("Export-abc/Tareas {}.csv", id(3)),
        format!("Export-abc/Tareas {}_all.csv", id(3)),
        format!("Export-abc/Tareas/Pintar {}.md", id(2)),
        "Export-abc/Tareas/Pintar/Untitled.png".to_owned(),
    ];
    let csv = "\u{feff}Name,Estado,Fecha,Pagado,Tags,Horas\nPintar,Hecho\n".as_bytes();
    let inner = zip(&[
        (&names[0], page.as_bytes()),
        (&names[1], csv),
        (&names[2], csv),
        (&names[3], row.as_bytes()),
        (&names[4], b"\x89PNG"),
    ]);
    let file = b.from.join("Export.zip");
    fs::write(&file, zip(&[("ExportBlock-x-Part-1.zip", &inner)])).unwrap();
    assert_eq!(detect(&file).unwrap(), Origin::Notion);
    let out = go(&b.root, &file).unwrap();
    assert_eq!((out.notes, out.files, out.failed), (2, 3, 0));
    assert_eq!(
        read(&out, "Casa.md"),
        "---\ntitle: Tareas de casa\n---\nVe a [[Pintar]]\n\n> 💡 Ojo\n"
    );
    let row = read(&out, "Tareas/Pintar.md");
    assert_eq!(
        row,
        "---\nEstado: Hecho\nFecha: 2026-03-03T15:30\nPagado: true\nTags: [casa, fin-de-semana]\nHoras: 4\n---\n\
         Texto: normal\n\n![Untitled](Pintar/Untitled.png)\n"
    );
    let base = read(&out, "Tareas.base");
    assert!(
        base.contains("Importado de Notion/Tareas") && base.contains("Horas"),
        "{base}"
    );
    assert!(out.folder.join("Tareas.csv").exists());
}

#[test]
fn notion_html_says_how_to_export_again() {
    let b = bench();
    put(&b.from, &format!("Casa {:032x}.html", 7), "<p>");
    let error = go(&b.root, &b.from).err().unwrap().to_string();
    assert!(error.contains("Markdown & CSV"), "{error}");
    assert_eq!(fs::read_dir(&b.root).unwrap().count(), 0);
}

#[test]
fn bear_backups_bring_tags_links_and_pictures() {
    let b = bench();
    let info = |id: &str, gone: u8| {
        format!(r#"{{"net.shinyfrog.bear":{{"uniqueIdentifier":"{id}","trashed":{gone}}}}}"#)
    };
    let (one, two, three) = (info("AAA-1", 0), info("BBB-2", 0), info("CCC-3", 1));
    let text = "# Viaje\n#ocio/fin de semana# y #sol #mar\n\n[[Maleta/Ropa]] y [esta](bear://x-callback-url/open-note?id=BBB-2)\n\n![](assets/a%20b.png)\n\n```\n#no es# x\n```\n";
    let file = b.from.join("copia.bear2bk");
    let bytes = zip(&[
        ("copia/Viaje.textbundle/info.json", one.as_bytes()),
        ("copia/Viaje.textbundle/text.markdown", text.as_bytes()),
        ("copia/Viaje.textbundle/assets/a b.png", b"\x89PNG"),
        ("copia/Maleta.textbundle/info.json", two.as_bytes()),
        (
            "copia/Maleta.textbundle/text.markdown",
            b"# Maleta\n## Ropa\n",
        ),
        ("copia/Maleta.textbundle/assets/a b.png", b"\x89PNG2"),
        ("copia/Rota.textbundle/info.json", three.as_bytes()),
        ("copia/Rota.textbundle/text.markdown", b"x"),
    ]);
    fs::write(&file, bytes).unwrap();
    assert_eq!(detect(&file).unwrap(), Origin::Bear);
    let out = go(&b.root, &file).unwrap();
    assert_eq!((out.notes, out.files, out.failed), (2, 2, 1));
    assert_eq!(
        read(&out, "Viaje.md"),
        "#ocio/fin-de-semana y #sol #mar\n\n[[Maleta#Ropa]] y [[Maleta|esta]]\n\n\
         ![](<adjuntos/a b 2.png>)\n\n```\n#no es# x\n```\n"
    );
    assert_eq!(read(&out, "Maleta.md"), "## Ropa\n");
    assert_eq!(
        fs::read(out.folder.join("adjuntos/a b 2.png")).unwrap(),
        b"\x89PNG"
    );
}

const ENEX: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE en-export SYSTEM "http://xml.evernote.com/pub/evernote-export4.dtd">
<en-export><note><title>Receta &amp; notas: pan</title><created>20240131T101500Z</created><updated>20240201T101500Z</updated>
<tag>cocina fácil</tag><note-attributes><source-url>https://a.es/x</source-url></note-attributes>
<content><![CDATA[<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<!DOCTYPE en-note SYSTEM "http://xml.evernote.com/pub/enml2.dtd"><en-note>
<h1>Pan</h1><div>Harina <b>de&nbsp;fuerza</b> y <span style="font-style: italic;">sal</span> #no *esto*</div><div><br/></div>
<ul><li><div>Uno</div></li><ul><li><div>Dentro</div></li></ul><li style="--en-checked:true;"><div>Hecho</div></li></ul>
<div><en-todo checked="true"/>Comprar</div><div><en-todo/>Amasar</div>
<div>Ve a <a href="evernote:///view/1/s1/g/g/">Otra</a> y <a href="https://b.es">web</a></div>
<div style="-en-codeblock:true;"><div>let a = 1;</div><div>  b</div></div>
<table><tbody><tr><td><div>A</div></td><td><div>x|y</div></td></tr><tr><td><div>1</div></td></tr></tbody></table>
<en-media hash="86fb269d190d2c85f6e0468ceca42a20" type="image/png"/>
<div style="--en-task-group:true; --en-id:g1;"/><en-crypt>zzz</en-crypt>
</en-note>]]></content>
<task><title>Llamar</title><taskStatus>completed</taskStatus><taskGroupNoteLevelID>g1</taskGroupNoteLevelID></task>
<resource><data encoding="base64">SGVsbG8g
d29ybGQh</data><mime>image/png</mime><recognition><![CDATA[<recoIndex/>]]></recognition><resource-attributes><file-name>foto.png</file-name></resource-attributes></resource>
</note><note><title>Otra</title><content><![CDATA[<en-note><div>1. no es lista</div></en-note>]]></content></note></en-export>"##;

#[test]
fn evernote_notes_come_with_their_files_and_tasks() {
    let b = bench();
    let file = b.from.join("Cocina.enex");
    fs::write(&file, ENEX).unwrap();
    let out = go(&b.root, &file).unwrap();
    assert_eq!((out.notes, out.files, out.failed), (2, 1, 1));
    let text = read(&out, "Receta & notas pan.md");
    let body = crate::properties::body(&text);
    assert_eq!(
        body,
        "# Pan\n\nHarina **de fuerza** y *sal* \\#no \\*esto\\*\n\n- Uno\n  - Dentro\n- [x] Hecho\n\n\
         - [x] Comprar\n- [ ] Amasar\n\nVe a [[Otra]] y [web](<https://b.es>)\n\n\
         ```\nlet a = 1;\n  b\n```\n\n| A | x\\|y |\n| --- | --- |\n| 1 |  |\n\n\
         ![foto](adjuntos/foto.png)\n\n- [x] Llamar\n\n*(Texto cifrado en Evernote, sin importar)*\n"
    );
    let get = |key| crate::properties::get(&text, key).map(|v| v.plain());
    assert_eq!(get("title").as_deref(), Some("Receta & notas: pan"));
    assert_eq!(get("tags").as_deref(), Some("cocina-fácil"));
    assert_eq!(get("origen").as_deref(), Some("https://a.es/x"));
    assert!(get("creada").is_some_and(|d| d.starts_with("2024-01-3")));
    assert_eq!(read(&out, "Otra.md"), "1\\. no es lista\n");
    assert_eq!(read(&out, "adjuntos/foto.png"), "Hello world!");
    let edited = fs::metadata(out.folder.join("Receta & notas pan.md")).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(86400);
    assert!(edited.modified().unwrap() < old);
}

#[test]
fn a_broken_file_never_panics_and_keeps_what_it_could_read() {
    let b = bench();
    for cut in (0..ENEX.len())
        .step_by(37)
        .filter(|i| ENEX.is_char_boundary(*i))
    {
        let file = b.from.join("x.enex");
        fs::write(&file, &ENEX[..cut]).unwrap();
        let _ = go(&b.root, &file);
    }
    let whole = zip(&[("a.md", b"hola"), ("b/c.md", b"[[a]]")]);
    for cut in 0..whole.len() {
        let file = b.from.join("x.zip");
        fs::write(&file, &whole[..cut]).unwrap();
        assert!(go(&b.root, &file).is_err());
    }
    for at in 0..whole.len() {
        let mut bytes = whole.clone();
        bytes[at] ^= 0xff;
        let file = b.from.join("y.zip");
        fs::write(&file, &bytes).unwrap();
        let _ = go(&b.root, &file);
    }
    struct Nothing;
    impl enml::Extras for Nothing {
        fn media(&mut self, _: &str) -> String {
            String::new()
        }
        fn tasks(&mut self, _: &str) -> String {
            String::new()
        }
        fn link(&mut self, _: &str, _: &str) -> Option<String> {
            None
        }
        fn locked(&mut self) -> String {
            String::new()
        }
    }
    enml::markdown(&"<div>".repeat(50_000), &mut Nothing);
    enml::markdown(&"<ul><li>".repeat(5_000), &mut Nothing);
}

#[test]
fn nothing_leaves_the_new_folder() {
    let b = bench();
    let file = b.from.join("x.zip");
    let evil = zip(&[
        ("../../fuera.md", b"x"),
        ("/etc/hola.md", b"x"),
        ("a\\..\\..\\b.md", b"x"),
        ("CON.md", b"x"),
        ("Dos: puntos?.md", b"x"),
        ("dos  puntos.md", b"y"),
    ]);
    fs::write(&file, evil).unwrap();
    let out = go(&b.root, &file).unwrap();
    assert_eq!(out.notes, 4);
    assert!(out.folder.join("etc/hola.md").exists());
    assert!(out.folder.join("CON_.md").exists());
    assert!(out.folder.join("dos puntos 2.md").exists());
    assert_eq!(fs::read_dir(&b.root).unwrap().count(), 1);
    // La propia rama, o una carpeta que la contiene, no se importa en sí misma.
    assert!(go(&b.root, &b.root).is_err());
    assert!(go(&b.root, b.root.parent().unwrap()).is_err());
}

#[test]
fn stopping_leaves_a_report_of_what_came_in() {
    let b = bench();
    put(&b.from, "a.md", "x");
    let progress = Progress::default();
    progress.stop.store(true, Ordering::Relaxed);
    let out = run(&b.root, &b.from, &progress).unwrap();
    assert!(out.stopped && out.notes == 0);
    let report = fs::read_to_string(out.report).unwrap();
    assert!(report.contains("Se paró antes de terminar"));
}

#[test]
fn names_and_tags_are_ones_the_app_can_use() {
    assert_eq!(clean(" a/b: c? [d] #1. "), "a b c d 1");
    assert_eq!(clean("..."), "Sin título");
    assert_eq!(tag("#Fin de semana!").as_deref(), Some("Fin-de-semana"));
    assert_eq!(tag("2024"), None);
    let mut out = Vec::new();
    for (text, bytes) in [("", ""), ("Zg==", "f"), ("Zm8=", "fo"), ("Zm 9\nv", "foo")] {
        out.clear();
        evernote::unbase64(text.as_bytes(), &mut out).unwrap();
        assert_eq!(out, bytes.as_bytes());
    }
    assert!(evernote::unbase64(b"a?", &mut out).is_none());
}

/// Con miles de hojas: `cargo test --release import -- --ignored --nocapture`.
#[test]
#[ignore]
fn many_notes_take_seconds() {
    let b = bench();
    for i in 0..10_000 {
        let next = (i * 7) % 10_000;
        put(
            &b.from,
            &format!("c{}/Nota {i}.md", i % 50),
            format!("Ve a [[Nota {next}]] y [[c{}/Nota {next}]].\n", next % 50),
        );
    }
    let start = std::time::Instant::now();
    let out = go(&b.root, &b.from).unwrap();
    eprintln!("{} hojas en {:?}", out.notes, start.elapsed());
    assert!(Source::open(&out.folder).unwrap().entries.len() == 10_001);
}
