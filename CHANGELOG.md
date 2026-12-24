# Cambios

Cada apartado encabeza la página de su versión en GitHub. El proyecto sigue el [versionado semántico](https://semver.org/lang/es/).

## [1.9.3] - 2026-12-24

- Drasil ya no se cierra al pasar a bloques una hoja que se había abierto en Markdown puro.

## [1.9.2] - 2026-12-23

- **Registro de errores**: si Drasil se cierra solo por un error interno, deja escrito qué falló y dónde en `errores.log`, en su carpeta de datos. Se abre desde Configuración › Actualizaciones y ayuda. No sale de tu equipo, ocupa como mucho 64 KB e intenta quitar el texto de tus hojas.
- **Licencia Apache 2.0**: Drasil pasa a ser software libre. El texto y los avisos de terceros van en el repositorio y en los paquetes.

## [1.9.1] - 2026-12-23

- **Kanban dentro de una hoja**: `/` › Kanban pone un tablero con sus columnas, sin crear una Base. Las tarjetas se arrastran, se escriben y se cambian ahí mismo, y pueden enlazar hojas. En el archivo es una tabla Markdown con `<!-- kanban -->` encima; cualquier tabla se puede ver así desde su menú.
- **Bases más fáciles**: las vistas son pestañas con su menú para renombrarlas, duplicarlas, moverlas, cambiar su forma y, por fin, **eliminarlas**. «+ Vista» explica cada una, un kanban nuevo trae ya sus columnas, y los botones dicen lo que hacen.
- **Audios en la hoja**: un enlace a un audio en su propia línea se ve como un reproductor, con botón de reproducir y la onda del sonido como barra de progreso.
- **Manual nuevo**: índice desplegable con los apartados de cada capítulo, buscador en todo el texto, capturas, los atajos con las teclas de tu sistema, y capítulos propios para Kanban, Bases y Carpetas.
- **Vista avanzada por carpetas**: la lista separa las carpetas, que se despliegan, de las hojas sueltas, y tiene buscador. Las Bases salen ahí, entre las hojas. Un botón vuelve a la lista por fecha.
- **El camino de la hoja lleva a su sitio**: pulsar la rama, una carpeta o el nombre, arriba de la hoja, la busca en la barra lateral, despliega lo que haga falta y la resalta unos segundos.
- **Carpetas**: se pueden borrar, renombrar y arrastrar dentro y fuera de otras. Los enlaces, las imágenes y los audios de sus hojas siguen funcionando.
- **Borrar es inmediato**: la hoja o la carpeta sale de la lista en el momento, sin esperar a la papelera del sistema, y vuelve si algo falla.
- **Pegar imágenes** del portapapeles en una hoja: se guardan en `adjuntos`.
- **Permiso del micrófono**: Windows y Linux no lo piden a las apps de escritorio, así que lo pide Drasil la primera vez. Si está bloqueado, lo dice y abre los ajustes del sistema.
- En Windows, un campo recién abierto (como el nombre de una hoja nueva) podía verse activo y no dejar escribir hasta cambiar de aplicación.
- Renombrar una Base ya no la convierte en una hoja `.md`, y un canvas o una Base recién creados salen en la vista avanzada al momento.
- Escribir «-» y luego texto sin espacio ya no deshace la viñeta.

## [1.9.0] - 2026-12-23

- **Bases con cuentas**: columnas calculadas (`formulas`) con aritmética, `if()`, fechas y funciones, y resúmenes al pie de cada columna (suma, media, cuántas tienen valor…). Leen el formato de Obsidian y también las ve la IA con `query_base`.
- **Bases con botones**: Columnas, Condiciones, Vistas y Hoja nueva cambian la Base sin escribir YAML y sin tocar sus comentarios. En un kanban o en las tarjetas se arrastra una sobre otra para ordenarlas; el «+» de una columna o de un día crea la hoja ya en su sitio; el calendario se ve por semana, y las tarjetas enseñan la imagen de portada.
- **Tipos**: un campo puede ser obligatorio (`empresa: texto obligatorio`), que se ve en rojo mientras falte, y **Renombrar un tipo** cambia también su etiqueta en todas las hojas.
- **Tableros**: las tarjetas enseñan el principio de la hoja o la imagen; las hojas se arrastran desde el explorador; desde el navegador (en Linux) también se abren; «Crear hoja con la selección» cita cada hoja y escribe las flechas; y un tablero puede ir a la par con su `.canvas` de Obsidian, en los dos sentidos.
- **Captura rápida**: el atajo de todo el sistema se puede cambiar en Configuración › Escritura.
- **Hojas de todas las ramas**: en la vista avanzada, una lista con las de todas las ramas a la vez, de la más reciente a la más antigua. Abrir una cambia a su rama.
- **Ecuaciones editables en Word**: las fórmulas se exportan como ecuaciones de Word, y en HTML llevan además su MathML. Lo que Word no puede decir igual sigue yendo como imagen.
- `\binom` ya no se dibuja con la raya de una fracción.
- **Subrayados de un PDF** a una hoja: cada cita con el enlace a su página y tu comentario; al repetirlo solo se añade lo nuevo. Por MCP, `read_highlights`.
- **Preguntar a la rama** o resumirla con Claude Code: Drasil elige las hojas que tienen que ver, te enseña el texto exacto que saldría y solo lo envía si lo confirmas. La respuesta cita sus hojas y se puede guardar.
- **Conectar Claude Code** funciona también cuando Drasil se abre desde el Finder o el escritorio, donde antes podía no encontrar el programa. Si no está en las carpetas habituales, mira el `PATH` de tu terminal.
- **Grabar audio en la hoja**, con «/» › Grabación o desde la paleta: el sonido va directo a un archivo de `adjuntos` (`.m4a` en macOS, `.wav` en Windows y Linux) y la hoja guarda el enlace. Por MCP, `list_attachments` lista los adjuntos.
- **Enlaces a archivos**: ⌘/Ctrl + clic abre un PDF, un audio o un documento de la rama con su programa.
- **Importar** de Obsidian, Notion (Markdown & CSV), Bear y Evernote, o de una carpeta de Markdown: hojas, adjuntos, enlaces, etiquetas y tareas entran en una carpeta nueva, con un informe. Las tablas de Notion pasan a ser Bases. También por MCP, con `import`.
- **PDF**: las notas al pie salen al pie de la página que las cita; una muy larga sigue en la siguiente.
- **Deshacer una fusión**: la paleta tiene «Deshacer la última fusión de hojas», que devuelve las dos hojas y los enlaces a como estaban.
- **Incrustaciones completas**: las tarjetas de una hoja incrustada enseñan imágenes y tablas, se puede incrustar una parte de la misma hoja (`![[#Título]]`), y al exportar sale su contenido.
- **Menús con el teclado**: los menús de rama, propiedades, comentarios y editor se recorren con las flechas. Mayús+F10 abre el del bloque, la tabla o el comentario donde está el cursor, y F6 pasa también por las propiedades.
- Una etiqueta sola en su línea (`#persona`) se ve como etiqueta, no como título.
- Una hoja con título propio ya no sale en su propia consulta al exportarla.
- **Bloqueo con contraseña**: al arrancar, la lista de ramas tampoco se ve hasta que la escribes. Antes enseñaba sus nombres y carpetas y dejaba entrar en Configuración.
- Presentaciones: las incrustaciones y las consultas vivas enseñan su contenido en lugar de su código.
- El esquema ya no aplasta la hoja en un panel estrecho: se aparta mientras no quepan los dos.
- Configuración avisa si otro programa ya usa el atajo de la captura rápida.
- Un enlace a un apartado (`[[#Título]]`) ya no crea una etiqueta.
- El resumen de cada sesión ya no apunta como acciones las consultas, como `git ls-files` o `gh pr view`.

## [1.8.0] - 2026-12-21

- **Resumen de cada sesión**: con la rama de memoria creada, un interruptor de Configuración › Inteligencia artificial añade cuatro hooks a Claude Code, que la app pone al día al abrirse. Al acabar cada respuesta, al compactar y al terminar una sesión, Drasil guarda en `Sesiones/<proyecto>` lo que se pidió, los avances, los archivos cambiados, los comandos y la última respuesta. Al empezar la siguiente, Claude recibe el índice de la memoria y las cinco últimas sesiones del proyecto. Se hace en tu equipo, sin llamar a ningún modelo; lo que parece una clave se guarda como ‹oculto›, y con contraseña puesta no hace nada mientras la app está bloqueada.
- **Windows: los datos salen de AppData** y pasan a `C:\Users\<tú>\.drasil`, y se mueven solos al abrir la app. La app de escritorio de Claude da a sus procesos una copia privada de AppData, así que el servidor MCP y los hooks veían otros permisos, otras ramas y otro historial que Drasil. Pulsa **Conectar** después de actualizar.
- **Adoptar una memoria anterior**: si ya tienes una carpeta «Memoria» de otra versión o instalación, Configuración ofrece **Adoptar** en lugar de decir que ya existe. Drasil la registra y le añade las carpetas y los apartados del índice que falten, sin tocar tus hojas. La estructura de la memoria lleva versión, y al abrir la app se pone al día sola.

## [1.7.2] - 2026-12-21

- **Presentaciones completas**: las diapositivas enseñan tablas, imágenes, casillas, fórmulas y bloques de código, con el texto a la medida de la pantalla, una transición al pasar y una barra de progreso. Si una diapositiva no cabe, la letra se encoge hasta que quepa; las columnas de las tablas toman el ancho de su contenido y los comentarios no salen. El fondo es opaco aunque la ventana sea translúcida. 1 a 9 saltan a una diapositiva y F pone la pantalla completa.
- **La lista de hojas con el teclado**: en la vista avanzada, F6 y ⌘/Ctrl+0 llevan a la lista de hojas (antes iban al árbol, que ahí no se ve). Flechas, Intro, Espacio, F2, Supr, Mayús+F10 y saltar escribiendo el nombre.
- **Arrastrar hojas en Windows**: las hojas de la lista se sueltan en una carpeta de la barra lateral (se mueven), en «Todas las hojas» (van a la raíz), en un panel (se abren) o fuera de la ventana, que en Windows no hacía nada.
- **Papelera en una ventanita**: sale de la barra lateral y se abre desde su botón de abajo. Lo que borras aparece en ella al momento, sin esperar a que se relea la rama.
- **Canvas renovado**: puntas y figuras se eligen por su dibujo, con iconos propios; las tablas se insertan señalando su tamaño en una rejilla, como en un procesador de textos; seis colores a mano y un punto que enseña el grosor; atajos de una letra (V, H, P, E, T, N, R, O, L, A) y bandejas que entran con una animación breve.
- **Dibujar sin interfaz**: un botón del canvas (o Ctrl/⌘+.) oculta las herramientas; mientras trazas, la interfaz se aparta sola.
- **Canvas claro u oscuro**: sigue al tema de la app, al momento, y se puede cambiar solo para el tablero desde su círculo de arriba. Los trazos y fondos neutros se pintan al revés de noche; al exportar salen con sus colores.
- Vista avanzada: plegar o desplegar una sección ya no vuelve a animar todas las demás como al abrir la app.
- Vista avanzada: pasar el ratón por la cabecera Ramas ya no ilumina todas las cabeceras, y las de Estados, Etiquetas y las demás se iluminan al pasar por ellas.
- Los botones redondos ya no enseñan esquinas cuadradas al pasar el ratón.

## [1.7.1] - 2026-12-20

- Yggdrasil ahora se llama **Drasil**, más fácil de pronunciar. Con el nombre cambian dos palabras en toda la app: las bóvedas son **ramas** y las notas son **hojas**. Las carpetas, los archivos y la carpeta `.yggdrasil` de cada rama no cambian, y las actualizaciones siguen llegando igual.
- Vista avanzada: cada sección de la barra lateral (Ramas, Estados, Marcadores, Etiquetas, Canvas y Agentes) va en su propia tarjeta, del mismo tono neutro, con su icono y su número, y se pliega o despliega pulsando su título; la flecha gira y el contenido entra con una animación breve.
- Vista avanzada: sección **Canvas** con los tableros de la rama, los más recientes primero, un + para crear otro y «Ver todos», que los pone en la lista.
- **Papelera de Drasil**, fija abajo en la barra lateral avanzada, junto al botón de Configuración: las hojas que borra Drasil (tú, o una IA por MCP) se guardan 30 días y vuelven a su sitio con un clic; si ya hay otra con su nombre, vuelven como «Nombre (restaurada)». No enseña lo que se borró con otros programas.
- **Cambios de la IA en detalle**: el botón «Ver cambios» de la sección Agentes abre una ventana con el historial de la rama, aunque ahora no haya ningún agente conectado. Cada cambio enseña las líneas quitadas y añadidas, y se puede abrir la hoja o revertirlo.
- La lista de hojas de la vista avanzada se rediseña: emoji o estado de la hoja a la izquierda, el principio de su texto, su estado, sus tareas, sus etiquetas como fichas y su carpeta. Al cambiar de sitio o de filtro, la lista entra con una animación.
- Arrastrar una hoja enseña una tarjeta más ancha, con icono y el título entero, que cuelga del puntero con un hilo y se balancea como un péndulo.
- Las hojas nuevas nacen en la carpeta en la que estás: ⌘N, la paleta, «Nueva hoja» y los botones de nuevo canvas, Base y plantilla usan la carpeta elegida en la vista avanzada o la última fila pulsada en el árbol, en vez de ir siempre a la raíz. El diálogo de crear tiene **Cambiar** para elegir otra carpeta de la rama.
- **Manual de usuario** dentro de la app, por capítulos: se abre desde la paleta («Manual de usuario»), el menú Drasil o Configuración › Actualizaciones y ayuda. Incluye los primeros pasos, la vista avanzada, la Papelera y los cambios de la IA.

## [1.7.0] - 2026-12-20

- Relaciones en las Bases: una propiedad que enlaza con otra nota (`proyecto: "[[Alfa]]"`) deja leer las propiedades de esa nota con `proyecto.estado`, o con la forma de Obsidian `proyecto.asFile().properties.estado`, en columnas, filtros y orden. Una lista de enlaces da la lista de valores. La columna de una relación abre la nota enlazada. La tabla se rehace sola cuando sus notas o las enlazadas cambian, también desde otro programa.
- Servidor MCP: `set_property` rechaza un enlace a una nota que no existe, y `query_base` sigue las relaciones.
- Consultas vivas: un bloque `consulta` dentro de una nota (con «/» › Consulta) lista las notas que cumplen sus filtros (por etiqueta, propiedad, carpeta o texto) y se rehace solo al guardar cualquier nota. Es una Base en línea: admite también su YAML entero. Al exportar sale como la lista de ese momento.
- Bases: `file.hasText("palabra")` filtra por el texto de la nota.
- Servidor MCP: la `definition` de `query_base` se lee como un bloque `consulta`, para probarlo antes de escribirlo.
- Tipos («supertags»): una etiqueta como `#persona` declara sus campos y su plantilla en `.yggdrasil/types/persona.md`. Las notas con esa etiqueta enseñan bajo el título los campos que les faltan, para rellenarlos. En la paleta: «Nuevo tipo», «Nueva nota de un tipo», «Editar un tipo», «Borrar un tipo» y «Abrir la Base de un tipo», una tabla de sus notas con sus campos como columnas.
- Vaciar el valor de una propiedad bajo el título la quita de la nota.
- Servidor MCP: `list_types`; `create_note` acepta `type` y `properties`, valida los campos del tipo y aplica su plantilla.
- Bases: vistas kanban (`groupBy`: columnas por el valor de una propiedad; arrastrar una tarjeta lo cambia en la nota), tarjetas (con portada e icono) y calendario (`date`: cada nota en su día del mes).
- Servidor MCP: `query_base` dice el tipo de la vista y, en un kanban o un calendario, el grupo de cada fila.
- Tableros de Obsidian (JSON Canvas, `.canvas`): salen en el explorador y al abrirlos se importan a un `.ycanvas` al lado. «Exportar tablero a JSON Canvas (Obsidian)» en la paleta escribe el `.canvas` del tablero abierto. El aviso dice cuántos elementos no tenían equivalente.
- Servidor MCP: `create_canvas` y `read_canvas` aceptan rutas `.canvas`.
- Tableros: tarjetas que llevan a una nota de la bóveda, a un PDF o imagen, o a una web. En la paleta, «Añadir nota al tablero» y «Añadir PDF o imagen al tablero»; en el tablero, la herramienta «Enlace» crea una tarjeta web. Doble clic abre la tarjeta. Van y vuelven como tarjetas `file` y `link` de JSON Canvas.
- Servidor MCP: `create_canvas` acepta tarjetas `note`, `file` y `link`, y `read_canvas` las devuelve con su tipo.
- Captura rápida: ⌃⌥Espacio (Ctrl+Alt+Espacio en Windows) abre desde cualquier programa una ventanita que apunta, con la hora, en la nota del día o en «Bandeja de entrada». En Linux, `yggdrasil --captura` en un atajo del escritorio. Se ajusta en Configuración › Escritura.
- De tablero a nota: «Crear nota con la selección» en el tablero escribe junto a él una nota con las tarjetas elegidas, enlazada a cada una, la pone como tarjeta y la abre.
- La barra de arriba de una nota ya no repite su nombre: solo enseña sus carpetas, porque el nombre está en grande encima del texto (ahí se renombra).
- Vista avanzada, en Configuración › Apariencia o en la bienvenida: la barra lateral enseña todas las bóvedas a la vez (se cambia de una a otra con un clic, sin elegirla en un menú) y, al lado, la lista de notas de la bóveda, de una carpeta o de las plantillas, de la más reciente a la más antigua. Se pasa de una vista a otra al momento, sin reiniciar; la vista simple no cambia.
- Cada bóveda puede llevar un emoji y un nombre propios, sin cambiar su carpeta: clic derecho sobre ella en la vista avanzada. Se ven también en el selector de bóvedas y en la pantalla de inicio.
- Estados de las notas en la vista avanzada: activa, en espera, completada o descartada, con su icono de color. Se cambian bajo el título de la nota y se guardan en la propiedad `estado` (se lee también un `status` de otra app). La barra lateral cuenta las notas de cada estado; pulsar un estado o una etiqueta filtra la lista, y los dos filtros se suman.
- La lista de notas de la vista avanzada enseña en dos líneas el estado y el título, y debajo hace cuánto se editó, un círculo con las tareas hechas («2 de 5 tareas» al pasar el ratón), dos etiquetas como mucho («+N» si hay más) y la carpeta.
- En la vista avanzada, la flecha de «Nueva» abre un menú con «Nota vacía», cada plantilla de la bóveda, «Nueva plantilla…» y «Ver las plantillas». La nota nueva va a la carpeta que se está viendo.
- Sección «Agentes» en la barra lateral de la vista avanzada, bajo las etiquetas: los asistentes conectados por MCP (con un punto verde si trabajan ahora), qué herramienta usaron y cuándo, y los últimos cambios que hicieron en la bóveda. Pulsar un cambio abre la nota y resalta la línea que cambió. Plegada, solo ocupa su título.
- Arrastrar una nota fuera de la ventana, desde la lista de notas o el explorador, la entrega como archivo a otra app: un asistente de IA, una terminal (que pega su ruta) o el Finder. En macOS y en Linux con Wayland.
- Servidor MCP: cada conexión se anuncia a la app mientras dura, y `list_changes` devuelve quién está conectado y los últimos cambios de una bóveda con su número para `undo_change`.
- Servidor MCP: `set_status` pone o quita el estado de una nota, y `search_notes` acepta `status` para buscar por él.
- Servidor MCP: `set_vault_look` pone el nombre y el icono de una bóveda, y `list_vaults` los devuelve.
- Bóveda de ejemplo en `examples/boveda-pruebas`, con una nota «Léeme» que dice qué probar de cada función de la 1.6 y la 1.7.

## [1.6.0] - 2026-12-18

- Al dividir la ventana, los paneles ya no se ven blanquecinos con las ventanas translúcidas: la línea que los separa ocupa solo 1 px.
- Markdown puro con la vista previa al lado: al desplazar uno, el otro le sigue en la misma proporción, así siempre se ve lo que se edita.
- Menos memoria: al cerrar notas, la vista previa o una bóveda, y al pasar a otro programa, Yggdrasil suelta las imágenes y lecturas guardadas que ya no se ven y devuelve al sistema la memoria libre.
- Nota de hoy (Ctrl/⌘ + Mayús + D): una nota por día en la carpeta del diario, creada con su plantilla. La carpeta, el nombre de cada día y la plantilla se eligen en Configuración › Escritura.
- Plantillas de nota: notas modelo con {{titulo}}, {{fecha}} y {{hora}}, guardadas en la carpeta de sistema `.yggdrasil/templates` de cada bóveda, que se crea con ella y no sale en la barra lateral. «Nueva plantilla», «Editar una plantilla» y «Borrar una plantilla» en la paleta, y «Convertir en plantilla» en el menú de una nota guarda una copia. Las de una carpeta Plantillas antigua se siguen ofreciendo.
- Notas únicas, tituladas con la fecha y la hora, y una orden para abrir una nota al azar.
- Modo foco (Ctrl/⌘ + Mayús + M): solo la nota, sin barra lateral ni pestañas, con el renglón que se escribe en el centro.
- Esquema de la nota (Ctrl/⌘ + Mayús + O): un panel con sus títulos que lleva a cada uno.
- Marcadores (Ctrl/⌘ + Mayús + B): notas, títulos y búsquedas a mano en la barra lateral, guardados fuera de la bóveda.
- Servidor MCP: daily_note, list_templates, random_note, read_outline, list_bookmarks y add_bookmark; create_note acepta template y unique, y read_note lee una sola sección.
- Notas al pie: `[^1]` en el texto y `[^1]: …` en su propia línea, como en Obsidian y GitHub. Se ven con el número volado y su texto al pasar el ratón; pulsar el número lleva a la nota. Las notas se leen juntas en un recuadro al final, con ↩ para volver al texto, y se editan al pulsarlas. Se insertan con «/» y salen como notas al pie reales al exportar: notas de Word, enlaces de ida y vuelta en HTML y una lista al final en PDF.
- Servidor MCP: add_footnote pone una nota tras un texto con el siguiente número libre.
- Etiquetas: `#idea` y `#grupo/sub` en el texto (no en código ni en enlaces) y la propiedad `tags`. Se ven como píldoras; al pulsarlas, la paleta busca las notas que las llevan (también escribiendo `#etiqueta` en la paleta). La barra lateral las muestra en árbol con cuántas notas tiene cada una, y el Mapa de notas las dibuja como nodos, con un botón para ocultarlas.
- Servidor MCP: list_tags, tag_note y rename_tag (en toda la bóveda, deshecho de una vez con undo_change); search_notes acepta tag.
- Plegar listas: un triángulo junto a cada viñeta con sub-viñetas las oculta, y se recuerda por nota en la carpeta de datos, no en el archivo. «Entrar en la viñeta» (menú ⠿) deja solo su rama, con una ruta para volver; Escape sale.
- Servidor MCP: read_note acepta item para leer una viñeta con sus hijas.
- Vista previa de enlaces: al dejar el ratón sobre un `[[enlace]]`, una tarjeta muestra el principio de su nota, ya con formato; con `[[Nota#Título]]`, desde ese título. Un ajuste en Configuración › Escritura hace que salga solo con ⌘/Ctrl.
- Fusionar y dividir notas: «Fusionar con otra nota…» añade la nota abierta al final de otra (con sus etiquetas), la manda a la papelera y lleva a la otra los enlaces que apuntaban a ella. «Extraer la selección a una nota nueva» la saca a una nota junto a la actual y deja un `[[enlace]]` en su lugar; los enlaces del trozo siguen llevando al mismo sitio.
- Servidor MCP: merge_notes y extract_note (por texto o por sección), que corrigen los enlaces igual que la app y se deshacen de una vez con undo_change.
- Diapositivas: «Presentar la nota» la muestra a pantalla completa, una diapositiva por cada `---` en su propia línea (no dentro de código), con las flechas, la barra espaciadora o un clic para moverse y Escape para salir.
- Bloqueo con contraseña (Configuración › Bóvedas y rendimiento): se pide al abrir y, si se elige, tras 5, 15 o 60 minutos sin teclas ni clics; «Bloquear ahora» en la paleta. Solo se guarda la huella de la contraseña (PBKDF2-SHA256 con sal). Bloqueada, la ventana no enseña ninguna nota.
- Servidor MCP: con la app bloqueada (o cerrada, si hay contraseña) rechaza toda petición explicando por qué.
- Extraer la selección: atajo ⌘⇧E y, además de crear una nota nueva, se puede elegir una que ya exista para añadir el trozo al final.
- Las notas al pie se editan dentro de su recuadro, sin ver el Markdown: la marca `[^1]:` se queda como su número volado.
- Propiedades bajo el título de la nota, con tipo (texto, número, fecha, casilla, lista o enlace): se añaden con «estado: hecho», se editan en su sitio y se guardan en el principio YAML sin tocar lo que no se entienda. «Propiedades de la bóveda» en la paleta lista cada clave con su recuento y su tipo, y la renombra en todas las notas.
- Servidor MCP: `read_note` con `properties` devuelve las propiedades ya interpretadas; `set_property` las cambia validando el tipo; `list_properties` y `rename_property` trabajan en toda la bóveda; `search_notes` acepta condiciones en `where` (`estado = hecho`, `fecha >= 2026-01-01`).
- Menciones sin enlazar al final de cada nota: las notas que escriben su nombre o uno de sus `aliases` sin `[[ ]]` (fuera del código y de los enlaces), con un botón «Enlazar» que convierte la mención en enlace en su sitio. Solo se buscan al pedirlo.
- Servidor MCP: `unlinked_mentions` lista esas menciones con su línea y `link_mention` convierte una en enlace.
- Notas parecidas al final de cada nota: las que comparten palabras y etiquetas y aún no están enlazadas, con el motivo y un botón «Enlazar» que las añade al apartado «Relacionado». Se calcula en local, solo al pedirlo.
- Servidor MCP: `related_notes` con `unlinked_only` devuelve esas notas parecidas sin enlazar y por qué se parecen.
- Diario continuo (⌘⇧J): los días del diario uno tras otro en una pestaña, del más reciente al más antiguo. Solo se leen los días cerca de la vista y se sueltan al alejarse; la fecha abre el día para editarlo.
- Servidor MCP: `read_journal` devuelve los días entre dos fechas, con su texto y por páginas.
- Espacios de trabajo: «Guardar espacio de trabajo…» recuerda con un nombre los paneles y pestañas abiertos (notas, mapa y diario), y «Cambiar de espacio de trabajo» vuelve a ellos; lo que no está en el espacio se cierra, tras guardar los cambios, y se suelta. Se guardan por bóveda en la carpeta de datos.
- Webs en una pestaña (Windows y macOS): los enlaces web de una nota se abren junto a ella, con atrás, adelante, recargar, la dirección y un botón para abrirlos en el navegador. Se apaga en Configuración › Escritura. La página se suelta de la memoria al dejar de verla.
- Temas propios: archivos JSON con los colores, el redondeo y la letra de la app, en Configuración › Apariencia › Colores. «Crear» hace uno de partida con los colores de fábrica. Los plugins pueden traer los suyos en su carpeta `themes`.
- Historial de la nota: antes de editar una nota se guarda una copia de cómo estaba, como mucho una cada cinco minutos, en la carpeta de datos. Desde la paleta se ve qué cambió desde cada una y se restaura. Los días y el espacio que ocupan se eligen en Configuración › Historial.
- Servidor MCP: `list_snapshots` y `read_snapshot` leen esas copias, o en qué se diferencian de la nota de ahora. Restaurar queda en la app.
- Contraseña: el campo tiene cursor y ya no se sale de su caja, un botón con el ojo enseña lo escrito mientras se pulsa, avisa si Bloq Mayús está activo y, tras tres fallos, hace esperar unos segundos antes de probar otra vez.
- Fórmulas matemáticas en LaTeX: `$$…$$` en su propio párrafo o un bloque ` ```math ` se ven compuestas con el algoritmo de TeX y la letra New Computer Modern Math, la misma familia que LaTeX. Al pulsarlas se edita su LaTeX; lo que no se entiende se queda como texto con el motivo debajo. Dentro de una frase, `$…$` se ve compuesta en su renglón y se vuelve LaTeX al poner el cursor encima; los precios como «5 $ y 10 $» no se confunden con fórmulas. Se insertan con «/» › «Fórmula», y al exportar salen compuestas: en trazos en PDF, como dibujos con el color del texto en HTML y como imágenes en Word. En el archivo queda el LaTeX tal cual, compatible con Obsidian y GitHub.
- Macros propias en las fórmulas: `\newcommand`, `\renewcommand`, `\def` y `\DeclareMathOperator` en cualquier fórmula valen para toda la nota, y las de `.yggdrasil/macros.tex` para toda la bóveda.
- Ecuaciones numeradas: `equation`, `align`, `gather` y `multline` se numeran a lo largo de la nota, y `\eqref{…}` y `\ref{…}` citan las que llevan `\label{…}`, antes o después. También `\pmod` y `\bmod`.
- «/» › «Fórmula en línea» y el botón Σ de la barra de formato, que envuelve la selección en `$…$` o la saca.
- Servidor MCP: `check_formula` compone una fórmula con el mismo motor que la app y dice si se puede pintar o por qué no, antes de escribirla en una nota. Con `vault`, usa las macros de la bóveda.
- Servidor MCP: `search_notes` con `formulas: true` busca dentro de las fórmulas, como `\nabla`.
- Referencias de bloque: «Copiar referencia» en el menú ⠿ de un párrafo o una viñeta (o en la paleta) le pone un nombre `^id` al final y copia `[[Nota#^id]]`, que lleva justo a ese bloque. En un título copia `[[Nota#Título]]`. Compatible con Obsidian.
- Incrustaciones: `![[Nota#^id]]`, `![[Nota#Título]]` o `![[Nota]]` en su propia línea se ven como una tarjeta de solo lectura con ese bloque, ese apartado o el principio de la nota, con un botón para ir al original. Al guardar el original, la tarjeta se actualiza.
- Servidor MCP: `block_ref` le pone nombre al bloque que contiene un texto y devuelve la referencia; `read_note` con `block` lee solo ese bloque.
- Bases: un archivo `.base` (el formato de Obsidian) se abre como una tabla de notas con sus propiedades como columnas, filtros (`file.inFolder`, `file.hasTag`, comparaciones…), orden y varias vistas. Pulsar una celda cambia la propiedad en su nota; pulsar un título ordena. «Nueva Base» en la paleta o en el menú de una carpeta. El formato está en [docs/bases.md](docs/bases.md).
- Servidor MCP: `query_base` devuelve las filas de una Base (guardada o al vuelo) por páginas y `create_base` crea una sin pisar ninguna.
- Servidor MCP: `save_template` guarda una plantilla nueva, desde un texto o desde una nota, sin pisar ninguna; `list_templates` dice en qué carpeta están.
- Títulos propios: la propiedad `title` da a una nota un nombre con espacios distinto del de su archivo, y se ve en la cabecera, la pestaña, la barra lateral, la paleta y la búsqueda. «Poner un título propio a la nota» en la paleta; al editar el título se cambia esa propiedad y no se renombra el archivo. Los enlaces siguen usando el nombre del archivo.
- Todo con el teclado: F6 y Mayús + F6 pasan entre el árbol de notas, las pestañas y la nota, y ⌘/Ctrl + 0 va al árbol. En el árbol, las flechas eligen, abren y cierran carpetas, Intro abre la nota (Espacio sin dejar el árbol, ⌘ + Intro en otra pestaña), las letras saltan a un nombre, F2 renombra, Supr manda a la papelera y Mayús + F10 abre el menú de la fila. En las pestañas, ← → cambian de una a otra y Supr la cierra. Los menús se recorren con las flechas y, fuera de la nota y de los campos, Tab recorre los botones.
- «Propiedades de la bóveda» sale al instante: las claves, sus tipos y en cuántas notas está cada una se leen del índice de la bóveda, sin volver a abrir las notas.
- Un tablero abierto ya no se queda a la vista por encima de la pantalla de bloqueo.
- Novedades y Configuración ya no se salen de una ventana pequeña: con muchos pasos, Novedades muestra una barra con «3 de 36» en lugar de los puntos, y en Configuración los controles bajan bajo su texto si no caben.

## [1.5.0] - 2026-12-17

- Configuración y bienvenida salen como paneles encima de la ventana, no como ventanas aparte: entran con un resorte suave, se cierran con Esc, con la X o pulsando fuera, y devuelven el foco a la nota. Si la ventana es estrecha, la barra lateral se queda en iconos.
- Configuración ordenada en siete grupos: Apariencia, Escritura, Bóvedas y rendimiento, Inteligencia artificial, Plugins, Historial, y Actualizaciones y ayuda. Cada página explica para qué sirve y reúne los ajustes por tema. «Tu nombre» y la vista previa pasan a Escritura; la carpeta de bóvedas nuevas y el rendimiento, a Bóvedas y rendimiento.
- Pantalla de arranque: las facetas del logo se ensamblan y aparece el nombre. Con «Reducir movimiento» solo hay un fundido corto.
- Formas más suaves y menús más compactos: botones en píldora, paneles con esquinas amplias y un brillo suave arriba, filas de menú de 30 px y títulos de grupo en los menús largos. Cambiar de página en Configuración o de paso en la bienvenida se anima.
- Clic con la rueda del ratón sobre una nota de la barra lateral: se abre en una pestaña nueva sin salir de la que lees; si no hay nada abierto, como un clic normal.
- Selector de bóvedas rehecho como pantalla principal: cabecera con el logo, tarjetas de cristal y las teclas 1 a 9 para abrir cada bóveda.
- Bordes iluminados y fondo de cristal también en la barra lateral y el área de notas, y los paneles flotantes ya no dejan pasar el ratón: el asa de la barra lateral y los efectos de debajo no reaccionan mientras hay un panel encima.
- La pantalla de arranque pierde la onda para quedarse con el cristal que se ensambla.
- Servidor MCP: `create_canvas` crea un tablero con elementos y flechas ya colocados, `read_canvas` lo lee y `list_notes` muestra los tableros.
- «Convertir en» de un bloque de código ofrece «Dibujo», así un dibujo que se pasó a código vuelve a ser dibujo sin perder los trazos; elegir «Código» en un dibujo quita solo la etiqueta, no el contenido.
- Dibujos, diagramas y gráficos se pintan una vez en una imagen y se reutiliza al desplazar la nota: el scroll ya no se traba con dibujos grandes.
- La barra a lo ancho de las tablas es más gruesa y ya no se traba al arrastrarla aunque el cursor se salga de ella; pulsar en su pista la lleva ahí. La nota tiene una barra vertical que aparece al pasar el cursor por el borde derecho.

## [1.4.0] - 2026-12-16

- Bloques de código: un botón junto al nombre del lenguaje copia el bloque entero, sin las vallas. Al pulsarlo se vuelve una marca un momento.
- Actualizaciones: Yggdrasil busca versiones nuevas al abrir y cada tres horas mientras sigue abierta. Al encontrar una sale un aviso abajo a la derecha; al pulsarlo se baja, se comprueba, la app se cierra para instalarla y vuelve a abrirse sola. En Windows ahora también se reabre al terminar el instalador.
- Tablas largas y anchas: la cabecera se queda arriba de la vista mientras se recorre la tabla, y la barra para desplazarla a lo ancho flota pegada al borde de abajo, sin tener que bajar hasta el final.
- Archivos SQL: los `.sql`, `.ddl`, `.pgsql`, `.psql` y `.mysql` salen en la barra lateral con el icono de su lenguaje y se editan como código, con colores.
- Diagrama de tablas: Ctrl/⌘ + Mayús + G dibuja las tablas y relaciones de todos los archivos SQL de la bóveda, con filtros por carpeta, lenguaje y nombre. Desde el diagrama se mueven, crean, renombran y borran tablas, se cambian columnas y se crean relaciones arrastrando; cada cambio se escribe en su archivo y Ctrl/⌘ + Z lo deshace.
- La IA edita SQL: el servidor MCP tiene `read_schema` y `edit_schema` para leer y cambiar el esquema de un archivo SQL, todo o nada, y los archivos SQL se crean, leen y editan como las notas.
- Menú de las pestañas: con clic derecho, «Cerrar», «Cerrar las demás» y «Cerrar todas»; lo que falte por guardar se guarda antes de cerrar.
- Plugins de la comunidad: Configuración › Plugins instala plugins desde una carpeta, un paquete `.tar.gz` o el catálogo comunitario (con suma SHA-256), enseña sus permisos antes de instalar, los activa, guarda sus ajustes y los desinstala. Un plugin es un proceso aparte que habla JSON-RPC por stdio; solo arranca cuando se usa y se desactiva tras tres caídas.
- Secciones de plugins en la barra lateral: bajo «Notas», plegadas hasta que se despliegan. Los plugins también añaden vistas en pestañas, botones en la barra de las notas y los SQL, órdenes en la paleta, entradas en los menús de notas, tablas y columnas, y tablas al diagrama SQL desde otros archivos (como migraciones). Guía para escribirlos en `docs/plugins.md`, con un ejemplo en Python.

## [1.3.2] - 2026-12-16

- Tablas anchas: la rueda del ratón vuelve a bajar por la nota en vez de mover la tabla de lado. Para verla entera hay una barra fina debajo que se arrastra, y también sirven Mayús + rueda y el desplazamiento horizontal del touchpad.

## [1.3.1] - 2026-12-16

- Las tablas ya no se salen de su sitio: el texto largo se parte dentro de su columna.
- Markdown puro: la vista previa con formato aparece al lado dentro de la misma pestaña, en vez de abrir otro panel. El botón «Vista previa» la muestra u oculta, y en Configuración › General se elige si sale sola al pasar a Markdown puro.
- Comentarios: «Resolver» pasa a llamarse «Cerrar», y una papelera borra el comentario con sus respuestas. «Borrarlos», bajo la lista, quita los que ya estaban cerrados.
- Menú + y «/»: se busca por el principio de cualquier palabra, por sinónimos o por abreviaturas como «/t1» (Título 1) o «/lnum» (Lista numerada). Intro elige la opción que más se parece.

## [1.3.0] - 2026-12-16

- Enlazar una nota desde la barra de formato: selecciona un texto, pulsa «Enlazar nota» y elige la nota (o créala). El texto seleccionado queda como texto del enlace, `[[Nota|texto]]`.
- Comentarios desde la app: selecciona un trozo y pulsa «Comentar» en la barra de formato. Con el cursor en un trozo resaltado se ve su comentario, y en la lista del final de la nota se responde y se resuelve cada uno. Se firman con «Tu nombre», en Configuración › General, o con el usuario del sistema. La IA también responde a un comentario (`add_comment` con `reply_to`).
- Markdown puro: el botón </> de la barra de la nota muestra el archivo tal cual, editable como texto, con colores para títulos, negritas, cursivas, enlaces [[…]], código, listas, citas y propiedades. «Vista a un lado» abre la nota con formato a la derecha y se actualiza al escribir. Se puede abrir siempre así desde Configuración › General.
- Dibujo a mano alzada: «Dibujo» en el menú + o «Insertar dibujo» en la paleta abre un lienzo con lápiz, goma, seis colores y tres grosores. Los trazos se suavizan y se guardan en un bloque ` ```sketch ` que otras apps muestran como código. Al exportar a HTML, PDF o Word sale como imagen.
- Los datos que se guardan dentro de las notas usan nombres en inglés: el bloque de comentarios es `<!-- yggdrasil:comments` con `author`, `date`, `text`, `resolved` y `reply_to`. Las notas de la 1.2.0 se siguen leyendo y pasan al formato nuevo la próxima vez que se comenta en ellas.

## [1.2.0] - 2026-12-16

- Comentarios: la IA puede comentar un trozo de texto sin cambiarlo. Se resalta en la nota y los comentarios se leen al final. Crearlos desde la app llega en la 1.3.0. Se guardan como `<mark data-comment>` y un comentario HTML, que otras apps no muestran, y no salen al exportar. La IA los deja, los lista y los resuelve (`add_comment`, `list_comments`, `resolve_comment`).
- Actualizaciones desde la app: Yggdrasil busca versiones nuevas al abrir (como mucho una vez al día, y se puede apagar) o desde Configuración › General, y las instala con un botón. Comprueba el paquete con la suma SHA-256 publicada antes de instalarlo. En Linux con el paquete `.deb` hay que descargarla a mano.
- La IA usa tus notas como memoria enlazada: sigue los enlaces [[…]] de una nota y quién la enlaza (`note_links`), reúne las notas relacionadas a uno o dos pasos con una línea de cada una (`related_notes`), lee varias notas de una vez (`read_notes`) y enlaza ella misma lo que aprende (`link_notes`).

## [1.1.1] - 2026-12-16

- Un tramo de texto lleva un solo efecto: elegir otro reemplaza al que tenía en vez de sumarse.
- En el mapa, al arrastrar una nota solo la siguen sus vecinas; las demás se quedan quietas.
- Los paquetes se compilan solo al publicar una versión, sin repetir las pruebas que ya pasaron en la pull request.

## [1.1.0] - 2026-12-16

- Bienvenida: la primera vez deja elegir tema, ancho de las notas, ventanas translúcidas, rendimiento e IA; al actualizar enseña lo nuevo y deja activarlo. Se vuelve a abrir desde Configuración.
- Mapa de notas con ⌘G (Ctrl+G): todas las notas y sus enlaces, con búsqueda, filtro por carpeta y «Solo vecinos». Con 10 000 notas ocupa unos 70 MB.
- Rendimiento en Configuración: Ahorro gasta poca memoria; Rápido dibuja el mapa más nítido.
- Efectos de texto: Sacudir, Asentir, Temblar, Ondear y Florecer, desde la barra de formato. Se guardan como `<span class="…">`, que otras apps muestran como texto normal, y se animan también en el HTML exportado.
- Notas a todo el ancho de la ventana, como opción.
- Ventanas translúcidas que dejan ver el escritorio difuminado.

## [1.0.0] - 2026-12-15

- Enlaces entre notas con `[[Nota]]`, compatibles con Obsidian, y un buscador al escribir `[[`.
- Al final de cada nota, las que enlazan con ella.
- Renombrar o mover una nota corrige los enlaces que llevan a ella.
- Tablas que se editan como se ven: celdas con formato, filas y columnas desde un menú, y copiar y pegar con hojas de cálculo.
- Exportar una nota a PDF, Word o HTML desde la paleta o el menú de la nota.
- Gráficos de barras, líneas, áreas o circulares a partir de una tabla, también al exportar.
- Diagramas Mermaid de flujo, de secuencia y circulares, dibujados en la nota y al exportar.
- Elegir varias notas en la barra lateral para moverlas, exportarlas o enviarlas a la papelera de una vez.
- Mover notas a otra bóveda, que se puede crear o añadir en el mismo paso.
- Al exportar, las imágenes que quedan fuera de la bóveda (rutas absolutas, `../` o enlaces que salen) ya no se incrustan.

## [0.1.0] - 2026-12-14

Primera versión publicada.

- Edición de notas Markdown por bloques, con icono y cabecera.
- Bóvedas en carpetas normales, con pestañas, paneles divididos y paleta de órdenes.
- Memoria local con búsqueda, citas verificables, contextos aislados y exclusiones.
- Conexión opcional con asistentes de IA por MCP, con permisos por bóveda e historial reversible.
- Convivencia con los cambios que otros programas hacen en las notas.
- Temas claro y oscuro.
- Paquetes para Windows, macOS y Linux.
