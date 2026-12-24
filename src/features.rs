//! Las funciones que la bienvenida presenta. La primera vez se recorren todas para dejar la
//! app al gusto; después de actualizar, solo las que llegaron desde la última versión vista.
//!
//! Cada función nueva que se vea o se configure entra aquí, con la versión en que sale.
//! Las pruebas de abajo exigen que esa versión tenga su apartado en `CHANGELOG.md`.

/// Versión de esta compilación.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Última versión publicada sin bienvenida: quien ya la usaba ve las novedades desde ahí.
const BEFORE_WELCOME: &str = "1.0.0";

/// Qué se puede hacer con la función desde la bienvenida.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Theme,
    Wide,
    Glass,
    Performance,
    Ai,
    Updates,
    /// Vista previa automática del Markdown puro.
    Preview,
    /// Vista simple o avanzada.
    Layout,
    /// Solo se explica cómo usarla, paso a paso.
    Tour(&'static [&'static str]),
}

#[derive(Debug)]
pub struct Feature {
    pub icon: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// Versión en la que llegó.
    pub since: &'static str,
    pub control: Control,
}

/// En el orden en que se presentan.
pub const ALL: &[Feature] = &[
    Feature {
        icon: "sun",
        title: "Tema",
        about: "Claro, oscuro o el mismo que el sistema.",
        since: "0.1.0",
        control: Control::Theme,
    },
    Feature {
        icon: "maximize",
        title: "Hojas a todo el ancho",
        about: "La hoja ocupa toda la ventana en vez de una columna de lectura. Útil con tablas \
                anchas o pantallas grandes.",
        since: "1.1.0",
        control: Control::Wide,
    },
    Feature {
        icon: "monitor",
        title: "Ventanas translúcidas",
        about: "Deja ver el escritorio, difuminado, detrás de las hojas.",
        since: "1.1.0",
        control: Control::Glass,
    },
    Feature {
        icon: "graph",
        title: "Mapa de hojas",
        about: "Todas las hojas de la rama y los enlaces entre ellas, en un mapa que se \
                coloca solo.",
        since: "1.1.0",
        control: Control::Tour(&[
            "Ábrelo con {G} o con «Mapa de hojas» en la paleta.",
            "Arrastra el fondo para moverte y usa la rueda para acercar.",
            "Un clic en una hoja la abre en otra pestaña; «Solo vecinos» muestra las que \
             enlazan con la que tienes abierta.",
        ]),
    },
    Feature {
        icon: "chart",
        title: "Rendimiento",
        about: "Ahorro gasta poca memoria. Rápido dibuja el mapa más nítido y con más nombres, \
                y gasta más.",
        since: "1.1.0",
        control: Control::Performance,
    },
    Feature {
        icon: "ripple",
        title: "Efectos de texto",
        about: "Palabras que se sacuden, asienten, tiemblan, ondean o florecen, como en los \
                mensajes del móvil.",
        since: "1.1.0",
        control: Control::Tour(&[
            "Selecciona un texto y elige un efecto en la barra de formato que aparece encima.",
            "Se mueve al abrir la hoja y cuando pasas el puntero por encima.",
            "En otras apps la hoja se ve normal: el efecto se guarda como una etiqueta que \
             ignoran.",
        ]),
    },
    Feature {
        icon: "spark",
        title: "Inteligencia artificial",
        about: "Un asistente como Claude puede leer y escribir en las ramas que elijas. Lo \
                que lea llega a su proveedor.",
        since: "0.1.0",
        control: Control::Ai,
    },
    Feature {
        icon: "down",
        title: "Actualizaciones desde la app",
        about: "Drasil avisa cuando hay una versión nueva y la instala con un botón, \
                comprobando que el paquete llega entero.",
        since: "1.2.0",
        control: Control::Updates,
    },
    Feature {
        icon: "quote",
        title: "Comentarios",
        about: "Comentarios sobre un trozo de texto, sin cambiar lo escrito. Otras apps no los \
                muestran.",
        since: "1.2.0",
        control: Control::Tour(&[
            "Pídele a la IA que revise una hoja: deja comentarios en vez de reescribirla.",
            "El trozo comentado se ve resaltado, y los comentarios aparecen al final de la hoja.",
            "Al cerrarlos dejan de resaltarse y quedan como historial.",
        ]),
    },
    Feature {
        icon: "link",
        title: "Memoria enlazada para la IA",
        about: "La IA sigue los enlaces [[…]] entre tus hojas para recordar con menos lecturas, \
                y enlaza ella misma lo que aprende.",
        since: "1.2.0",
        control: Control::Tour(&[
            "Activa la IA y elige una rama de memoria en Configuración.",
            "Pídele que recuerde algo: guarda hojas breves con un «resumen:» y las enlaza en su \
             apartado «Relacionado».",
            "Mira esas conexiones en el mapa de hojas ({G}).",
        ]),
    },
    Feature {
        icon: "note",
        title: "Enlazar una hoja desde la barra",
        about: "Convierte el texto seleccionado en un enlace a otra hoja sin escribir [[.",
        since: "1.3.0",
        control: Control::Tour(&[
            "Selecciona el texto que quieras enlazar: aparece la barra de formato.",
            "Pulsa «Enlazar hoja», junto al enlace web, y busca la hoja.",
            "Elige una o crea otra: el texto seleccionado queda como texto del enlace.",
        ]),
    },
    Feature {
        icon: "comment",
        title: "Comentar desde la app",
        about: "Comenta un trozo de texto, responde, cierra o borra comentarios sin salir de la hoja.",
        since: "1.3.0",
        control: Control::Tour(&[
            "Selecciona un trozo y pulsa «Comentar» en la barra de formato.",
            "Pon el cursor en un trozo resaltado para leer su comentario, cerrarlo o borrarlo.",
            "En la lista del final de la hoja, responde, cierra o borra cada comentario.",
            "Firma con tu nombre: cámbialo en Configuración › Escritura.",
        ]),
    },
    Feature {
        icon: "code",
        title: "Markdown puro con vista previa",
        about: "Escribe el .md tal cual, con colores de sintaxis, y mira el resultado al lado \
                mientras escribes.",
        since: "1.3.0",
        control: Control::Tour(&[
            "Pulsa «Markdown puro» (</>) arriba a la derecha de la hoja.",
            "La hoja con formato aparece al lado, en la misma pestaña, y cambia al escribir.",
            "Para abrir siempre así, actívalo en Configuración › Escritura.",
        ]),
    },
    Feature {
        icon: "pencil",
        title: "Dibujo a mano alzada",
        about: "Dibuja con el ratón o el lápiz dentro de la hoja. Otras apps ven el dibujo como \
                un bloque de código; al exportar sale como imagen.",
        since: "1.3.0",
        control: Control::Tour(&[
            "Pulsa + junto a un bloque y elige «Dibujo», o «Insertar dibujo» en la paleta.",
            "Dibuja con el lápiz; elige color y grosor, o borra trazos con la goma.",
            "Pulsa «Listo» o Esc. Para seguir dibujando, pulsa el dibujo.",
        ]),
    },
    Feature {
        icon: "split-right",
        title: "Vista previa dentro del Markdown puro",
        about: "Al pasar a Markdown puro, la hoja con formato aparece al lado en la misma \
                pestaña. Elige si sale sola o solo cuando pulsas «Vista previa».",
        since: "1.3.1",
        control: Control::Preview,
    },
    Feature {
        icon: "trash",
        title: "Cerrar o borrar comentarios",
        about: "«Cerrar» deja de resaltar el comentario y lo guarda como historial; la papelera \
                lo borra con sus respuestas.",
        since: "1.3.1",
        control: Control::Tour(&[
            "Pon el cursor en un trozo resaltado o ve a la lista del final de la hoja.",
            "Pulsa «Cerrar» para archivarlo, o la papelera para borrarlo.",
            "Bajo la lista, «Borrarlos» quita también los que ya estaban cerrados.",
        ]),
    },
    Feature {
        icon: "search",
        title: "Insertar escribiendo tras «/»",
        about: "Escribe «/» y unas letras para elegir qué insertar: «/codi», «/tabla» o \
                abreviaturas como «/t1» para el título 1.",
        since: "1.3.1",
        control: Control::Tour(&[
            "En una línea vacía escribe «/», o pulsa + junto a un bloque.",
            "Escribe el principio del nombre o una abreviatura, como «t2» o «lnum».",
            "Pulsa Intro para la primera opción, o elige otra con las flechas.",
        ]),
    },
    Feature {
        icon: "copy",
        title: "Copiar un bloque de código",
        about: "Un botón en la esquina de cada bloque de código lo copia entero, sin las vallas.",
        since: "1.4.0",
        control: Control::Tour(&[
            "Pasa por un bloque de código: arriba a la derecha, junto a su lenguaje, está el \
             botón de copiar.",
            "Púlsalo: el bloque entero queda en el portapapeles y el botón muestra una marca.",
        ]),
    },
    Feature {
        icon: "down",
        title: "Aviso de actualización",
        about: "Busca versiones nuevas al abrir y cada tres horas. Un aviso la ofrece; al \
                pulsarlo se instala y la app vuelve a abrirse sola.",
        since: "1.4.0",
        control: Control::Updates,
    },
    Feature {
        icon: "table",
        title: "Cabecera y barra fijas en tablas grandes",
        about: "En una tabla más alta que la ventana, la cabecera se queda arriba y la barra para \
                moverla a lo ancho flota abajo, siempre a la vista.",
        since: "1.4.0",
        control: Control::Tour(&[
            "Baja por una tabla larga: su cabecera se queda pegada arriba de la hoja.",
            "Si además es ancha, arrastra la barra que flota abajo para ver el resto de columnas.",
            "También sirven Mayús + rueda y el desplazamiento lateral del touchpad.",
        ]),
    },
    Feature {
        icon: "code",
        title: "Archivos SQL",
        about: "Los archivos .sql, .ddl, .pgsql, .psql y .mysql de la rama salen en la barra \
                lateral y se abren en un editor de código con colores.",
        since: "1.4.0",
        control: Control::Tour(&[
            "Pon un archivo .sql en la rama: aparece en la barra lateral con el icono de su \
             lenguaje.",
            "Ábrelo y edítalo como código; se guarda solo, como una hoja.",
            "Pulsa Ctrl/⌘ + Mayús + G para verlo como diagrama de tablas.",
        ]),
    },
    Feature {
        icon: "table",
        title: "Diagrama de tablas",
        about: "Las tablas y relaciones de los archivos SQL, dibujadas como tarjetas. Lo que \
                cambies en el diagrama se escribe en el SQL, y Ctrl/⌘ + Z lo deshace.",
        since: "1.4.0",
        control: Control::Tour(&[
            "Abre «Diagrama SQL» desde la paleta: junta las tablas de todos los archivos SQL \
             de la rama.",
            "Filtra por carpeta, por lenguaje (SQL, PostgreSQL, MySQL) o busca una tabla.",
            "Arrastra una tarjeta para moverla y arrastra de una columna a otra para \
             relacionarlas.",
            "El botón «…» de una tarjeta la renombra, le añade columnas o la borra; doble clic \
             en una columna cambia su nombre, su tipo, la clave y si admite nulos.",
            "«+ Tabla» crea una tabla nueva en su propio archivo.",
        ]),
    },
    Feature {
        icon: "spark",
        title: "La IA edita SQL",
        about: "El asistente conectado lee el esquema de un archivo SQL y lo cambia: tablas, \
                columnas y relaciones. Si un cambio falla, no se guarda ninguno.",
        since: "1.4.0",
        control: Control::Ai,
    },
    Feature {
        icon: "close",
        title: "Cerrar varias pestañas",
        about: "Con clic derecho en una pestaña la cierras, cierras las demás del panel o las \
                cierras todas. Lo que falte por guardar se guarda antes.",
        since: "1.4.0",
        control: Control::Tour(&[
            "Haz clic derecho en una pestaña.",
            "Elige «Cerrar», «Cerrar las demás» o «Cerrar todas».",
        ]),
    },
    Feature {
        icon: "spark",
        title: "Plugins de la comunidad",
        about: "Programas aparte que añaden secciones, vistas, botones y órdenes. Solo se \
                ejecutan cuando los usas y se desactivan solos si fallan.",
        since: "1.4.0",
        control: Control::Tour(&[
            "Abre Configuración › Plugins.",
            "Instala uno desde una carpeta, desde un paquete .tar.gz o desde el catálogo de la \
             comunidad. Antes de instalarlo verás qué permisos pide.",
            "Un plugin es un programa que corre con tus permisos: instala solo los de autores \
             en los que confíes.",
            "Desde la misma página lo activas, cambias sus ajustes o lo desinstalas.",
        ]),
    },
    Feature {
        icon: "sidebar",
        title: "Secciones de plugins en la barra lateral",
        about: "Los plugins activos pueden añadir secciones bajo «Hojas». Empiezan plegadas y \
                el plugin no arranca hasta que despliegas la suya.",
        since: "1.4.0",
        control: Control::Tour(&[
            "Busca la sección del plugin bajo el árbol de hojas y púlsala para desplegarla.",
            "Los botones de su cabecera y lo que haya dentro responden al pulsarlos; algunos \
             abren una vista en una pestaña.",
            "Las órdenes del plugin también están en la paleta.",
        ]),
    },
    Feature {
        icon: "settings",
        title: "Configuración y bienvenida como paneles",
        about: "Configuración y esta bienvenida ya no abren otra ventana: salen encima de la que \
                tienes, con animación, y al cerrarlas sigues donde estabas. Los ajustes están \
                agrupados en Apariencia, Escritura, Ramas y rendimiento, Inteligencia \
                artificial, Plugins, Historial y Actualizaciones.",
        since: "1.5.0",
        control: Control::Tour(&[
            "Pulsa el engranaje de abajo a la izquierda, o Ctrl+, (⌘, en Mac).",
            "Elige un grupo en la barra de la izquierda: Apariencia, Escritura, Ramas y \
             rendimiento…",
            "Cierra con Esc, con la X o pulsando fuera del panel.",
        ]),
    },
    Feature {
        icon: "folder",
        title: "Clic central abre en otra pestaña",
        about: "Con la rueda del ratón sobre una hoja de la barra lateral se abre en una pestaña \
                nueva sin quitarte de lo que estás leyendo. Si no había nada abierto, se abre \
                como un clic normal.",
        since: "1.5.0",
        control: Control::Tour(&[
            "Pulsa la rueda del ratón sobre una hoja de la barra lateral.",
            "Se abre en una pestaña nueva, a un lado; tu hoja actual sigue a la vista.",
        ]),
    },
    Feature {
        icon: "layers",
        title: "Ramas con atajos 1–9",
        about: "El selector de ramas es ahora la pantalla principal: tarjetas grandes con su \
                carpeta y su ámbito, y las teclas 1 a 9 abren la rama que corresponda.",
        since: "1.5.0",
        control: Control::Tour(&[
            "Abre una ventana nueva para ver tus ramas.",
            "Pulsa la cifra que aparece a la derecha de la tarjeta para abrirla.",
        ]),
    },
    Feature {
        icon: "spark",
        title: "Tableros desde la IA",
        about: "El servidor MCP crea tableros libres con notas adhesivas, formas y flechas ya colocadas \
                (create_canvas) y lee su contenido (read_canvas); los tableros salen en \
                list_notes.",
        since: "1.5.0",
        control: Control::Tour(&[
            "Conecta tu asistente de IA desde Configuración › Inteligencia artificial.",
            "Pídele, por ejemplo, un tablero con las ideas de un proyecto y sus relaciones.",
        ]),
    },
    Feature {
        icon: "sidebar",
        title: "Markdown y vista previa a la par",
        about: "Con el Markdown puro y la vista previa abiertos juntos, desplazar uno mueve el \
                otro en la misma proporción: siempre ves el resultado de lo que estás editando.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Abre una hoja y pulsa el botón de código arriba a la derecha.",
            "Abre la vista previa y desplázate por cualquiera de los dos lados.",
        ]),
    },
    Feature {
        icon: "calendar",
        title: "Hoja de hoy",
        about: "Una hoja por día, creada sola con la plantilla que elijas, en la carpeta del \
                diario. La IA también puede escribir en ella.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Pulsa Ctrl/⌘ + Mayús + D, o busca «Hoja de hoy» en la paleta.",
            "La carpeta, el nombre de cada día y la plantilla se cambian en Configuración › \
             Escritura.",
        ]),
    },
    Feature {
        icon: "note-plus",
        title: "Plantillas de hoja",
        about: "Hojas modelo guardadas aparte, en la carpeta de sistema de cada rama: la \
                hoja nueva empieza con su texto, y {{titulo}}, {{fecha}} y {{hora}} se rellenan solos.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Busca «Nueva plantilla» en la paleta, dale un nombre y escribe el modelo.",
            "O abre el menú de una hoja y elige «Convertir en plantilla»: se guarda una copia.",
            "Busca «Nueva hoja desde plantilla» en la paleta, o usa el menú de una carpeta.",
            "«Editar una plantilla» y «Borrar una plantilla» están también en la paleta.",
        ]),
    },
    Feature {
        icon: "stamp",
        title: "Hojas únicas",
        about: "Una hoja que se titula sola con la fecha y la hora, para apuntar una idea sin \
                pararse a pensar el nombre.",
        since: "1.6.0",
        control: Control::Tour(&["Busca «Nueva hoja única» en la paleta y empieza a escribir."]),
    },
    Feature {
        icon: "shuffle",
        title: "Hoja al azar",
        about: "Abre una hoja cualquiera de la rama para volver a lo que escribiste hace \
                tiempo.",
        since: "1.6.0",
        control: Control::Tour(&["Busca «Abrir una hoja al azar» en la paleta."]),
    },
    Feature {
        icon: "focus",
        title: "Modo foco",
        about: "Solo la hoja: sin barra lateral ni pestañas, y con el renglón que escribes \
                siempre en el centro, como en una máquina de escribir.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Pulsa Ctrl/⌘ + Mayús + M, o busca «Modo foco» en la paleta.",
            "Esc, o el mismo atajo, devuelve todo a su sitio.",
        ]),
    },
    Feature {
        icon: "outline",
        title: "Esquema de la hoja",
        about: "Un panel con los títulos de la hoja, sangrados por nivel. Marca dónde estás y \
                lleva a cada título con un clic.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Pulsa el botón de esquema arriba a la derecha de la hoja, o Ctrl/⌘ + Mayús + O.",
        ]),
    },
    Feature {
        icon: "bookmark",
        title: "Marcadores",
        about: "Las hojas que quieres tener a mano, arriba en la barra lateral. Se guardan \
                fuera de la rama.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Pulsa el marcador arriba a la derecha de la hoja, o Ctrl/⌘ + Mayús + B.",
            "Para quitarlo, pasa el cursor por él en la barra lateral y pulsa la ×.",
        ]),
    },
    Feature {
        icon: "spark",
        title: "Diario y plantillas desde la IA",
        about: "El servidor MCP escribe en la hoja del día (daily_note), crea hojas con tus \
                plantillas o con fecha y hora (create_note), lee una hoja por secciones \
                (read_outline) y consulta tus marcadores.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Conecta tu asistente de IA desde Configuración › Inteligencia artificial.",
            "Pídele, por ejemplo, que apunte en tu diario de hoy lo que habéis hecho.",
        ]),
    },
    Feature {
        icon: "footnote",
        title: "Notas al pie",
        about: "Escribe [^1] en el texto y [^1]: la nota en su propia línea. En el editor se ve \
                el número volado; al pasar el ratón por él, su texto. Al exportar a PDF, Word \
                o HTML salen como notas al pie de verdad.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Escribe «/» y elige «Nota al pie»: la marca queda en su sitio y el cursor, en la \
             nota, al final.",
            "Pulsa el número para ir a la nota. Las notas se ven juntas al final, en un \
             recuadro: pulsa una para editarla, o ↩ para volver al texto.",
        ]),
    },
    Feature {
        icon: "hash",
        title: "Etiquetas",
        about: "Escribe #idea o #proyecto/casa en cualquier hoja, o ponlas en la propiedad \
                tags. Se ven como píldoras, se cuentan en la barra lateral y aparecen en el \
                Mapa de hojas.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Escribe una etiqueta con # y pulsa la píldora: la paleta busca las hojas que la \
             llevan.",
            "Abre «Etiquetas» en la barra lateral para verlas en árbol, con cuántas hojas tiene \
             cada una.",
            "En el Mapa de hojas, el botón «Etiquetas» las muestra u oculta como nodos.",
        ]),
    },
    Feature {
        icon: "chevron-down",
        title: "Plegar listas y entrar en una viñeta",
        about: "Pliega las sub-viñetas de un elemento para ver solo lo que importa, o entra en \
                él para trabajar solo con su rama. Lo plegado se recuerda en cada hoja.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Pasa el ratón por una viñeta con sub-viñetas y pulsa el triángulo de su izquierda.",
            "En el menú ⠿ de la viñeta, «Entrar en la viñeta» deja solo su rama a la vista.",
            "La ruta de arriba lleva a las viñetas que la contienen; Escape vuelve a la hoja \
             entera.",
        ]),
    },
    Feature {
        icon: "eye",
        title: "Vista previa de enlaces",
        about: "Pasa el ratón sobre un [[enlace]] y verás el principio de esa hoja sin salir de \
                la tuya. Con [[Hoja#Título]], desde ese título.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Deja el ratón quieto sobre un [[enlace]]: su hoja se asoma en una tarjeta.",
            "En Configuración › Escritura puedes pedir que salga solo al pulsar ⌘/Ctrl.",
        ]),
    },
    Feature {
        icon: "note",
        title: "Fusionar y dividir hojas",
        about: "Junta dos hojas en una o saca un trozo a una hoja nueva. Los enlaces de toda la \
                rama se corrigen solos.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Con una hoja abierta, busca «Fusionar con otra hoja…» en la paleta (⌘K) y elige la \
             que la recibirá al final.",
            "Selecciona un trozo y pulsa ⌘⇧E (o «Extraer la selección a otra hoja» en la \
             paleta): escribe un nombre nuevo o elige una hoja que ya exista, y en su lugar \
             queda un [[enlace]].",
        ]),
    },
    Feature {
        icon: "monitor",
        title: "Diapositivas",
        about: "Presenta una hoja a pantalla completa: cada «---» en su propia línea separa una \
                diapositiva.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Escribe «---» en una línea sola entre diapositiva y diapositiva.",
            "Elige «Presentar la hoja» en la paleta (⌘K). Avanza con → o un clic a la derecha, \
             retrocede con ← y sal con Escape.",
        ]),
    },
    Feature {
        icon: "split-right",
        title: "Espacios de trabajo",
        about: "Guarda cómo tienes los paneles y las pestañas con un nombre («Escribir», \
                «Repasar») y vuelve a esa disposición cuando quieras.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Abre y divide las pestañas a tu gusto, y en la paleta (⌘K) elige «Guardar espacio \
             de trabajo…».",
            "«Cambiar de espacio de trabajo» vuelve a uno guardado: lo que no esté en él se \
             cierra, tras guardar los cambios.",
        ]),
    },
    Feature {
        icon: "calendar",
        title: "Diario continuo",
        about: "Todos los días del diario uno tras otro, del más reciente al más antiguo, para \
                repasar la semana sin abrir hoja por hoja.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Pulsa ⌘⇧J (o «Diario continuo» en la paleta).",
            "Desplázate hacia abajo para ir a días anteriores.",
            "Pulsa la fecha de un día para abrirlo y editarlo en otra pestaña.",
        ]),
    },
    Feature {
        icon: "spark",
        title: "Hojas parecidas",
        about: "Al final de cada hoja, las que tratan lo mismo y aún no están enlazadas, con las \
                palabras y etiquetas que comparten. Se calcula en tu equipo, sin enviar nada.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Baja al final de una hoja y pulsa «Ver hojas parecidas».",
            "«Enlazar» añade la parecida al apartado «Relacionado» de la hoja.",
        ]),
    },
    Feature {
        icon: "search",
        title: "Menciones sin enlazar",
        about: "Al final de cada hoja, las hojas que escriben su nombre (o uno de sus aliases) \
                sin [[enlace]], para enlazarlas con un clic.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Baja al final de una hoja y pulsa «Buscar menciones sin enlazar».",
            "Pulsa «Enlazar» junto a una mención: pasa a ser un [[enlace]] en su hoja.",
            "Pon «aliases: [otro nombre]» en las propiedades para que también cuente.",
        ]),
    },
    Feature {
        icon: "list",
        title: "Propiedades",
        about: "Datos de la hoja bajo su título (estado, fecha, precio, autor…) con su tipo: \
                texto, número, fecha, casilla, lista o enlace. Se guardan en el principio YAML \
                y lo que no se entienda se queda como estaba.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Pasa el ratón por el título de una hoja y pulsa «Añadir propiedad»; escribe \
             «estado: en curso» y pulsa Intro.",
            "Pulsa un valor para cambiarlo, el nombre para cambiar su tipo y la × para quitarla.",
            "«Propiedades de la rama» en la paleta (⌘K) las lista todas y renombra una en \
             todas las hojas.",
        ]),
    },
    Feature {
        icon: "key",
        title: "Bloqueo con contraseña",
        about: "Pide una contraseña al abrir Drasil y, si quieres, tras un rato sin usarla. \
                Mientras está bloqueada, la IA tampoco puede leer ni cambiar nada.",
        since: "1.6.0",
        control: Control::Tour(&[
            "En Configuración › Ramas y rendimiento › Bloqueo, pulsa «Poner contraseña…».",
            "Elige si se bloquea solo al abrir o también tras 5, 15 o 60 minutos sin usarla.",
            "«Bloquear ahora» en la paleta (⌘K) la bloquea al momento.",
        ]),
    },
    Feature {
        icon: "clock",
        title: "Historial de la hoja",
        about: "Guarda en tu equipo cómo estaba cada hoja antes de editarla, enseña qué cambió \
                desde entonces y deja volver a cualquiera de esas copias.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Con una hoja abierta, abre la paleta (⌘K) y elige «Historial de la hoja».",
            "Elige una copia por su fecha para ver las diferencias y pulsa «Restaurar esta copia».",
            "En Configuración › Historial eliges cuántos días se guardan y cuánto ocupan.",
        ]),
    },
    Feature {
        icon: "sun",
        title: "Temas propios",
        about: "Cambia los colores, el redondeo y la letra de la app con un archivo JSON. Los \
                plugins también pueden traer temas.",
        since: "1.6.0",
        control: Control::Tour(&[
            "En Configuración › Apariencia, pulsa «Crear»: sale un tema con los colores de fábrica.",
            "Cambia en el archivo los colores que quieras y guárdalo.",
            "Elígelo en «Colores». «Fresno y savia» vuelve al de siempre.",
        ]),
    },
    Feature {
        icon: "sigma",
        title: "Fórmulas matemáticas",
        about: "Escribe fórmulas en LaTeX y se ven compuestas como en un documento de LaTeX, \
                con su misma letra y sus mismos espacios.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Escribe una fórmula entre $$ y $$ en su propio párrafo, o en un bloque ```math.",
            "Dentro de una frase, ponla entre dos $, como $E=mc^2$.",
            "Al exportar a PDF, Word o HTML salen compuestas, igual que en el editor.",
            "Al salir del párrafo se ve compuesta; púlsala para volver a editar su LaTeX.",
            "Si algo no se entiende, se queda el LaTeX con el motivo debajo.",
            "También se inserta con «/» › «Fórmula», o selecciona texto y pulsa Σ en la barra.",
            "Define tus macros con \\newcommand en una fórmula, o para toda la rama en .yggdrasil/macros.tex.",
            "Las ecuaciones de equation y align se numeran solas; cítalas con \\label{…} y \\eqref{…}.",
        ]),
    },
    Feature {
        icon: "link",
        title: "Referencias de bloque",
        about: "Enlaza o incrusta un párrafo o una viñeta concretos de otra hoja, no la hoja \
                entera. La incrustación se actualiza sola al cambiar el original.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Abre el menú ⠿ de un párrafo y elige «Copiar referencia»: se copia [[Hoja#^id]].",
            "Pégala en otra hoja para enlazar ese bloque; ⌘ + clic lleva justo a él.",
            "Ponle ! delante, en su propia línea (![[Hoja#^id]]), y se ve el bloque incrustado.",
            "Pulsa la incrustación para editar el enlace, o «Ir al original» para cambiar el texto.",
        ]),
    },
    Feature {
        icon: "heading",
        title: "Títulos propios",
        about: "Una hoja puede llamarse con espacios, tildes o lo que quieras sin cambiar el \
                nombre de su archivo. Los enlaces siguen usando el archivo.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Busca «Poner un título propio a la hoja» en la paleta y escríbelo.",
            "Se ve en la cabecera, la pestaña, la barra lateral y la búsqueda.",
            "Se guarda en la propiedad title; déjalo vacío para volver al nombre del archivo.",
        ]),
    },
    Feature {
        icon: "enter",
        title: "Todo con el teclado",
        about: "Muévete por la ventana sin el ratón: el árbol de hojas, las pestañas, los \
                botones y los menús responden a las flechas, Tab e Intro.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Pulsa F6 para pasar del árbol a las pestañas y a la hoja; ⌘/Ctrl + 0 va directo al árbol.",
            "En el árbol, ↑ ↓ eligen, → abre una carpeta, ← la cierra e Intro abre la hoja.",
            "Escribe las primeras letras de un nombre para saltar a él; F2 lo renombra y Supr lo borra.",
            "Mayús + F10 abre el menú de la fila: recórrelo con las flechas e Intro.",
            "En las pestañas, ← → cambian de una a otra; fuera de la hoja, Tab recorre los botones.",
        ]),
    },
    Feature {
        icon: "table",
        title: "Bases",
        about: "Una tabla de hojas con sus propiedades como columnas, guardada en un archivo \
                .base que también lee Obsidian. Cambiar una celda cambia la hoja.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Elige «Nueva Base» en la paleta o en el menú de una carpeta: sale una tabla de esa carpeta.",
            "Pulsa el botón de código para ver su YAML y añadir filtros, columnas (order) u orden.",
            "Pulsa una celda para cambiar esa propiedad en su hoja; Intro guarda y Escape cancela.",
            "Pulsa el título de una columna para ordenar por ella; otro clic, al revés.",
        ]),
    },
    Feature {
        icon: "sidebar",
        title: "Vista avanzada",
        about: "Todas las ramas a la vez en la barra lateral y, al lado, la lista de hojas \
                de la carpeta elegida, de la más reciente a la más antigua. La vista simple \
                sigue siendo la de siempre.",
        since: "1.7.0",
        control: Control::Layout,
    },
    Feature {
        icon: "smile",
        title: "Icono y nombre de cada rama",
        about: "Ponle a cada rama un emoji y un nombre propio, sin cambiar su carpeta. Se \
                ven en la vista avanzada, en el selector de ramas y al abrir la app.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Pasa a la vista avanzada en Configuración › Apariencia.",
            "En la barra lateral, haz clic derecho sobre una rama, o pulsa sus tres puntos.",
            "Elige un emoji y escribe el nombre que quieras ver; Intro lo guarda.",
            "Déjalo vacío para volver al nombre de la carpeta.",
        ]),
    },
    Feature {
        icon: "status-active",
        title: "Estados de las hojas",
        about: "Marca cada hoja como activa, en espera, completada o descartada, y filtra la \
                lista por estado y por etiqueta a la vez. El estado va en la propiedad «estado» \
                del archivo.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Pasa a la vista avanzada en Configuración › Apariencia.",
            "Abre una hoja y pulsa «Poner estado» bajo su título.",
            "En la barra lateral, pulsa un estado o una etiqueta para ver solo esas hojas.",
            "Pulsa otra vez, o el aspa sobre la lista, para quitar el filtro.",
        ]),
    },
    Feature {
        icon: "note",
        title: "Lista de hojas con lo esencial",
        about: "Cada hoja de la lista enseña su estado, hace cuánto se editó, un círculo con las \
                tareas hechas, sus etiquetas y su carpeta.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Pasa a la vista avanzada en Configuración › Apariencia.",
            "Pasa el ratón por el círculo de una hoja para ver cuántas tareas lleva hechas.",
            "Con más de dos etiquetas, «+N» dice cuántas quedan.",
        ]),
    },
    Feature {
        icon: "copy",
        title: "Nueva hoja desde una plantilla",
        about: "La flecha junto a «Nueva», en la lista de hojas, enseña las plantillas de la \
                rama: elige una y la hoja nace con su texto, en la carpeta que estás viendo.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Pasa a la vista avanzada en Configuración › Apariencia.",
            "Pulsa la flecha junto a «Nueva», arriba de la lista de hojas.",
            "Elige una plantilla, o «Nueva plantilla…» para crear una.",
            "Las plantillas viven en la carpeta .yggdrasil/templates de cada rama.",
        ]),
    },
    Feature {
        icon: "spark",
        title: "Agentes en la barra lateral",
        about: "Mira qué asistentes de IA están conectados por MCP, cuáles trabajan ahora y qué \
                cambiaron hace poco en la rama; un clic lleva a la línea que cambiaron.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Pasa a la vista avanzada en Configuración › Apariencia.",
            "Abre «Agentes», bajo las etiquetas. Plegada, solo ocupa su título.",
            "Un punto verde dice que ese agente usó una herramienta hace menos de dos minutos.",
            "Pulsa un cambio para abrir la hoja con la línea resaltada.",
        ]),
    },
    Feature {
        icon: "export",
        title: "Arrastrar una hoja a otra app",
        about: "Arrastra una hoja fuera de la ventana y suéltala en un asistente de IA, una \
                terminal o el Finder: le llega el archivo de la hoja (la terminal pega su ruta).",
        since: "1.7.0",
        control: Control::Tour(&[
            "Arrastra una hoja de la lista de hojas o del explorador.",
            "Sácala de la ventana de Drasil y suéltala en la otra app.",
            "Funciona en macOS y en Linux con Wayland.",
        ]),
    },
    Feature {
        icon: "pencil",
        title: "Captura rápida",
        about: "Apunta una idea desde cualquier programa, sin abrir la rama: va con la hora \
                a la hoja del día o a la bandeja de entrada.",
        since: "1.7.0",
        control: Control::Tour(&[
            if cfg!(target_os = "macos") {
                "Pulsa ⌃⌥Espacio en cualquier programa, o «Captura rápida» en la paleta."
            } else if cfg!(windows) {
                "Pulsa Ctrl+Alt+Espacio en cualquier programa, o «Captura rápida» en la paleta."
            } else {
                "Pon «yggdrasil --captura» en un atajo del escritorio, o usa la paleta."
            },
            "Elige arriba «Hoja del día» o «Bandeja de entrada».",
            "Escribe y pulsa Intro: se apunta como viñeta con la hora.",
            "En Configuración › Escritura eliges el sitio y quitas el atajo.",
        ]),
    },
    Feature {
        icon: "note-plus",
        title: "De tablero a hoja",
        about: "Elige tarjetas de un tablero y crea con ellas una hoja resumen, enlazada a \
                cada una.",
        since: "1.7.0",
        control: Control::Tour(&[
            "En un tablero, selecciona varias tarjetas o textos.",
            "Abre «Editar selección» y elige «Crear hoja con la selección».",
            "Nace «Resumen de…» junto al tablero, con un enlace por tarjeta, y se abre.",
            "La hoja aparece también en el tablero, al lado de lo elegido.",
        ]),
    },
    Feature {
        icon: "note",
        title: "Hojas, PDFs y webs en los tableros",
        about: "Pon en un tablero tarjetas que llevan a una hoja, a un PDF o a una web, y \
                ábrelas con doble clic.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Abre un tablero y elige en la paleta «Añadir hoja al tablero».",
            "Elige la hoja: sale como tarjeta a la derecha del tablero.",
            "«Añadir PDF o imagen al tablero» trae un archivo; Herramientas › Enlace, una web.",
            "Doble clic en una tarjeta la abre; Alt + doble clic cambia su texto.",
        ]),
    },
    Feature {
        icon: "export",
        title: "Tableros de Obsidian",
        about: "Abre los tableros .canvas de Obsidian y exporta los tuyos a ese formato \
                abierto, JSON Canvas.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Copia un .canvas de Obsidian a tu rama: sale en el explorador.",
            "Ábrelo: se importa a un tablero de Drasil con el mismo nombre.",
            "Con un tablero abierto, elige en la paleta «Exportar tablero a JSON Canvas».",
            "Se escribe el .canvas a su lado, listo para abrir en Obsidian.",
        ]),
    },
    Feature {
        icon: "table",
        title: "Kanban, tarjetas y calendario",
        about: "Una Base también se ve como columnas que se arrastran, como fichas con \
                portada o como un mes con cada hoja en su día.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Abre una Base y pulsa el botón de código para ver su YAML.",
            "Añade una vista: «- type: kanban» con «groupBy: estado».",
            "Arrastra una tarjeta a otra columna: cambia el estado en su hoja.",
            "«type: cards» enseña fichas; «type: calendar» con «date: fecha», un mes.",
        ]),
    },
    Feature {
        icon: "link",
        title: "Relaciones en las Bases",
        about: "Una propiedad que enlaza con otra hoja deja ver las propiedades de esa hoja \
                en la tabla: el estado del proyecto de cada tarea, por ejemplo.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Pon en una hoja una propiedad de enlace, como «proyecto: [[Alfa]]».",
            "En el YAML de la Base, añade «proyecto.estado» a order: sale el estado de Alfa.",
            "Filtra con «proyecto.estado == \"activo\"» u ordena por esa columna en sort.",
            "Pulsa una celda de la relación para abrir la hoja enlazada.",
        ]),
    },
    Feature {
        icon: "search",
        title: "Consultas vivas",
        about: "Un bloque dentro de la hoja que lista las hojas que cumplen unos filtros y \
                se mantiene al día solo.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Escribe «/» y elige «Consulta»: sale un bloque con file.hasTag(\"\").",
            "Pon una etiqueta entre las comillas y sal del bloque: ves la lista de hojas.",
            "Añade más filtros, uno por línea, como estado != \"hecho\" o file.hasText(\"idea\").",
            "Pulsa una hoja de la lista para abrirla, o el recuadro para editar la consulta.",
        ]),
    },
    Feature {
        icon: "hash",
        title: "Tipos",
        about: "Una etiqueta como #persona declara los campos de sus hojas: al ponerla, \
                aparecen bajo el título para rellenarlos.",
        since: "1.7.0",
        control: Control::Tour(&[
            "Elige «Nuevo tipo» en la paleta y escribe una etiqueta, como persona.",
            "En el tipo, pon un campo por línea: «empresa: texto», «cumpleaños: fecha».",
            "Pon #persona en una hoja: sus campos salen bajo el título para rellenarlos.",
            "«Abrir la Base de un tipo» enseña todas sus hojas en una tabla.",
        ]),
    },
    Feature {
        icon: "tree",
        title: "Ahora se llama Drasil",
        about: "Un nombre más fácil de decir. Y con él, palabras nuevas: cada carpeta de \
                trabajo es una rama y cada nota, una hoja. Tus archivos no cambian.",
        since: "1.7.1",
        control: Control::Tour(&[
            "Lo que antes era una bóveda ahora es una rama: la misma carpeta de siempre.",
            "Lo que antes era una nota ahora es una hoja: el mismo archivo .md.",
        ]),
    },
    Feature {
        icon: "sidebar",
        title: "Secciones plegables",
        about: "En la vista avanzada, cada sección de la barra lateral (Ramas, Estados, \
                Etiquetas, Canvas, Agentes) va en su propia tarjeta, separada de las demás, y \
                se pliega con un clic en su título.",
        since: "1.7.1",
        control: Control::Tour(&[
            "Pon la vista avanzada en Configuración › Apariencia.",
            "Pulsa el título de una sección para plegarla; la flecha gira para decírtelo.",
        ]),
    },
    Feature {
        icon: "canvas",
        title: "Canvas en la barra lateral",
        about: "La vista avanzada lista los canvas de la rama, los más recientes primero, \
                con un + para crear otro.",
        since: "1.7.1",
        control: Control::Tour(&[
            "Abre la sección Canvas de la barra lateral avanzada.",
            "Pulsa uno para abrirlo, o «Ver todos» para tenerlos en la lista.",
        ]),
    },
    Feature {
        icon: "trash",
        title: "Papelera de Drasil",
        about: "Las hojas que borras desde Drasil (tú o una IA conectada) esperan 30 días en \
                la papelera, fija abajo en la vista avanzada, listas para volver a su sitio.",
        since: "1.7.1",
        control: Control::Tour(&[
            "Borra una hoja: va a la papelera del sistema y, con una copia, a la de Drasil.",
            "Abre la papelera, abajo junto a Configuración, y pulsa el reloj de una hoja.",
            "Si ya hay otra con su nombre, vuelve como «Nombre (restaurada)».",
        ]),
    },
    Feature {
        icon: "folder",
        title: "Hojas nuevas en tu carpeta",
        about: "⌘N y «Nueva hoja» crean la hoja en la carpeta en la que estás, y el diálogo \
                deja cambiarla antes de crearla.",
        since: "1.7.1",
        control: Control::Tour(&[
            "Pulsa una carpeta en la barra lateral y luego ⌘N: la hoja nace ahí.",
            "En el diálogo, «Cambiar» enseña las carpetas de la rama para elegir otra.",
        ]),
    },
    Feature {
        icon: "book",
        title: "Manual de usuario",
        about: "Todo lo que hace Drasil, por capítulos y sin salir de la app: desde los \
                primeros pasos hasta los atajos.",
        since: "1.7.1",
        control: Control::Tour(&[
            "Abre la paleta con ⌘K y busca «Manual de usuario».",
            "También está en el menú Drasil y en Configuración › Actualizaciones y ayuda.",
            "Elige un capítulo a la izquierda; ↑ y ↓ pasan de uno a otro y Escape lo cierra.",
        ]),
    },
    Feature {
        icon: "spark",
        title: "Cambios de la IA en detalle",
        about: "Una ventana con lo que hicieron los agentes en la rama: cada cambio con las \
                líneas que quitaron y las que añadieron, para abrirlo o revertirlo.",
        since: "1.7.1",
        control: Control::Tour(&[
            "En la sección Agentes, pulsa «Ver cambios». Sale aunque no haya ningún agente \
             conectado, siempre que haya historial.",
            "Recorre los cambios con ↑ y ↓; «Revertir» lo deshace sin perder lo posterior.",
        ]),
    },
    Feature {
        icon: "note",
        title: "Hojas mejor presentadas",
        about: "La lista de la vista avanzada enseña de cada hoja su emoji o su estado, el \
                principio de su texto, sus tareas, etiquetas y carpeta.",
        since: "1.7.1",
        control: Control::Tour(&[
            "Pon un icono a una hoja: sale a la izquierda de su fila.",
            "La segunda línea es el principio de la hoja, sin propiedades ni marcas.",
        ]),
    },
    Feature {
        icon: "grip",
        title: "Arrastrar con péndulo",
        about: "Al arrastrar una hoja, su tarjeta cuelga del puntero con un hilo, enseña el \
                título entero y se balancea al moverla.",
        since: "1.7.1",
        control: Control::Tour(&[
            "Arrastra una hoja desde la lista o desde el explorador.",
            "Con «Reducir movimiento» del sistema, cuelga recta.",
        ]),
    },
    Feature {
        icon: "monitor",
        title: "Presentaciones completas",
        about: "Al presentar una hoja, las diapositivas enseñan tablas, imágenes, casillas, \
                fórmulas y código, sobre un fondo opaco aunque la ventana sea translúcida.",
        since: "1.7.2",
        control: Control::Tour(&[
            "Separa las diapositivas con una línea que solo tenga ---.",
            "Abre la paleta con ⌘K y elige «Presentar la hoja».",
            "← → o un clic para moverte, 1 a 9 para saltar, F para pantalla completa y \
             Escape para salir.",
        ]),
    },
    Feature {
        icon: "list",
        title: "La lista de hojas con el teclado",
        about: "En la vista avanzada, F6 y ⌘0 llevan el teclado a la lista de hojas, que se \
                recorre con las flechas.",
        since: "1.7.2",
        control: Control::Tour(&[
            "Pulsa ⌘0 (Ctrl+0 en Windows) para ir a la lista.",
            "↑ ↓ eligen, Intro abre, Espacio la abre sin dejar la lista y unas letras saltan \
             a la hoja que empieza por ellas.",
            "F2 renombra, Supr la manda a la papelera y Mayús+F10 abre su menú.",
        ]),
    },
    Feature {
        icon: "grip",
        title: "Arrastrar hojas a carpetas y a otras apps",
        about: "Las hojas de la lista se sueltan en una carpeta de la barra lateral para \
                moverlas, en un panel para abrirlas o fuera de la ventana, también en Windows.",
        since: "1.7.2",
        control: Control::Tour(&[
            "Arrastra una hoja de la lista a una carpeta de la sección Ramas.",
            "Suéltala sobre un panel para abrirla ahí.",
            "Sácala de la ventana para dejar su archivo en una carpeta, un chat o un agente.",
        ]),
    },
    Feature {
        icon: "trash",
        title: "Papelera en una ventanita",
        about: "La papelera de Drasil se abre en una ventana pequeña desde el botón de abajo, \
                y lo que borras aparece en ella al momento.",
        since: "1.7.2",
        control: Control::Tour(&[
            "Pulsa la papelera, abajo junto a Configuración.",
            "El reloj devuelve una hoja a su sitio; Escape cierra la ventana.",
        ]),
    },
    Feature {
        icon: "canvas",
        title: "Canvas renovado",
        about: "Las puntas y las figuras se eligen por su dibujo, las tablas se señalan en una \
                rejilla como en un procesador de textos y hay colores a mano.",
        since: "1.7.2",
        control: Control::Tour(&[
            "Pulsa la punta de abajo a la izquierda para ver cada trazo antes de elegirlo.",
            "En Tabla, pasa el puntero por la rejilla y haz clic en el tamaño que quieras.",
            "Atajos: V elegir, H mano, P pluma, E borrar, T texto, N nota, R rectángulo.",
        ]),
    },
    Feature {
        icon: "maximize",
        title: "Dibujar sin interfaz",
        about: "Un botón del canvas oculta todas las herramientas para dibujar con el tablero \
                entero a la vista. Mientras trazas, la interfaz se aparta sola.",
        since: "1.7.2",
        control: Control::Tour(&[
            "Pulsa el botón de esquinas, abajo a la derecha, o Ctrl+. (⌘. en Mac).",
            "Para volver, el ojo que queda en la esquina, Escape o el mismo atajo.",
        ]),
    },
    Feature {
        icon: "moon",
        title: "Canvas claro u oscuro",
        about: "El canvas sigue al tema de la app y se puede poner claro u oscuro solo para \
                él, sin cambiar el resto. Los trazos negros se ven claros de noche.",
        since: "1.7.2",
        control: Control::Tour(&[
            "Pulsa el círculo de arriba a la derecha del canvas: como la app, claro u oscuro.",
            "Lo exportado sale siempre con sus colores de verdad, sobre blanco.",
        ]),
    },
    Feature {
        icon: "spark",
        title: "Adoptar una memoria anterior",
        about: "Si ya tienes una carpeta «Memoria» de otra versión, Drasil la adopta y la pone \
                al día en lugar de crear otra. Tus hojas no se tocan.",
        since: "1.8.0",
        control: Control::Tour(&[
            "En Configuración › Inteligencia artificial, la fila «Rama de memoria» dice si \
             encontró una memoria de antes.",
            "Pulsa «Adoptar»: se registra con permiso para la IA y se le añade lo que falte.",
        ]),
    },
    Feature {
        icon: "spark",
        title: "Resumen de cada sesión",
        about: "Claude Code guarda en la rama de memoria un resumen de cada sesión: qué se \
                pidió, qué archivos cambió y cómo terminó. Al empezar la siguiente lee las \
                últimas del proyecto. Se hace en tu equipo, sin gastar tokens.",
        since: "1.8.0",
        control: Control::Tour(&[
            "En Configuración › Inteligencia artificial, crea la rama de memoria si aún no \
             la tienes.",
            "Activa «Resumen de cada sesión»: Drasil añade sus hooks a Claude Code.",
            "Abre una sesión nueva de Claude Code. Al cerrarla, su resumen aparece en \
             Sesiones, dentro de la rama de memoria.",
        ]),
    },
    Feature {
        icon: "table",
        title: "Bases con cuentas y resúmenes",
        about: "Columnas calculadas a partir de otras, con fechas y condiciones, y al pie de \
                cada columna su suma, su media o cuántas hojas la tienen.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Abre una Base y pulsa «Columnas», arriba.",
            "En «Fórmula», escribe un nombre y su cuenta, como precio * cantidad, y añádela.",
            "Pasa el ratón por el pie de una columna y pulsa «Resumir».",
        ]),
    },
    Feature {
        icon: "list",
        title: "Bases con botones",
        about: "Añade columnas, condiciones, vistas y hojas sin escribir YAML. Las tarjetas se \
                ordenan arrastrándolas y el calendario se ve también por semana.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Abre una Base: arriba están Columnas, Condiciones, Vistas y Hoja nueva.",
            "En un kanban, el «+» de una columna crea la hoja ya con ese valor; en el \
             calendario, el de un día.",
            "Arrastra una tarjeta sobre otra para dejarla delante.",
        ]),
    },
    Feature {
        icon: "hash",
        title: "Campos obligatorios y renombrar tipos",
        about: "Un tipo puede pedir que un campo se rellene siempre, y al cambiarle el nombre \
                cambia su etiqueta en todas las hojas.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Elige «Editar un tipo» en la paleta y escribe «obligatorio» tras el tipo de un \
             campo: empresa: texto obligatorio.",
            "Mientras falte, sale en rojo bajo el título de la hoja.",
            "«Renombrar un tipo», en la paleta, cambia el tipo y su etiqueta.",
        ]),
    },
    Feature {
        icon: "canvas",
        title: "Tableros que enseñan tus hojas",
        about: "Las tarjetas llevan dentro el principio de la hoja o la imagen, y las hojas se \
                arrastran desde el explorador.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Abre un tablero y arrastra hasta él una hoja del explorador.",
            "Estira la tarjeta para ver más; doble clic abre la hoja.",
            "Elige varias y pulsa Editar selección → Crear hoja con la selección: cita cada \
             una y escribe sus flechas.",
        ]),
    },
    Feature {
        icon: "restart",
        title: "Tableros a la par con Obsidian",
        about: "Un tablero y su .canvas se mantienen iguales: lo que cambias en uno aparece en \
                el otro.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Abre un tablero.",
            "En la paleta, elige «Sincronizar tablero con Obsidian (.canvas)».",
            "Elígelo otra vez para dejar de hacerlo.",
        ]),
    },
    #[cfg(any(windows, target_os = "macos"))]
    Feature {
        icon: "key",
        title: "Elige el atajo de la captura rápida",
        about: "Si ⌃⌥Espacio o Ctrl+Alt+Espacio ya los usa otro programa, pon los tuyos.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Abre Configuración › Escritura › Captura rápida.",
            "Pulsa «Teclas del atajo» y luego las teclas nuevas.",
        ]),
    },
    Feature {
        icon: "vault",
        title: "Hojas de todas las ramas",
        about: "En la vista avanzada, una lista con las hojas de todas tus ramas, de la más \
                reciente a la más antigua.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Pon la vista avanzada en Configuración › Apariencia.",
            "En la barra lateral, pulsa «Hojas de todas las ramas».",
            "Abrir una hoja de otra rama cambia a ella.",
        ]),
    },
    Feature {
        icon: "sigma",
        title: "Ecuaciones editables en Word",
        about: "Las fórmulas de la hoja se exportan a Word como ecuaciones, no como imágenes, y \
                en HTML llevan MathML para los lectores de pantalla.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Escribe una fórmula, como $E=mc^2$, y exporta la hoja a Word.",
            "En Word, púlsala para cambiarla con su editor de ecuaciones.",
        ]),
    },
    Feature {
        icon: "pencil",
        title: "Subrayados de un PDF",
        about: "Lo que marcaste en un PDF pasa a una hoja, cada cita con el enlace a su página y \
                tu comentario.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Busca «Pasar los subrayados de un PDF» en la paleta y elige el archivo.",
            "Se abre la hoja «Subrayados de…». El PDF queda en adjuntos si no estaba en la rama.",
            "Si marcas más cosas, repítelo: solo se añade lo nuevo.",
        ]),
    },
    Feature {
        icon: "spark",
        title: "Preguntar a la rama",
        about: "La IA que ya tienes conectada responde con lo que dicen tus hojas, o resume la \
                rama. Antes de enviar nada ves qué hojas saldrían y su texto exacto.",
        since: "1.9.0",
        control: Control::Tour(&[
            "En Configuración › Inteligencia artificial, da permiso de «Leer» a la rama.",
            "Busca «Preguntar a la rama» en la paleta y escribe la pregunta, o déjala vacía para \
             un resumen.",
            "Quita las hojas que no quieras enviar y pulsa «Enviar».",
        ]),
    },
    Feature {
        icon: "mic",
        title: "Grabar audio en la hoja",
        about: "La grabación va directa a un archivo de adjuntos y deja su enlace donde estaba \
                el cursor. No sale de tu equipo.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Escribe / y elige «Grabación», o busca «Grabar audio» en la paleta.",
            "La primera vez, el sistema te pide permiso para usar el micrófono.",
            "Pulsa «Parar» abajo a la derecha. Para oírla, ⌘ o Ctrl + clic en su enlace.",
        ]),
    },
    Feature {
        icon: "link",
        title: "Abrir los archivos enlazados",
        about: "Un enlace a un PDF, un audio o un documento de la rama se abre con su programa.",
        since: "1.9.0",
        control: Control::Tour(&[
            "⌘ + clic (Ctrl + clic en Windows y Linux) en un enlace a un archivo.",
        ]),
    },
    Feature {
        icon: "restore",
        title: "Importar de Obsidian, Notion, Bear y Evernote",
        about: "Trae tus hojas con sus adjuntos, enlaces, etiquetas y tareas a una carpeta \
                nueva, sin pisar nada, y te deja un informe de lo que entró y lo que no.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Obsidian: en la paleta, «Importar una carpeta», y elige la de tu bóveda.",
            "Notion: exporta como «Markdown & CSV» y elige el ZIP con «Importar un archivo».",
            "Bear: haz una copia de seguridad (.bear2bk). Evernote: exporta un cuaderno (.enex).",
        ]),
    },
    Feature {
        icon: "footnote",
        title: "Notas al pie de cada página",
        about: "Al exportar a PDF, cada nota al pie sale en la página donde se cita, y no todas \
                juntas al final.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Escribe una nota al pie: [^1] en el texto y [^1]: con lo que dice.",
            "Exporta la hoja a PDF.",
        ]),
    },
    Feature {
        icon: "undo-time",
        title: "Deshacer una fusión",
        about: "Si fusionaste dos hojas y no era eso, vuelven las dos con sus enlaces.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Abre la paleta y elige «Deshacer la última fusión de hojas».",
            "Si cambiaste alguna de esas hojas después, Drasil te lo dice y no la pisa.",
        ]),
    },
    Feature {
        icon: "note",
        title: "Incrustaciones con imágenes y tablas",
        about: "La tarjeta de una hoja incrustada enseña sus imágenes y sus tablas, también de \
                una parte de la misma hoja, y sale entera al exportar.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Escribe ![[Nombre de una hoja]] en su propia línea.",
            "Para una parte de esta hoja: ![[#Un título]].",
            "Exporta a PDF, Word o HTML: el contenido va dentro, como cita.",
        ]),
    },
    Feature {
        icon: "enter",
        title: "Menús con las flechas",
        about: "Los menús de rama, propiedades, comentarios y editor se recorren sin ratón.",
        since: "1.9.0",
        control: Control::Tour(&[
            "Con el cursor en un bloque, Mayús+F10 abre su menú; muévete con las flechas.",
            "F6 pasa por la barra lateral, las pestañas, las propiedades y el texto.",
            "Escape cierra el menú y vuelve a donde estabas.",
        ]),
    },
    #[cfg(any(windows, target_os = "macos"))]
    Feature {
        icon: "link",
        title: "Webs en una pestaña",
        about: "Los enlaces a páginas web se abren junto a tus hojas, sin salir de la app.",
        since: "1.6.0",
        control: Control::Tour(&[
            "Pulsa con ⌘ + clic un enlace web de una hoja: se abre en una pestaña.",
            "Arriba tienes atrás, adelante, recargar, la dirección y «Abrir en el navegador».",
            "Para usar siempre tu navegador, apágalo en Configuración › Escritura.",
        ]),
    },
    Feature {
        icon: "kanban",
        title: "Kanban en una hoja",
        about: "Un tablero de tarjetas y columnas dentro de cualquier hoja, sin crear una Base.",
        since: "1.9.1",
        control: Control::Tour(&[
            "Escribe «/» en una línea vacía y elige Kanban.",
            "Añade tarjetas al pie de cada columna y arrástralas a la siguiente.",
            "En el menú de una tabla, «Ver como kanban» la convierte.",
        ]),
    },
    Feature {
        icon: "table",
        title: "Vistas de una Base",
        about: "Cada vista es una pestaña que se renombra, se duplica, se mueve o se elimina.",
        since: "1.9.1",
        control: Control::Tour(&[
            "Abre una Base y pulsa «+ Vista» para verla como kanban, tarjetas o calendario.",
            "La flecha de la pestaña elegida abre su menú, también para eliminarla.",
            "Eliminar una vista no borra ninguna hoja.",
        ]),
    },
    Feature {
        icon: "mic",
        title: "Oír audios en la hoja",
        about: "Las grabaciones y los enlaces a un audio se ven como un reproductor, con su onda.",
        since: "1.9.1",
        control: Control::Tour(&[
            "Graba con «/» › Grabación, o enlaza un audio en su propia línea.",
            "Pulsa el botón redondo para oírlo.",
            "Pulsa la onda, o arrastra por ella, para saltar a otro momento.",
        ]),
    },
    Feature {
        icon: "folder",
        title: "Hojas por carpetas",
        about: "La lista de la vista avanzada separa las carpetas de las hojas sueltas, y tiene buscador.",
        since: "1.9.1",
        control: Control::Tour(&[
            "Pulsa una carpeta para desplegarla.",
            "Escribe en «Buscar una hoja» para filtrar la lista.",
            "El botón de al lado vuelve a la lista por fecha.",
        ]),
    },
    Feature {
        icon: "reveal",
        title: "Encontrar la hoja abierta",
        about: "El camino de arriba de cada hoja lleva a su sitio en la barra lateral.",
        since: "1.9.1",
        control: Control::Tour(&[
            "Pulsa la rama, una carpeta o el nombre, arriba de la hoja.",
            "La barra lateral va hasta ahí y lo resalta unos segundos.",
        ]),
    },
    Feature {
        icon: "folder-open",
        title: "Mover y borrar carpetas",
        about: "Las carpetas se arrastran dentro y fuera de otras, se renombran y se borran.",
        since: "1.9.1",
        control: Control::Tour(&[
            "Arrastra una carpeta hasta otra, o sobre el nombre de la rama para sacarla.",
            "El clic derecho tiene «Sacar a la carpeta de arriba», «Renombrar carpeta» y «Eliminar carpeta».",
        ]),
    },
    Feature {
        icon: "image",
        title: "Pegar imágenes",
        about: "Una imagen copiada, o una captura de pantalla, se pega directamente en la hoja.",
        since: "1.9.1",
        control: Control::Tour(&[
            "Copia una imagen o haz una captura.",
            "Pégala en la hoja: se guarda en la carpeta adjuntos.",
        ]),
    },
    Feature {
        icon: "book",
        title: "Manual con buscador",
        about: "Un índice que se despliega por apartados y una búsqueda en todo el manual.",
        since: "1.9.1",
        control: Control::Tour(&[
            "Ábrelo desde la paleta con «Manual de usuario».",
            "Escribe lo que buscas, como «kanban», y elige un resultado.",
        ]),
    },
    Feature {
        icon: "alert",
        title: "Registro de errores",
        about: "Si Drasil se cierra solo, deja escrito qué falló en un archivo de tu equipo.",
        since: "1.9.2",
        control: Control::Tour(&[
            "Abre Configuración › Actualizaciones y ayuda.",
            "Pulsa «Mostrar archivo» en «Registro de errores» y envíalo al avisar del fallo.",
        ]),
    },
];

/// Qué enseñar al abrir la app.
#[derive(Clone, Debug, PartialEq)]
pub enum Welcome {
    /// Primera vez: todo, para configurarlo.
    Setup,
    /// Tras actualizar: lo que llegó después de esa versión.
    News { after: String },
}

impl Welcome {
    pub fn features(&self) -> Vec<&'static Feature> {
        ALL.iter()
            .filter(|f| match self {
                Self::Setup => true,
                Self::News { after } => newer(f.since, after) && !newer(f.since, VERSION),
            })
            .collect()
    }
}

impl Welcome {
    /// Las novedades de la última versión que trajo funciones, para volver a verlas cuando
    /// se quiera. En una versión de solo correcciones, las de la anterior.
    pub fn latest() -> Self {
        let newest = |below: &str| {
            ALL.iter()
                .map(|f| f.since)
                .filter(|v| newer(below, v))
                .fold("0.0.0", |a, b| if newer(b, a) { b } else { a })
        };
        let shown = ALL
            .iter()
            .map(|f| f.since)
            .filter(|v| !newer(v, VERSION))
            .fold("0.0.0", |a, b| if newer(b, a) { b } else { a });
        let after = newest(shown);
        Self::News {
            after: after.to_owned(),
        }
    }
}

/// `installed`: ya había bóvedas o preferencias. `seen`: la versión que se vio la última vez.
pub fn pending(installed: bool, seen: Option<&str>) -> Option<Welcome> {
    let after = match seen {
        None if !installed => return Some(Welcome::Setup),
        None => BEFORE_WELCOME,
        Some(seen) => seen,
    };
    let news = Welcome::News {
        after: after.to_owned(),
    };
    (!news.features().is_empty()).then_some(news)
}

/// Si `a` es una versión posterior a `b`. Lo que no se entienda cuenta como 0.
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> [u64; 3] {
        let mut out = [0; 3];
        let core = v.split(['-', '+']).next().unwrap_or("");
        for (slot, part) in out.iter_mut().zip(core.split('.')) {
            *slot = part.trim().parse().unwrap_or(0);
        }
        out
    };
    parts(a) > parts(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("1.1.0", "1.0.0"));
        assert!(newer("1.10.0", "1.9.3"));
        assert!(newer("2.0.0", "1.99.99"));
        assert!(!newer("1.0.0", "1.0.0"));
        assert!(!newer("1.0.0-beta.1", "1.0.0"));
        assert!(!newer("0.9.0", "1.0.0"));
    }

    #[test]
    fn first_launch_sets_everything_up_and_updates_show_only_what_is_new() {
        assert_eq!(pending(false, None), Some(Welcome::Setup));
        assert_eq!(Welcome::Setup.features().len(), ALL.len());
        // Quien usaba la 1.0.0 nunca vio la bienvenida: ve lo nuevo desde entonces.
        let news = pending(true, None).unwrap();
        assert_eq!(
            news,
            Welcome::News {
                after: "1.0.0".into()
            }
        );
        let titles: Vec<_> = news.features().iter().map(|f| f.since).collect();
        assert!(!titles.is_empty());
        assert!(titles.iter().all(|v| newer(v, "1.0.0")));
        // «Novedades» siempre enseña algo: lo de la última versión que trajo funciones.
        let latest = Welcome::latest().features();
        assert!(!latest.is_empty());
        let since = latest[0].since;
        assert!(!newer(since, VERSION));
        assert!(latest.iter().all(|f| f.since == since));
        assert!(
            ALL.iter()
                .all(|f| f.since == since || !newer(f.since, since))
        );
        // Con la versión actual ya vista no hay nada que enseñar.
        assert_eq!(pending(true, Some(VERSION)), None);
        assert_eq!(pending(false, Some(VERSION)), None);
    }

    #[test]
    fn every_feature_version_is_published_in_the_changelog() {
        let log = include_str!("../CHANGELOG.md");
        for feature in ALL {
            assert!(
                !newer(feature.since, VERSION),
                "«{}» sale en {}, después de esta versión ({VERSION})",
                feature.title,
                feature.since
            );
            assert!(
                log.contains(&format!("## [{}]", feature.since)),
                "Falta el apartado {} de «{}» en CHANGELOG.md",
                feature.since,
                feature.title
            );
        }
        // Y lo nuevo de esta versión tiene su sitio en la bienvenida.
        assert!(
            log.contains(&format!("## [{VERSION}]")),
            "Falta el apartado de la versión {VERSION} en CHANGELOG.md"
        );
    }
}
