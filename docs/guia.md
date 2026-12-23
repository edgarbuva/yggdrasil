# Guía de uso

[← Documentación](README.md)

## Primeros pasos

Drasil guarda tus **hojas** (archivos Markdown, `.md`) en **ramas**, que son carpetas normales de tu disco. Nada queda encerrado en la app: puedes abrir las mismas hojas con cualquier otro editor.

1. Crea una rama nueva o abre una carpeta que ya tengas desde el selector de ramas, arriba a la izquierda.
2. Pulsa **Nueva hoja** (⌘N) y escribe. Se guarda sola mientras escribes. La hoja nace en la carpeta en la que estás (la que pulsaste en la barra lateral); en el diálogo, **Cambiar** deja elegir otra.
3. Abre la **paleta** con ⌘K para buscar hojas por nombre o contenido y para cualquier orden de la app, también este manual.
4. En **Configuración** (⌘,) eliges el tema, la letra, la vista de la barra lateral y todo lo demás.

Este manual se abre desde la paleta («Manual de usuario»), desde el menú **Drasil › Manual de usuario** o desde **Configuración › Actualizaciones y ayuda**. A la izquierda, cada capítulo se despliega para ver sus apartados. Escribe en **Buscar en el manual** para encontrar una palabra en cualquier sitio, sin preocuparte de tildes ni mayúsculas: ↑ y ↓ eligen un resultado e Intro lo abre. Sin nada escrito, ↑ y ↓ cambian de capítulo. Escape borra la búsqueda y, después, cierra el manual.

## Ramas

Crea una nueva o abre una carpeta que ya tengas. Son carpetas normales con archivos `.md`. Las hojas siguen siendo tuyas: puedes abrirlas con cualquier otro editor.

Cada rama tiene un contexto. Las **globales** comparten las búsquedas de [Memorias](memoria.md). Las **aisladas** solo se consultan a sí mismas.

## Carpetas

Una carpeta de la rama es una carpeta del disco. Crea una con **Nueva carpeta** (⌘⇧N) o con el clic derecho sobre otra carpeta.

### Mover una carpeta, o sacarla de otra

Arrástrala hasta la carpeta en la que la quieras. Para sacarla de donde está, suéltala sobre el nombre de la rama (o, en la vista sencilla, en el hueco de debajo del árbol), que la lleva a la raíz, o elige **Sacar a la carpeta de arriba** en su menú. Los enlaces entre hojas y las imágenes siguen funcionando.

### Renombrar y borrar una carpeta

Las dos cosas están en el menú del clic derecho: **Renombrar carpeta** y **Eliminar carpeta**. Al borrarla desaparece de la lista en el momento, con todo lo que tiene dentro. Va a la papelera del sistema, de donde se puede recuperar entera, y sus hojas quedan además en la [Papelera de Drasil](#papelera-de-drasil) durante 30 días.

Si otro programa tiene abierto algo de la carpeta, Drasil lo dice y la deja donde estaba.

### Encontrar en la lista la hoja abierta

Arriba de cada hoja está su camino: la rama, las carpetas y el nombre. Pulsa cualquiera de ellos y la barra lateral va hasta ahí, despliega lo que haga falta y lo resalta unos segundos. Sirve también si la hoja es de otra carpeta o de otra rama que la que estás viendo.

### Varias hojas a la vez

En la barra lateral, **⌘-clic** añade o quita una hoja de la selección y **Mayús-clic** elige todas las que hay entre la última y la pulsada. Arriba aparece una barra con lo que se puede hacer con ellas; el clic derecho sobre una hoja elegida muestra lo mismo:

- **Mover a otra rama.**
- **Exportar** a PDF, Word o HTML: eliges una carpeta y cada hoja se guarda en su archivo, sin pisar ninguno que ya exista.
- **Enviar a la papelera**, tras confirmarlo.

**Esc** o la ✕ de la barra quitan la selección.

### Mover hojas a otra rama

Con una hoja o con varias, «Mover a otra rama…» lista las demás ramas. Las hojas van a la raíz de la que elijas. Si aún no existe, **Nueva rama…** la crea y la registra sin interrumpir el traslado; si es una carpeta que ya tienes pero no está entre tus ramas, **Elegir carpeta…** la añade.

- Si hay una hoja con el mismo nombre en el destino, esa no se mueve y se avisa.
- Entre discos distintos, la hoja se copia y el original va a la papelera.
- Si las hojas están excluidas de la memoria en esta rama, se pide permiso antes, porque la otra rama sí podría consultarlas.
- Los enlaces que apuntaban a ellas desde esta rama dejan de funcionar, y las imágenes que usan no se mueven con ellas.

## Canvas colaborativo

1. Pulsa el lápiz **Nuevo canvas** en el explorador o haz clic derecho en una carpeta y elige **Nuevo canvas aquí**. Escribe el nombre. La rama guarda un archivo independiente con extensión `.ycanvas`. Los canvas y sus adjuntos quedan fuera de Memorias.
2. En Windows y macOS dibuja directamente en la pestaña del canvas. En Linux, o si el motor integrado no está disponible, pulsa **Abrir editor en el navegador**: desde él también se abren las hojas de las tarjetas, en Drasil. Mantén la pestaña de Drasil abierta. Puedes trabajar sin internet y sin compartir.
3. Dibuja con **Pluma** o toca la pluma inferior para elegir un instrumento. El color y el grosor permanecen visibles abajo. Para mover el lienzo usa **Mano**. Con **Seleccionar** y **Editar** puedes modificar objetos. En **Menú** puedes guardar el encuadre como escena, activar la cuadrícula o elegir **Solo lápiz**.

### Tarjetas de hojas, PDFs y webs

Una tarjeta lleva a algo: una hoja de la rama, un archivo (un PDF o una imagen) o una página web. Se ve como una ficha con un icono (📝 hoja, 📕 PDF, 🖼️ imagen, 🔗 web) y su nombre, y se mueve, se une con flechas y se colorea como cualquier forma.

- **Hoja:** arrástrala desde el explorador hasta el tablero (vale con varias elegidas), o con el tablero abierto elige **Añadir hoja al tablero** en la paleta y luego la hoja.
- **PDF o imagen:** **Añadir PDF o imagen al tablero** abre el selector de archivos. Si el archivo está fuera de la rama, se copia a `adjuntos`.
- **Web:** en el tablero, **Herramientas → Enlace** y escribe la dirección.

Las tarjetas nuevas aparecen a la derecha de lo que ya hay. **Doble clic** abre la tarjeta: la hoja en una pestaña nueva junto al tablero, el PDF con la app del sistema y la web en el visor. Con **Alt + doble clic** se cambia el texto que enseña. **Editar selección → Abrir en Drasil** (o **Abrir web**) hace lo mismo que el doble clic.

Si la tarjeta tiene sitio (unos 110 puntos de alto), debajo del nombre enseña el principio de la hoja o la imagen, siempre al día. Estírala o encógela para ver más o solo el nombre.

El tablero guarda solo la ruta o la dirección, no el contenido: quien entra por la red local ve la tarjeta pero no puede abrir hojas de tu rama, solo las webs.

### De tablero a hoja

Selecciona varias tarjetas o textos y elige **Editar selección → Crear hoja con la selección**. Junto al tablero nace «Resumen de <tablero>.md» (o «… 2», «… 3» si ya existe; nunca pisa una hoja) con una viñeta por tarjeta, en orden de lectura, de arriba abajo y de izquierda a derecha:

- una tarjeta de hoja es un `[[enlace]]` a ella, con su principio citado debajo;
- una imagen se ve dentro de la hoja, y un PDF o una web son un enlace;
- un texto o una hoja adhesiva es su texto.

Las flechas entre lo elegido salen al final, en **Relaciones**: `[[Causa]] → [[Efecto]]: lo que ponga la flecha`.

La hoja nueva aparece en el tablero como tarjeta, a la derecha de lo elegido, y se abre en una pestaña para que escribas el resumen. Se puede desde Drasil o desde el navegador de tu equipo, no desde el de un invitado.

### Invitar desde una tablet o un teléfono

Conecta los dispositivos a la misma red local. Desde el editor integrado abre **Compartir y exportar → Compartir en la red local**. En el panel de Drasil confirma el acceso a la red y escanea el QR con la cámara del dispositivo o usa **Copiar enlace**. Abre la dirección completa en el navegador del invitado. Pulsa **Volver al lienzo** para seguir dibujando sin interrumpir la sesión. Si no conecta, comprueba que la red permita comunicación entre dispositivos y que el cortafuegos del anfitrión permita a Drasil recibir conexiones en esa red privada.

**Usa una red de confianza.** La conexión usa HTTP sin cifrado. Quien tenga el enlace y alcance el equipo puede ver, editar y descargar el contenido de ese canvas, incluidos los adjuntos. El enlace no concede acceso al resto de la rama. El cursor del anfitrión muestra el nombre de su equipo. Los navegadores invitados muestran el modelo disponible o el tipo de dispositivo. Los nombres repetidos se numeran. En **Menú → Mi nombre** puedes elegir un alias para esta sesión o dejarlo vacío para restaurar el nombre automático. Estos nombres no se guardan en el archivo. La vista es independiente salvo que active **Seguir al anfitrión**.

Pulsa **Dejar de compartir** para retirar el acceso sin cerrar el editor local. Al volver a compartir se genera otro enlace. Las copias descargadas permanecen en los dispositivos. Cerrar la última pestaña del documento en Drasil, cambiar de rama o salir de la aplicación termina la sesión. Renombrar, mover o eliminar el archivo también cierra las pestañas del canvas. Espera a que todos vean **Guardado** antes de hacerlo.

### Recuperar y exportar

Si Drasil avisa que hay cambios pendientes al cerrar, pulsa **Cancelar** para mantener la sesión abierta. Este aviso cubre los fallos de guardado conocidos por el anfitrión. Un dispositivo desconectado puede tener cambios que aún no ha enviado.

Si se interrumpe la conexión, sigue dibujando con la página cargada. Cuando vuelva la misma sesión, el editor reintentará guardar. **Antes de recargar o cerrar la página**, usa **Menú → Archivo editable** para conservar una copia local de los cambios pendientes. El navegador puede descartar una pestaña suspendida. Si el anfitrión cerró la sesión, coloca la copia en una carpeta de la rama con otro nombre y ábrela desde el explorador.

El archivo completo admite hasta 32 MiB, incluidos los adjuntos codificados. Si se informa de un conflicto externo, guarda una copia editable antes de volver a abrir el original. PNG y PDF contienen una imagen estática del tablero. SVG conserva elementos vectoriales. Conserva el archivo `.ycanvas` para seguir editando los objetos.

### Tableros de Obsidian (JSON Canvas)

Los tableros de Obsidian son archivos `.canvas`, en el formato abierto [JSON Canvas](https://jsoncanvas.org), y salen en el explorador junto a los demás. Al abrir uno, Drasil lo **importa** a un `.ycanvas` con el mismo nombre, en la misma carpeta, y abre ese; el `.canvas` no se toca. Si ese `.ycanvas` ya existe, se abre el que hay, sin pisarlo: para importar de nuevo, bórralo o cámbiale el nombre.

Para llevar un tablero a Obsidian, ábrelo y elige **Exportar tablero a JSON Canvas (Obsidian)** en la paleta: se escribe `Nombre.canvas` a su lado. Si ya había uno, el anterior va a la papelera.

Para trabajar a la vez en los dos, elige **Sincronizar tablero con Obsidian (.canvas)** en la paleta. Desde ahí, cada cambio del tablero se escribe en `Nombre.canvas` al momento, y lo que cambies en Obsidian aparece en Drasil en un segundo; con el tablero cerrado, al volver a abrirlo. Drasil respeta lo que Obsidian guarda y él no entiende. Al empezar se juntan los dos: si una tarjeta está en ambos y es distinta, vale la del archivo más nuevo, y el `.canvas` que hubiera va a la papelera. Elige lo mismo otra vez para dejar de hacerlo, o borra el `.canvas`. Un tablero sincronizado no se abre en versiones de Drasil anteriores a la 1.9.0.

Qué pasa de un formato a otro:

- Las tarjetas de texto de Obsidian son rectángulos con su texto. Las de archivo y de enlace también, con la ruta o la dirección escrita; al exportar vuelven a ser de archivo y de enlace. Los grupos son rectángulos sin relleno, debajo de lo demás. Las aristas son flechas, con su etiqueta, su color y sus puntas.
- Al exportar, cada forma con o sin texto es una tarjeta de texto (se pierde si era un óvalo o un rombo), y una hoja sin color sale amarilla.
- No tienen equivalente: los dibujos a mano, las imágenes adjuntas, las flechas que no unen dos tarjetas y los lados de las aristas de Obsidian. El aviso dice cuántos elementos se quedaron fuera.

## Edición por bloques

Escribe sin ver los símbolos de Markdown. Con `+` o `/` añades títulos, listas, tareas, citas, código, separadores e imágenes. Arrastra `⠿` para reordenar o púlsalo para convertir, duplicar o eliminar el bloque. Las tablas también se editan como se ven.

### Imágenes

Para pegar una imagen, cópiala o haz una captura de pantalla y pulsa ⌘V en la hoja (Ctrl+V en Windows y Linux). Se guarda en la carpeta `adjuntos` de la rama y la hoja la enseña en su sitio. También puedes arrastrar un archivo hasta la hoja o elegir **Imagen** en el menú `/`.

### Propiedades

Pasa el ratón por el título de una hoja y pulsa **Añadir propiedad**. Escribe el nombre, dos puntos y el valor (`estado: en curso`, `precio: 12.50`, `entrega: 2026-03-14`, `invitados: Ana, Luis`, `autor: [[Ana]]`) y pulsa Intro: el tipo se deduce de lo que escribes. Cada propiedad queda en una fila bajo el título:

- Pulsa el valor para cambiarlo. Intro guarda y Escape cancela. Si no vale para su tipo (una fecha que no es AAAA-MM-DD, un número con letras), te lo dice y no se guarda.
- Una casilla se marca con un clic, y un enlace abre su hoja.
- Pulsa el nombre para pasar al siguiente tipo en el que se pueda leer el valor.
- La × de la derecha la quita.

Se guardan en el principio YAML de la hoja (`---` … `---`), así que otros programas las leen igual. Solo se reescribe la línea de la propiedad que cambias: lo que no se sabe mostrar (bloques anidados, comentarios) se queda tal cual.

**Propiedades de la rama** (en la paleta) lista cada nombre con cuántas hojas lo usan y su tipo. Elige uno para renombrarlo en todas las hojas; las que ya tienen el nombre nuevo no se tocan.

### Tipos

Un tipo es una etiqueta, como `#persona`, que declara los campos de sus hojas. Elige **Nuevo tipo** en la paleta y escribe la etiqueta: se abre el tipo para que pongas sus campos, uno por línea en el principio (`empresa: texto`, `cumpleaños: fecha`, o un valor de partida como `estado: pendiente`), y debajo el texto con el que nacen sus hojas. Desde entonces, cualquier hoja con `#persona` enseña bajo el título los campos que le faltan, en gris, para rellenarlos con un clic. **Nueva hoja de un tipo** crea una ya con su etiqueta y su plantilla, y **Abrir la Base de un tipo** enseña todas sus hojas en una tabla. El formato está en [Tipos](tipos.md).

### Notas al pie

Escribe `[^1]` donde va la marca y `[^1]: el texto de la nota` en su propia línea, normalmente al final. Las líneas sangradas que siguen a una nota son parte de ella. En el editor la marca se ve como un número volado y, al pasar el ratón por encima, aparece el texto de la nota. Pulsar el número lleva a la nota. Las definiciones se leen juntas en un recuadro «Notas al pie»: pulsa una para editarla en Markdown, o ↩ para volver a su marca en el texto.

Con `/` › **Nota al pie** se pone la marca con el siguiente número libre y el cursor salta a la nota para escribirla. El nombre puede ser cualquier palabra sin espacios (`[^fuente]`); solo los números se ven volados.

### Bloqueo con contraseña

En **Configuración › Ramas y rendimiento › Bloqueo**, pulsa **Poner contraseña…** y escríbela dos veces (al menos 4 caracteres). Desde entonces, Drasil la pide cada vez que se abre. Puedes elegir que también se bloquee tras 5, 15 o 60 minutos sin teclas ni clics, y **Bloquear ahora** (también en la paleta) la bloquea al momento.

Mientras está bloqueada, la ventana solo muestra la pantalla de la contraseña, y el servidor MCP no responde a nada: la IA no puede leer ni cambiar hojas hasta que la desbloquees. Con contraseña puesta, el servidor MCP solo responde mientras la app está abierta y desbloqueada.

El botón con el ojo enseña lo escrito mientras lo mantienes pulsado. Tras tres contraseñas equivocadas hay que esperar unos segundos antes de probar otra vez.

De la contraseña solo se guarda una huella lenta de calcular, no la contraseña. El bloqueo protege la app de quien se siente delante, pero no cifra las hojas: siguen siendo archivos Markdown en su carpeta. Si la olvidas, no hay forma de recuperarla desde la app; quien tenga acceso a tu usuario puede quitarla borrando la clave `lock` de `settings.json` en la carpeta de datos.

### Diapositivas

Cualquier hoja se puede presentar. Separa las diapositivas con `---` en una línea sola (dentro de un bloque de código no cuenta) y elige **Presentar la hoja** en la paleta (⌘K). La ventana pasa a pantalla completa, sobre un fondo opaco, y las diapositivas enseñan tablas, imágenes, casillas, fórmulas y código como en la hoja. Las incrustaciones y las consultas enseñan su contenido de ese momento.

- → , ↓, la barra espaciadora, Intro o un clic en la mitad derecha: siguiente.
- ←, ↑, Retroceso o un clic en la mitad izquierda: anterior. Inicio y Fin van a la primera y la última.
- Del 1 al 9 saltan a esa diapositiva y el 0 a la última. F entra o sale de la pantalla completa.
- Escape o Q terminan y vuelven a la hoja.

### Fusionar y dividir hojas

**Fusionar:** con una hoja abierta, elige **Fusionar con otra hoja…** en la paleta (⌘K) y luego la hoja que la recibirá. Su texto pasa al final de esa otra, bajo un título con su nombre si no empezaba por uno, y sus etiquetas se suman. La hoja absorbida va a la papelera, y los enlaces que llevaban a ella, en toda la rama, pasan a llevar a la que la recibió.

Si te arrepientes, **Deshacer la última fusión de hojas** en la paleta devuelve las dos hojas y los enlaces a como estaban. Lo que hayas escrito después se conserva; si toca las mismas líneas, no se cambia nada y Drasil lo dice. Se puede hacer durante 90 días.

**Dividir:** selecciona un trozo y pulsa **⌘⇧E** (Ctrl+Mayús+E en Windows y Linux), o elige **Extraer la selección a otra hoja** en la paleta. Escribe un nombre nuevo y la hoja nace en la misma carpeta con ese trozo; o elige una de las hojas que ya existen y el trozo se añade al final de ella. En su lugar queda un `[[enlace]]`. Los enlaces que había en el trozo siguen llevando a las mismas hojas.

### Vista previa de enlaces

Deja el ratón quieto sobre un `[[enlace]]` y, tras una pausa corta, aparece una tarjeta con el principio de esa hoja, ya con formato. Si el enlace apunta a un título (`[[Nota#Título]]`), la tarjeta empieza en él y termina en el siguiente título de su nivel. Al mover el ratón fuera del enlace, o al hacer clic, la tarjeta desaparece.

Si prefieres que no salga sola, activa **Configuración › Escritura › Vista previa de enlaces solo con una tecla**: entonces aparece solo mientras pulsas ⌘.

### Plegar listas y entrar en una viñeta

Pasa el ratón por una viñeta que tiene sub-viñetas: a su izquierda aparece un triángulo. Púlsalo para plegarlas; mientras está plegada, el triángulo se queda a la vista. Lo plegado se recuerda en cada hoja, en la carpeta de datos de la app: el archivo no cambia.

En el menú ⠿ de una viñeta, **Entrar en la viñeta** deja a la vista solo ella y su rama. Arriba se ve la ruta: pulsa una viñeta de la ruta para subir a ella, o **Hoja entera** para volver. Escape, o llevar el cursor fuera de la rama, también vuelve.

### Etiquetas

Escribe `#idea` o `#proyecto/casa` en cualquier parte del texto, o ponlas en la propiedad `tags` del principio (`tags: [idea, proyecto/casa]`). Una etiqueta lleva al menos una letra (`#1` no lo es) y no cuenta dentro de código ni de enlaces. Mayúsculas y minúsculas dan igual. Una línea que solo lleva etiquetas (`#persona`, `#libro #leído`) son etiquetas; para un título, deja un espacio tras la almohadilla.

- En el editor se ven como píldoras. Al pulsar una, la paleta busca las hojas que la llevan; también puedes escribir `#etiqueta` en la paleta (⌘K). `#proyecto` incluye `#proyecto/casa`.
- **Etiquetas** en la barra lateral: el árbol de todas, con cuántas hojas lleva cada una. Pulsa el triángulo para ver las subetiquetas y el nombre para buscarlas.
- En el **Mapa de hojas** cada etiqueta es un nodo unido a sus hojas. El botón «Etiquetas» las oculta.

## Tablas

Añade una con «Tabla» en el menú `/`. Cada celda se escribe como un párrafo corto, con negritas y enlaces.

- **Tab** pasa a la celda siguiente y, tras la última, añade una fila. **Mayús+Tab** vuelve atrás.
- **Intro** baja por la columna. En la última fila añade otra; si esa fila queda vacía, sale de la tabla.
- Las flechas **arriba** y **abajo** cambian de fila en la misma columna.
- El botón de la celda activa, o el clic derecho, abre el menú: añadir, mover y eliminar filas y columnas, y alinear la columna.
- Los «+» de los bordes derecho e inferior añaden una columna o una fila al final.
- Lo copiado de una hoja de cálculo se pega celda a celda, y en una línea vacía crea una tabla. Lo copiado de una tabla se pega en la hoja igual.

La hoja guarda una tabla Markdown normal, que cualquier otro editor puede leer.

### Gráficos

En el menú de la tabla, elige «Gráfico de barras», «de líneas», «de áreas» o «circular». El gráfico aparece encima de la tabla y cambia con ella. «Quitar el gráfico» lo borra; la tabla se queda.

- La primera columna da las etiquetas y cada columna con números, una serie. Las columnas sin números no cuentan.
- Entiende números como `1.234,56`, `1,234.56`, `12 %`, `45 €` o `USD 10`, y repite la unidad en el eje.
- El circular usa la primera serie y solo los valores positivos.
- Al pulsar el gráfico se ve la línea que lo pide, `<!-- gráfico: barras -->`, y se puede cambiar a mano. Otros editores no la muestran.

Al exportar, el gráfico sale encima de su tabla en PDF, Word y HTML.

## Kanban

Un kanban reparte el trabajo en columnas, como «Por hacer», «En curso» y «Hecho»: cada cosa es una tarjeta y se arrastra a la columna siguiente cuando avanza. Hay dos maneras de tener uno.

![Un kanban dentro de una hoja, con tres columnas y sus tarjetas](images/manual-kanban.png)

### Un kanban dentro de una hoja

Escribe `/` en una línea vacía y elige **Kanban**. Sale con tres columnas y listo para usar:

- **Añadir tarjeta**, al pie de cada columna, escribe una nueva. Intro la guarda y deja escribir la siguiente; Escape termina.
- **Arrastra** una tarjeta a otra columna, o encima de otra tarjeta para ponerla en su sitio.
- Pulsa una tarjeta para cambiar su texto. Si escribes `[[Nombre de una hoja]]`, la tarjeta lleva un botón que la abre.
- Pulsa el nombre de una columna para cambiarlo. **Añadir columna** está a la derecha de la última, y las flechas de la cabecera la mueven. Una columna se quita cuando está vacía.

En el archivo es una tabla Markdown con la línea `<!-- kanban -->` encima, así que cualquier otro editor la lee como una tabla. **Ver como tabla** quita esa línea, y en el menú de cualquier tabla **Ver como kanban** la pone. Al exportar sale como tabla.

### Un kanban con tus hojas

Si cada tarjeta tiene que ser una hoja entera, con su texto y sus propiedades, usa una [Base](#bases): elige **Nueva Base** en la paleta, pulsa **+ Vista** y elige **Kanban**. Mover una tarjeta cambia el `estado` de esa hoja.

### Cuál elegir

| Quieres | Usa |
| --- | --- |
| Una lista rápida de cosas por hacer dentro de una hoja | `/` › Kanban |
| Que cada tarjeta sea una hoja con su propio texto | Una Base con vista Kanban |
| Ver lo mismo también como tabla o calendario | Una Base |

## Bases

Una Base reúne las hojas de una carpeta y las enseña juntas, con sus propiedades: como una tabla, un kanban, tarjetas o un calendario. Las hojas siguen siendo las de siempre; la Base solo es una manera de verlas.

![Una Base vista como kanban, con sus vistas y sus botones arriba](images/manual-base.png)

### Crear una Base

Elige **Nueva Base** en la paleta o en el menú de una carpeta. Se crea `Sin título.base` con las hojas de esa carpeta y se abre como tabla. **Nueva hoja**, arriba a la derecha, añade una que ya entra en ella.

### Las vistas

Las pestañas de arriba son las vistas: maneras de ver las mismas hojas.

- **+ Vista** añade una: Tabla, Kanban, Tarjetas o Calendario.
- La flecha de la pestaña elegida abre su menú: **Renombrar**, **Duplicar**, **Mover**, **Cambiar a** otra forma y **Eliminar vista**.
- Eliminar una vista no borra ninguna hoja. La última no se puede quitar.

Un kanban nuevo trae ya las columnas «Por hacer», «En curso» y «Hecho», que son los valores de la propiedad `estado`; si tus hojas ya tienen un estado, usa el suyo. **Columnas por** elige otra propiedad. En un calendario, **Días por** elige la fecha que cuenta, y se ve por mes o por semana.

### Filtrar, ordenar y elegir propiedades

- **Filtros** decide qué hojas entran.
- **Propiedades** elige qué se ve de cada una y añade fórmulas como `precio * cantidad`.
- El título de una columna ordena por ella; otro clic, al revés.
- Al pie de cada columna, **Resumir** pone la suma, la media o cuántas hojas la tienen.

En la tabla, pulsa el nombre para abrir la hoja y una celda para cambiar esa propiedad: Intro guarda en la hoja y Escape cancela. Si el valor no vale para el tipo de la columna, te lo dice y no se guarda.

En un kanban o en las tarjetas, arrastra una sobre otra para ordenarlas. El «+» de una columna o de un día del calendario crea la hoja ya en su sitio.

### Propiedades de otra hoja

Una propiedad que enlaza con otra hoja, como `proyecto: "[[Alfa]]"`, deja leer las propiedades de esa hoja: añade `proyecto.estado` para ver el estado del proyecto de cada tarea, o filtra con `proyecto.estado == "activo"`. Esa columna no se edita: pulsarla abre el proyecto.

### El archivo de una Base

El botón de código enseña su YAML, por si prefieres escribirlo; al hacerlo, la vista se rehace sola. Sigue el formato de las Bases de Obsidian. Lo que Drasil entiende está en [Bases](bases.md); lo demás se conserva.

## Enlaces entre hojas

Escribe `[[` y elige una hoja, o crea la que falte sin salir de donde estás. En el archivo queda `[[Nota]]`, igual que en Obsidian. También puedes escribir estas formas:

| En el archivo | Qué hace |
| --- | --- |
| `[[Nota]]` | Lleva a la hoja |
| `[[Nota\|otro texto]]` | Se lee «otro texto» |
| `[[Nota#Título]]` | Va a ese título |
| `[[Nota#^id]]` | Va a un bloque concreto (ver abajo) |
| `[[carpeta/Nota]]` | Elige entre hojas con el mismo nombre |

Ábrelos con ⌘ + clic. Un enlace apagado lleva a una hoja que aún no existe: al abrirlo, se crea junto a la hoja en la que estás.

Si varias hojas se llaman igual, gana la de la misma carpeta y, si no hay, la menos profunda.

Al final de cada hoja aparece **Enlazada desde**, con las hojas que la mencionan y la línea en que lo hacen. Incluye también las hojas excluidas de Memorias.

Cuando renombras o mueves una hoja desde Drasil, los enlaces que llevan a ella se corrigen solos. Si la renombra otro programa o un asistente de IA, sus enlaces quedan apagados.

### Referencias e incrustaciones de bloque

Un párrafo o una viñeta pueden llevar un nombre al final, como `Una idea clave ^idea`. Abre el menú ⠿ del bloque y elige **Copiar referencia** (o «Copiar referencia del bloque» en la paleta, con el cursor en él): si no tiene nombre, se le pone uno y se copia `[[Nota#^idea]]`. Pégalo en otra hoja y ⌘ + clic lleva justo a ese bloque; al pasar el ratón se ve solo ese texto. En un título, se copia `[[Nota#Título]]`.

Con `!` delante y en su propia línea, el bloque se **incrusta**: `![[Nota#^idea]]` se ve como una tarjeta con su texto, de solo lectura. Funciona igual con `![[Nota#Título]]` (ese apartado) y con `![[Nota]]` (el principio de la hoja). Pulsa la tarjeta para editar el enlace, o **Ir al original** para cambiar el texto; al guardar el original, la tarjeta se actualiza. Las tarjetas enseñan también imágenes y tablas, y `![[#Título]]` o `![[#^idea]]` incrustan una parte de la misma hoja. Al exportar, sale el texto incrustado como cita. Los nombres de bloque son letras, cifras y guiones, como en Obsidian.

### Consultas en una hoja

Escribe «/» y elige **Consulta**: sale un bloque `consulta` con `file.hasTag("")`. Pon la etiqueta entre las comillas y sal del bloque: se ve la lista de hojas que la llevan, y se rehace sola al guardar cualquier hoja. Puedes poner más filtros, uno por línea, como `estado != "hecho"` o `file.hasText("palabra")`, o el YAML entero de una Base. Pulsa una hoja para abrirla, o el recuadro para volver a editar la consulta. Al exportar, sale la lista tal como estaba.

### Menciones sin enlazar

Al final de cada hoja, bajo «Enlazada desde», pulsa **Buscar menciones sin enlazar**. Salen las hojas que escriben el nombre de esta sin `[[ ]]`, sin distinguir mayúsculas ni tildes y solo como palabra entera; no cuentan el código, los enlaces ni las direcciones web. Las hojas que ya la enlazan no salen.

**Enlazar** convierte esa mención en un enlace en su sitio. Si lo escrito no es el nombre exacto, se queda como texto del enlace: «ñandu» pasa a `[[Ñandú|ñandu]]`.

Para que cuenten otros nombres, ponlos en la propiedad `aliases`: `aliases: [Ana, Ana María]`.

### Hojas parecidas

Debajo, **Ver hojas parecidas** busca las hojas que tratan lo mismo que esta y aún no están enlazadas con ella, en ninguna dirección. Se comparan las palabras que más usa cada hoja, pesando más las que salen en pocas hojas, y las etiquetas en común; junto a cada una se ve el motivo («pampa, plumas · #aves»). Todo se calcula en tu equipo.

**Enlazar** añade la parecida al apartado «Relacionado» del final de la hoja, y lo crea si no existe.

### Enlaces a webs

En Windows y macOS, un enlace a una página web se abre en una pestaña de Drasil, con atrás, adelante, recargar y la dirección arriba. El último botón la abre en tu navegador. Para ir siempre al navegador, apaga **Abrir los enlaces web en una pestaña** en Configuración › Escritura. En Linux se abren siempre en el navegador.

La página solo está viva mientras la ves: al cambiar de pestaña se suelta de la memoria y al volver se carga de nuevo, así que termina los formularios antes de irte.

## Diario, plantillas y hojas únicas

- **Hoja de hoy** (⌘⇧D): abre la hoja del día, `Diario/AAAA-MM-DD.md`, y la crea si aún no existe. En Configuración › Escritura eliges la carpeta, el nombre de cada día (`%Y` año, `%m` mes, `%d` día; con «/» se reparte en carpetas, como `%Y/%m-%d`) y la plantilla con la que nace.
- **Plantillas**: se guardan en la carpeta de sistema `.yggdrasil/templates` de la rama, que nace con ella y no sale en la barra lateral. «Nueva plantilla» en la paleta crea una vacía; «Convertir en plantilla», en el menú de una hoja, guarda una copia y la hoja se queda donde estaba. «Editar una plantilla» y «Borrar una plantilla» están en la paleta. «Nueva hoja desde plantilla», en la paleta o en el menú de una carpeta, pide el nombre y crea la hoja con ese texto. Las hojas de una carpeta `Plantillas` antigua se siguen ofreciendo. Estas variables se rellenan solas:

| En la plantilla | Queda |
| --- | --- |
| `{{titulo}}` | El nombre de la hoja |
| `{{fecha}}` | La fecha, `2026-12-17` |
| `{{hora}}` | La hora, `09:05` |
| `{{fecha:%d/%m/%Y}}` | La fecha con el formato que pongas |

- **Hoja única**: se titula con la fecha y la hora (`202612170905`) y nace en la carpeta de hojas únicas, para apuntar una idea sin pensar el nombre.
- **Hoja al azar**: «Abrir una hoja al azar» en la paleta, para volver a lo que escribiste hace tiempo.


### Diario continuo

**⌘⇧J** (Ctrl+Mayús+J en Windows y Linux), o **Diario continuo** en la paleta, abre una pestaña con todos los días del diario uno tras otro, del más reciente al más antiguo. Pulsa la fecha de un día para abrirlo y editarlo en otra pestaña; lo que cambies se ve enseguida en el diario. Si hoy aún no tiene hoja, **Escribir hoy** la crea.

Cuentan las hojas de la carpeta del diario cuyo nombre sigue el formato de Configuración › Escritura. Solo se leen los días que están cerca de la vista: los que se alejan se sueltan de la memoria.

### Captura rápida

Para apuntar algo sin dejar lo que estás haciendo: **⌃⌥Espacio** en macOS (Ctrl+Alt+Espacio en Windows) abre una ventanita desde cualquier programa mientras Drasil está abierto. También está **Captura rápida** en la paleta. Escribe y pulsa **Intro**: se añade como viñeta con la hora (`- 09:05 Llamar a Ana`) a la hoja del día o a «Bandeja de entrada», en la raíz de la rama; los botones de arriba eligen cuál, y la elección se recuerda. Esc cierra sin apuntar.

- Va a la rama de la ventana en la que estabas. Si tienes varias, pulsa su nombre para pasar a la siguiente.
- Si la hoja del día no existe, nace con su plantilla. Si esa hoja está abierta, lo apuntado aparece en ella.
- En Linux, o con Drasil cerrado, pon `yggdrasil --captura` en un atajo de tu escritorio: abre solo la ventanita, sin la rama, y se cierra al apuntar.
- El atajo se quita o se cambia en Configuración › Escritura › Captura rápida: pulsa **Teclas del atajo** y luego las teclas nuevas, con Ctrl o la tecla de comando, o una tecla de función. Si otro programa ya las usa, Drasil lo dice y deja las que había. Allí también se elige dónde se apunta.

## Grabar audio

Escribe `/` y elige **Grabación**, o busca «Grabar audio en la hoja» en la paleta. La hoja recibe enseguida el enlace y abajo a la derecha aparece el tiempo, con **Parar**; puedes seguir escribiendo o cambiar de hoja mientras tanto. La primera vez, Drasil (o macOS) te pide permiso para usar el micrófono; si los ajustes del sistema lo tienen bloqueado, te lo dice y te lleva a ellos.

El sonido va directo a un archivo de `adjuntos`, sin pasar por la memoria ni salir del equipo: un `.m4a` en macOS (medio mega por minuto) y un `.wav` en Windows y Linux (dos megas por minuto). En Linux hace falta `pw-record`, `parecord` o `arecord`, que suelen venir con el escritorio. Si la app se cierra de golpe, el `.wav` se conserva hasta ese momento; el `.m4a` puede quedar ilegible.

### Oír un audio en la hoja

Un enlace a un audio solo en su línea se ve como un reproductor. Pulsa el botón redondo para oírlo o ponerlo en pausa. La onda es también la barra de progreso: se va coloreando según avanza, y al pulsarla o arrastrar por ella se salta a ese momento.

![El reproductor de una grabación, con su onda](images/manual-audio.png)

Suenan los archivos `wav`, `mp3`, `m4a`, `aac`, `ogg`, `flac`, `aiff` y `caf`. Un `opus`, o cualquier otro que Drasil no entienda, se abre con el botón de la derecha en el reproductor del sistema. Si cierras la hoja, deja de sonar.

### Enlaces a otros archivos

⌘ + clic en un enlace a un audio dentro de un párrafo lo abre con el reproductor del sistema. Lo mismo vale para cualquier enlace a un PDF, un vídeo o un documento de la rama; los archivos que podrían ejecutarse solo se enseñan en su carpeta.

## Subrayados de un PDF

Subraya en el programa que uses (Vista Previa, Acrobat, Zotero, el navegador…), guarda el PDF y busca **Pasar los subrayados de un PDF a una hoja** en la paleta. Drasil copia el PDF a `adjuntos` si no estaba en la rama y abre la hoja «Subrayados de…», por orden de página:

```markdown
## Página 12

> El texto que marcaste. [p. 12](<adjuntos/Libro.pdf#page=12>) ^pdf-1a2b3c4d

El comentario que le pusiste.
```

Entran los resaltados, los subrayados, los tachados y las notas adhesivas. Cada cita tiene su nombre (`^pdf-…`), así que puedes enlazarla o incrustarla en otra hoja. Si después marcas más cosas, repítelo: lo nuevo se añade al final y lo que hayas escrito no se toca. Drasil reconoce cada cita por ese nombre: si lo borras, volverá a añadirla.

⌘ + clic en el enlace abre el PDF con el programa del sistema y dice a qué página ir. En un PDF escaneado no hay texto que copiar, así que solo se guardan la página y los comentarios. Los protegidos con contraseña o permisos no se pueden leer, y el máximo son 300 MB. El PDF nunca se modifica.

## Escribir con calma

- **Modo foco** (⌘⇧M): esconde la barra lateral, las pestañas y los demás paneles, y deja el renglón que escribes en el centro. Esc lo deshace.
- **Esquema** (⌘⇧O, o su botón arriba a la derecha): los títulos de la hoja en un panel al lado. Marca dónde está el cursor y lleva a cada título con un clic.
- **Marcadores** (⌘⇧B, o su botón): la hoja queda arriba en la barra lateral. Para quitarla, pasa el cursor por ella y pulsa la ×. Se guardan en la carpeta de datos, no en la rama.

## Diagramas

Un bloque de código ```` ```mermaid ```` se ve dibujado. Al pulsarlo aparece su código para cambiarlo, y al salir se vuelve a dibujar.

- **Diagramas de flujo** (`flowchart` o `graph`, en las cuatro direcciones): cajas, rombos, círculos y demás formas, flechas continuas, discontinuas o gruesas, con texto.
- **Diagramas de secuencia** (`sequenceDiagram`): participantes, mensajes, hojas, numeración y bloques como `loop`, `alt` u `opt`.
- **Circulares** (`pie`), con título.

Lo que no se entiende, o un diagrama de más de 150 nodos, se queda como código, con un aviso debajo que dice por qué. Al exportar, los diagramas salen dibujados en PDF, Word y HTML.

## Fórmulas

Una fórmula en LaTeX entre `$$` y `$$`, en su propio párrafo, o un bloque de código ```` ```math ````, se ve compuesta como en un documento de LaTeX: con el algoritmo de TeX y la letra New Computer Modern Math, la de LaTeX. Al pulsarla aparece su LaTeX para cambiarlo, y al salir se vuelve a componer. Se inserta con «/» › «Fórmula», o «/» › «Fórmula en línea» dentro de una frase; con texto seleccionado, el botón Σ de la barra de formato lo envuelve en `$…$` (y lo vuelve a sacar).

```
$$
\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$
```

Entiende el modo matemático de LaTeX y AMS: fracciones, raíces, sumas e integrales con límites, matrices (`pmatrix`, `bmatrix`…), `cases`, `aligned`, acentos, flechas extensibles, `\operatorname`, `\text`, `\mathbb`, `\mathcal`, `\mathfrak`, `\boldsymbol` y colores. Lo que no entiende se queda como texto, con un aviso debajo que dice por qué. En el archivo queda el LaTeX tal cual, así que Obsidian y GitHub lo leen igual.

Dentro de una frase, una fórmula va entre dos `$`: «la energía `$E=mc^2$` se conserva». Se ve compuesta en su renglón, sentada en la misma línea que las letras, y al llevar el cursor encima vuelve a ser LaTeX. Para que los precios no se lean como fórmulas, tras el `$` que abre y antes del que cierra no puede haber un espacio, y el que cierra no puede ir seguido de una cifra: «cuesta 5 $ o 10 $» se queda como texto. Un dólar suelto se escribe `\$`.

Al exportar, las fórmulas salen compuestas igual que en el editor. En PDF van en trazos, nítidas a cualquier tamaño; en HTML, como dibujos que toman el color del texto, también con el tema oscuro, y que se leen en voz alta por su LaTeX; llevan además el MathML, que leen los lectores de pantalla y copian otros programas. En Word son ecuaciones que se pueden editar con su propio editor, con sus números. Si una fórmula usa algo sin equivalente fiel en Word (colores, cajas de color, rayas dentro de una tabla), va como imagen a la medida de la letra. Una fórmula que no se compone sale tal como está escrita.

En el modo de Markdown puro se ve el LaTeX, y la vista previa de al lado las muestra compuestas.

### Macros

Una macro se define como en LaTeX, dentro de cualquier fórmula de la hoja, y vale para todas: `$\newcommand{\R}{\mathbb{R}}$`. También `\renewcommand`, `\providecommand`, `\def` y `\DeclareMathOperator{\sen}{sen}`, con argumentos (`\newcommand{\abs}[1]{\left|#1\right|}`) y con un primer argumento opcional. La fórmula que solo define no se ve. Para que una macro valga en todas las hojas de la rama, escríbela en el archivo `.yggdrasil/macros.tex` de su carpeta, una por línea. `\DeclareMathOperator*` pone los límites al lado, no debajo: el motor todavía no los pone debajo de un operador propio.

### Ecuaciones numeradas

Las ecuaciones de `equation`, `align`, `gather` y `multline` llevan su número, contado a lo largo de la hoja; `\nonumber` lo quita a una fila y `\tag{…}` pone el que quieras. Con `\label{nombre}` en una ecuación, `$\eqref{nombre}$` escribe su número entre paréntesis en cualquier parte de la hoja, antes o después, y `\ref{nombre}` sin ellos. Una etiqueta que no existe se ve como «(??)», igual que en LaTeX. El número va justo a la derecha de la ecuación, no en el margen.

```
$$
\begin{align}
a &= b + c \label{suma} \\
d &= e - f
\end{align}
$$

Por $\eqref{suma}$, …
```

## Icono y cabecera

Cada hoja puede llevar un emoji y un color, un degradado o una imagen. Se guardan en las propiedades `icon` y `cover` del archivo. Las imágenes se copian en la carpeta `adjuntos` de la rama.

**Título propio**: «Poner un título propio a la hoja», en la paleta, le da un nombre con espacios o signos distinto del de su archivo. Se guarda en la propiedad `title` y se ve en la cabecera, la pestaña, la barra lateral, la paleta y la búsqueda. Con un título propio, al pulsar el título se cambia esa propiedad y el archivo no se renombra; vacío, la hoja vuelve a llamarse como su archivo. Los enlaces `[[…]]` siguen usando el nombre del archivo.

## Espacios de trabajo

Abre las hojas que uses juntas y divide los paneles como te guste. En la paleta, **Guardar espacio de trabajo…** pide un nombre («Escribir», «Repasar») y recuerda esa disposición: los paneles, sus pestañas (hojas, el mapa de hojas y el diario) y cuál se ve en cada uno.

**Cambiar de espacio de trabajo** vuelve a uno guardado. Antes se guardan los cambios pendientes; después se cierra lo que no está en el espacio y se abre lo que falta. Las hojas que ya no existen se saltan. **Borrar un espacio de trabajo** lo olvida.

Cada rama tiene sus espacios, hasta 20, y se guardan en la carpeta de datos, no en las hojas.

## Vista avanzada

En **Configuración › Apariencia** puedes cambiar la barra lateral por la vista avanzada: a la izquierda, secciones; a la derecha, la lista de hojas con lo que eliges en ellas.

Si tienes más de una rama, **Hojas de todas las ramas** las junta en una sola lista, de la más reciente a la más antigua, con el nombre de su rama. Al abrir una de otra rama, Drasil cambia a ella y sigues viendo la lista completa. Para moverla, renombrarla o borrarla, ábrela antes; y al elegir un estado o una etiqueta vuelves a la rama abierta, que es la que Drasil conoce por dentro.

### Secciones

Cada sección va en su propia tarjeta, separada de las demás: **Ramas**, **Estados**, **Marcadores**, **Etiquetas**, **Canvas** y **Agentes**. Pulsa la cabecera para plegarla o desplegarla; la flecha de la derecha gira para indicarlo, y lo plegado se recuerda mientras la app está abierta. El número de la cabecera dice cuántas cosas hay dentro.

- **Canvas** enseña los tableros más recientes de la rama; **Ver todos** los lista en el panel de la derecha y el **+** crea uno nuevo.
- **Agentes** enseña los asistentes de IA conectados y lo último que cambiaron (ver «Cambios de la IA»).

### La lista de hojas

![La vista avanzada, con las carpetas plegadas y las hojas sueltas debajo](images/manual-lista.png)

La lista empieza por las **carpetas**, cada una con cuántas hojas tiene; púlsala para desplegarla o plegarla. Debajo van las **hojas sueltas**, las que están en la raíz. El botón que hay junto al buscador cambia a una sola lista por fecha, de la más reciente a la más antigua, y la elección se recuerda.

**Buscar una hoja**, arriba, filtra por el nombre, la carpeta y las primeras palabras mientras escribes. Intro abre la primera, la flecha abajo pasa a la lista y Escape borra lo escrito.

Cada hoja ocupa una fila compacta con lo importante a la vista: su icono o estado, el título, hace cuánto cambió, las primeras palabras del texto, sus estados, cuántas tareas lleva hechas, sus etiquetas y la carpeta donde está. La fila de la hoja abierta lleva una barra de color a la izquierda.

### Arrastrar hojas

Arrastra una hoja, o una carpeta entera, de la lista o del árbol hasta otra carpeta para moverla. Mientras la llevas, cuelga del puntero como una tarjeta con su icono y el título completo, en dos líneas si es largo, y se balancea como un péndulo con el movimiento. Si tienes activado **Reducir movimiento** en el sistema, la tarjeta no se balancea.

## Papelera de Drasil

Cuando Drasil manda una hoja a la papelera (desde el árbol, desde una selección, al fusionar o porque lo pidió un asistente de IA) guarda antes una copia. El botón de la **Papelera** está abajo en la vista avanzada, junto al de Configuración: púlsalo y se abre en una ventana pequeña, que se cierra con Escape o con un clic fuera. Lista esas hojas con su carpeta y cuándo se borraron, y lo que borras aparece en ella al momento.

- El botón del reloj (**Restaurar**) devuelve la hoja a su sitio y la abre. Si ya hay otra con ese nombre, no la pisa: vuelve como «Nombre (restaurada)».
- La **✕** que aparece al pasar el ratón olvida la copia.
- Las copias duran **30 días**. Solo están las hojas Markdown que borró Drasil, no lo que borraste con otro programa. Lo demás sigue en la papelera del sistema.

## Resumen de cada sesión

En Configuración › Inteligencia artificial, con la rama de memoria creada, activa **Resumen de cada sesión**. Al terminar cada sesión de Claude Code, Drasil guarda en `Sesiones/<proyecto>` de la rama de memoria lo que pediste, los archivos que cambió Claude, los comandos que ejecutó y cómo terminó la sesión. Al empezar la siguiente, Claude recibe el índice de la memoria y las últimas sesiones del proyecto. Todo se hace en tu equipo, sin gastar tokens. Al apagarlo, los resúmenes ya guardados se quedan en la rama.

## Cambios de la IA

Cuando un asistente de IA cambia tus hojas a través del servidor MCP, Drasil apunta cada cambio. En la sección **Agentes** de la vista avanzada, el botón **Ver cambios** abre **Cambios de la IA en detalle**, aunque ahora no haya ningún agente conectado.

- A la izquierda, cada cambio con su hoja, qué hizo (crear, editar, mover, borrar) y cuándo. ↑ y ↓ pasan de uno a otro.
- A la derecha, las líneas que cambiaron: en verde lo añadido, en rojo lo quitado, con unas líneas de contexto.
- **Abrir la hoja** la abre en el editor y **Revertir** deshace ese cambio. Escape cierra la ventana.

## Paleta

Con ⌘K, la paleta busca por nombre o contenido, ejecuta órdenes y crea hojas.

## Importar

Desde la paleta, **Importar una carpeta** o **Importar un archivo**. Todo entra en una carpeta nueva de la rama abierta («Importado de Notion»), así que no pisa nada, y lo de origen solo se lee. Va archivo a archivo; mientras tanto el aviso de abajo cuenta por dónde va, y la misma orden lo para. Al terminar se abre un informe con lo que entró, lo que no y por qué, y los enlaces que no llevan a ninguna hoja.

| De | Qué elegir | Qué trae |
| --- | --- | --- |
| Obsidian | La carpeta de la bóveda | Todo menos sus ajustes y su papelera. Los enlaces e imágenes `![[foto.png]]` se escriben como los de Drasil, y los `.canvas` y `.base` siguen encontrando sus hojas |
| Notion | El ZIP de «Markdown & CSV» | Las páginas sin el identificador en el nombre, sus campos como propiedades y cada base de datos como una Base, con su CSV al lado |
| Bear | La copia `.bear2bk` o un `.textpack` | Las notas, sus adjuntos y las etiquetas con espacios (`#fin de semana#`), que pasan a llevar guiones |
| Evernote | Un `.enex`, o una carpeta con varios | Las notas pasadas a Markdown, con tablas, casillas, tareas, código, etiquetas, fecha y página de origen. El texto cifrado no: solo Evernote puede abrirlo |

Una carpeta de Markdown de cualquier otro sitio también vale.

## Exportar

Desde la paleta («Exportar la hoja a…») o con clic derecho sobre la hoja, elige PDF, Word o HTML y dónde guardarla. Se exporta lo que ves, aunque aún no se haya guardado.

- **PDF**: tamaño A4, con las fuentes del equipo incluidas, así que se ve igual en cualquier sitio. Los enlaces a webs se pueden pulsar.
- **Word**: un `.docx` con títulos, listas, tablas e imágenes como los de Word, que también abren Pages y LibreOffice.
- **HTML**: un solo archivo con los estilos y las imágenes dentro. No carga nada de internet al abrirlo.

Las notas al pie salen numeradas por orden de aparición: en Word como notas al pie de Word, al pie de cada página; en HTML como enlaces que van a la nota y vuelven; en PDF al pie de la página que las cita, con una muy larga siguiendo en la siguiente.

Los enlaces a otras hojas quedan como texto. Las imágenes de internet no se descargan: en su lugar aparece su descripción.

## Cambios de otros programas

Las hojas y carpetas que cambian fuera de Drasil se actualizan solas. Si editas una hoja a la vez que otro programa, se reúnen los dos textos. Si ambos tocaron el mismo párrafo, o párrafos pegados, la otra versión queda al lado como `Nota (otra versión).md`. Si la hoja está excluida de la memoria o no se puede comprobar su participación, la copia termina en `.md.bak` para que el índice no la incorpore.

## Historial de la hoja

Antes de guardar lo que escribes, Drasil copia cómo estaba la hoja, como mucho una vez cada cinco minutos. **Historial de la hoja**, en la paleta, enseña esas copias por fecha y qué cambió desde cada una: con − lo que estaba entonces y ya no, con + lo que se escribió después. **Restaurar esta copia** devuelve la hoja a ese texto; lo que tenía hasta entonces queda en otra copia, así que se puede volver atrás.

En **Configuración › Historial** eliges cuánto duran (30 días de fábrica; «No» deja de hacer copias) y cuánto ocupan entre todas (100 MB). Al llenarse se quitan las más antiguas.

Las copias se guardan sin cifrar en la carpeta `instantaneas` de la carpeta de datos, no en la rama. Siguen a la hoja si la renombras o la mueves desde Drasil; si la mueves con otro programa, se quedan con su ruta anterior. Al borrar una hoja, sus copias duran hasta que caducan.

## Tema

Elige claro, oscuro o el del sistema en la portada o en Configuración.

En **Configuración › Apariencia › Colores** puedes usar un tema propio. **Crear** hace un archivo con los colores de fábrica en la carpeta `temas` de la carpeta de datos; ábrelo con cualquier editor de texto, cambia lo que quieras y elígelo. Si lo cambias después, vuelve a abrir Configuración para que se lea otra vez.

```json
{
  "radius": 1,
  "font": null,
  "light": { "accent": "#2f6f4f" },
  "dark": { "accent": "#7fd1a0", "canvas": "#101412" }
}
```

- `light` y `dark`: los colores de cada tono, como `#rrggbb` o `#rrggbbaa`. Lo que falte se queda como de fábrica.
- `radius`: de 0 (esquinas rectas) a 3; 1 es lo normal.
- `font`: el nombre de una letra instalada, o `null` para la de siempre.

Si algo está mal escrito, Configuración dice qué clave es y la app sigue con el tema anterior.

## Atajos

En Linux y Windows usa Ctrl en lugar de ⌘.

| Acción | Atajo |
| --- | --- |
| Buscar hojas, texto y órdenes | ⌘K o ⌘P |
| Consultar memorias | ⌘⇧F |
| Hoja de hoy | ⌘⇧D |
| Modo foco | ⌘⇧M |
| Esquema de la hoja | ⌘⇧O |
| Añadir o quitar de marcadores | ⌘⇧B |
| Nueva hoja / nueva carpeta | ⌘N / ⌘⇧N |
| Configuración | ⌘, |
| Nueva pestaña / cerrar pestaña | ⌘T / ⌘W |
| Negrita / cursiva | ⌘B / ⌘I |
| Tachado / código | ⌘⇧S / ⌘E |
| Poner o cambiar un enlace | ⌘⇧K |
| Duplicar el bloque | ⌘D |
| Subir / bajar el bloque | ⌥⇧↑ / ⌥⇧↓ |
| Deshacer / rehacer | ⌘Z / ⌘⇧Z |
| Sangrar o reducir un elemento de lista | Tab / ⇧Tab |
| Enlazar otra hoja | `[[` |
| Abrir un enlace | ⌘ + clic |
| Pasar entre el árbol, las pestañas y la hoja | F6 / ⇧F6 |
| Ir al árbol de hojas | ⌘0 |

### Con el teclado, sin ratón

- **Árbol de hojas** (F6 o ⌘0): ↑ ↓ eligen una fila (Inicio, Fin y Av Pág / Re Pág también); → abre una carpeta o entra en ella y ← la cierra o sube a la de arriba. Intro abre la hoja y pasa a ella, Espacio la abre sin dejar el árbol y ⌘ + Intro la abre en otra pestaña. Escribe las primeras letras de un nombre para saltar a él. F2 renombra, Supr manda a la papelera y ⇧F10 abre el menú de la fila. Escape vuelve a la hoja.
- **Lista de hojas** (F6 o ⌘0 en la vista avanzada): igual que el árbol: ↑ ↓ eligen, → y ← despliegan y pliegan una carpeta, Intro abre, Espacio la abre sin dejar la lista, ⌘ + Intro en otra pestaña, F2 renombra, Supr la manda a la papelera y ⇧F10 abre su menú.
- **Pestañas** (F6 desde el árbol): ← → cambian de una a otra, Inicio y Fin van a la primera y la última, Supr cierra la pestaña e Intro o ↓ vuelven a la hoja.
- **Menús**: ↑ ↓ recorren las opciones, Intro elige y Escape cierra. Vale también para los de rama, propiedades, comentarios, bloques y tablas. En la hoja, ⇧F10 abre el del comentario, la tabla o el bloque donde está el cursor.
- **Propiedades** (F6 desde las pestañas): las flechas pasan de una a otra y Escape vuelve a la hoja.
- **Botones**: fuera de la hoja y de los campos de texto, Tab y ⇧Tab pasan de un botón a otro; Intro o Espacio lo pulsan.
