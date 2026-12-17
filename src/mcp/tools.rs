//! Lo que el asistente ve de cada herramienta.
use serde_json::{Map, Value, json};

type Field = (&'static str, &'static str, bool);

#[derive(PartialEq)]
enum Kind {
    Read,
    Add,
    Replace,
}
use Kind::{Add, Read, Replace};

const VAULT: Field = ("vault", "Nombre de la bóveda, como lo da list_vaults", true);
const PATH: Field = (
    "path",
    "Ruta de la nota desde la raíz, p. ej. «Proyectos/Web.md». Un archivo SQL lleva su extensión",
    true,
);
const ICON: Field = ("icon", "Un solo emoji. Vacío lo quita", false);
const COVER: Field = (
    "cover",
    "Color o degradado de la lista, o ruta de una imagen de la bóveda. Vacío la quita",
    false,
);

const TOOLS: &[(&str, Kind, &str, &[Field])] = &[
    (
        "list_vaults",
        Read,
        "Bóvedas a las que tienes acceso y qué puedes hacer.",
        &[],
    ),
    (
        "create_vault",
        Add,
        "Crea una bóveda nueva. Con memory, la prepara como tu memoria entre conversaciones.",
        &[
            ("name", "Nombre de la bóveda", true),
            ("memory", "Es la bóveda de memoria", false),
        ],
    ),
    (
        "list_notes",
        Read,
        "Carpetas (acaban en /) y notas de una bóveda, con su icono.",
        &[VAULT, ("folder", "Solo lo que haya en esta carpeta", false)],
    ),
    (
        "read_note",
        Read,
        "Texto completo de una nota, en Markdown.",
        &[VAULT, PATH],
    ),
    (
        "search_notes",
        Read,
        "Busca en nombres y texto, sin distinguir mayúsculas ni tildes.",
        &[
            ("query", "Texto que buscar", true),
            ("vault", "Solo en esta bóveda", false),
        ],
    ),
    (
        "note_links",
        Read,
        "Enlaces [[…]] de una nota: a qué notas lleva, cuáles no existen aún y qué notas la \
         enlazan, con la frase de cada mención. Úsalo para seguir el hilo sin leer notas enteras.",
        &[VAULT, PATH],
    ),
    (
        "related_notes",
        Read,
        "Notas enlazadas con una nota y, a dos pasos, las que comparten más vecinas, con una \
         línea de qué trata cada una. La forma barata de reunir contexto antes de leer.",
        &[
            VAULT,
            PATH,
            (
                "depth",
                "«1» solo las enlazadas directamente; por omisión, dos pasos",
                false,
            ),
        ],
    ),
    (
        "read_notes",
        Read,
        "Lee hasta 10 notas de una vez.",
        &[VAULT, ("paths", "Rutas de las notas", true)],
    ),
    (
        "link_notes",
        Add,
        "Enlaza una nota con otra: añade [[otra]] al apartado «Relacionado» de la primera. \
         No duplica un enlace que ya existe.",
        &[
            VAULT,
            ("from", "Nota donde se escribe el enlace", true),
            ("to", "Nota a la que lleva", true),
            (
                "why",
                "Por qué están relacionadas, en pocas palabras",
                false,
            ),
        ],
    ),
    (
        "add_comment",
        Add,
        "Comenta un trozo de una nota sin cambiar su texto. La persona lo ve resaltado. \
         Con reply_to responde a un comentario en vez de marcar texto.",
        &[
            VAULT,
            PATH,
            (
                "quote",
                "Texto exacto comentado, de una línea, que aparece una sola vez. Sobra con reply_to",
                false,
            ),
            ("text", "El comentario", true),
            ("reply_to", "Número del comentario al que respondes", false),
        ],
    ),
    (
        "list_comments",
        Read,
        "Comentarios de una nota, con su número, autor, fecha y el texto comentado.",
        &[
            VAULT,
            PATH,
            ("all", "«sí» para incluir también los resueltos", false),
        ],
    ),
    (
        "resolve_comment",
        Add,
        "Da por resuelto un comentario: deja de resaltarse y queda en el historial.",
        &[VAULT, PATH, ("id", "Número del comentario", true)],
    ),
    (
        "create_note",
        Add,
        "Crea una nota, y las carpetas que falten. Falla si ya existe.",
        &[
            VAULT,
            PATH,
            ("content", "Texto en Markdown, sin repetir el título", false),
            ICON,
            COVER,
        ],
    ),
    (
        "edit_note",
        Add,
        "Cambia un trozo de una nota. Es la forma preferida de editar.",
        &[
            VAULT,
            PATH,
            (
                "old",
                "Texto exacto que aparece una sola vez. Vacío para añadir al final",
                true,
            ),
            ("new", "Texto que lo sustituye", true),
        ],
    ),
    (
        "replace_note",
        Replace,
        "Reescribe una nota entera. Antes hay que leerla con read_note.",
        &[
            VAULT,
            PATH,
            ("content", "Texto nuevo completo, con sus propiedades", true),
        ],
    ),
    (
        "read_schema",
        Read,
        "Tablas, columnas y relaciones de un archivo SQL, en JSON.",
        &[
            VAULT,
            ("path", "Ruta del archivo SQL, p. ej. «bd/tienda.sql»", true),
        ],
    ),
    (
        "edit_schema",
        Add,
        "Cambia el esquema de un archivo SQL. Los cambios se aplican en orden y, si uno falla, \
         no se guarda ninguno. Cada uno lleva «op»: add_table {name}, drop_table {name}, \
         rename_table {from,to}, add_column {table,column}, alter_column {table,name,column}, \
         drop_column {table,name}, add_relation {from_table,from_column,to_table,to_column} o \
         drop_relation {from_table,from_column}. Una column es {name,type,primary,nullable}.",
        &[
            VAULT,
            ("path", "Ruta del archivo SQL", true),
            ("edits", "Lista de cambios", true),
        ],
    ),
    (
        "create_canvas",
        Add,
        "Crea un tablero libre (.ycanvas), vacío o con elementos ya colocados. items: lista de \
         {id, type, text, x, y, w, h, color, fill}; type es Nota, Texto, Rectángulo, Óvalo, Rombo \
         o Triángulo, y x, y, w, h van en píxeles del tablero (separa los elementos unos 220 en \
         horizontal y 160 en vertical). links: flechas {from, to} con los id de items. Nunca \
         pisa un tablero que ya exista.",
        &[
            VAULT,
            (
                "path",
                "Ruta del tablero, p. ej. «Ideas/Lluvia.ycanvas»",
                true,
            ),
            ("items", "Elementos iniciales", false),
            ("links", "Flechas entre elementos", false),
        ],
    ),
    (
        "read_canvas",
        Read,
        "Textos, formas y flechas de un tablero .ycanvas, sin las imágenes adjuntas.",
        &[VAULT, ("path", "Ruta del tablero", true)],
    ),
    (
        "create_folder",
        Add,
        "Crea una carpeta y las que falten por encima.",
        &[VAULT, ("path", "Ruta de la carpeta", true)],
    ),
    (
        "move_note",
        Add,
        "Mueve o renombra una nota. Nunca pisa otra.",
        &[
            VAULT,
            ("from", "Ruta actual", true),
            ("to", "Ruta nueva", true),
        ],
    ),
    (
        "delete_note",
        Replace,
        "Envía una nota a la papelera, si está permitido.",
        &[VAULT, PATH],
    ),
    (
        "set_look",
        Add,
        "Pone el icono y la cabecera de una nota.",
        &[VAULT, PATH, ICON, COVER],
    ),
    (
        "add_image",
        Add,
        "Copia una imagen de este equipo a la bóveda.",
        &[
            VAULT,
            ("source", "Ruta completa de la imagen en este equipo", true),
        ],
    ),
    (
        "undo_change",
        Replace,
        "Deshace un cambio por su número, sin perder lo que se escribió después.",
        &[("id", "Número que devolvió el cambio", true)],
    ),
];

pub fn all() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|(name, kind, about, fields)| {
            let mut properties = Map::new();
            for (field, about, _) in *fields {
                let shape = match *field {
                    "memory" => json!({ "type": "boolean", "description": about }),
                    "edits" | "items" | "links" => json!({
                        "type": "array",
                        "items": { "type": "object" },
                        "description": about,
                    }),
                    "paths" => json!({
                        "type": "array",
                        "items": { "type": "string" },
                        "description": about,
                    }),
                    _ => json!({ "type": "string", "description": about }),
                };
                properties.insert((*field).into(), shape);
            }
            let required: Vec<_> = fields.iter().filter(|f| f.2).map(|f| f.0).collect();
            json!({
                "name": name,
                "description": about,
                "inputSchema": {
                    "type": "object",
                    "properties": properties,
                    "required": required,
                },
                "annotations": {
                    "readOnlyHint": *kind == Read,
                    "destructiveHint": *kind == Replace,
                    "openWorldHint": false,
                },
            })
        })
        .collect()
}
