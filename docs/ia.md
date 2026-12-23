# Conectar una IA

[← Documentación](README.md)

Un asistente como Claude puede crear ramas, carpetas y hojas, con iconos e imágenes. Está apagada de fábrica y solo llega a las ramas que elijas. Cada cambio queda en el historial y se puede revertir.

## Activarla

En Configuración → Inteligencia artificial, activa la conexión, elige a qué ramas puede entrar y pulsa **Conectar** para Claude Code. Para otros programas, **Copiar** da el texto de su archivo de configuración.

La IA arranca Drasil con `--mcp` y habla con él por la entrada y la salida estándar ([MCP](https://modelcontextprotocol.io)). No se abre ningún puerto. Para probar sin tocar tus datos, la variable `YGGDRASIL_DATA` cambia la carpeta de ajustes e historial.

En Windows, los ajustes y el historial están en `C:\Users\<tú>\.drasil`. Hasta la 1.7 estaban en AppData, donde la app de escritorio de Claude da a sus procesos una copia privada: el servidor MCP veía otros permisos y otras ramas que la app, y sus cambios no llegaban al historial. Al abrir Drasil 1.8 tus datos se mueven solos. Después pulsa **Conectar** para que Claude arranque esta versión.

## Qué puede hacer

Lo que lea el asistente llega a su proveedor. Para cada rama eliges uno de estos niveles:

| Nivel | Alcance |
| --- | --- |
| Nada | La IA no llega a la rama. Es el valor inicial. |
| Leer | Lista, busca y lee hojas, y las copias de su historial (sin restaurarlas). |
| Escribir | Además crea, edita y mueve hojas. |

Otros dos permisos se conceden aparte:

- **Puede crear ramas**, dentro de la carpeta que elijas.
- **Puede borrar hojas**. Siempre van a la papelera y se recuperan desde Historial.

## Preguntar a la rama

Desde la paleta, **Preguntar a la rama o resumirla** responde sin salir de Drasil. Usa Claude Code, con la cuenta que ya tengas en él, y necesita que la rama tenga al menos el nivel «Leer».

1. Escribe la pregunta. Si la dejas vacía, resume la rama.
2. Drasil busca en tu equipo las hojas que tienen que ver (hasta 12; para un resumen, un trozo de hasta 200) y te enseña la lista. Pulsa una para leer el texto exacto que saldría y quita las que no quieras. Nunca salen más de 120 kB, las carpetas excluidas de la memoria no entran y lo que parece una contraseña va tapado, con el mismo filtro aproximado de las sesiones.
3. **Enviar** manda ese texto a Anthropic. Claude trabaja sin herramientas, sin servidores MCP y sin guardar la sesión: no puede leer nada más ni cambiar nada. Al cerrar la ventana se cancela.

La respuesta cita las hojas con `[[ ]]`. Puedes copiarla o guardarla como una hoja nueva, que dice de qué hojas salió.

## Memoria entre conversaciones

Con **Rama de memoria** creas una rama llamada «Memoria», con permiso para la IA, donde guarda lo que deba recordar. El asistente la consulta al empezar.

Si en la carpeta de ramas ya hay una «Memoria» de otra instalación o de otra versión, el botón dice **Adoptar**. Drasil la registra tal como está y la pone al día: añade las carpetas y los apartados del índice que falten, sin borrar ni reescribir tus hojas. Una carpeta con ese nombre que no parezca una memoria (sin índice ni sus carpetas) no se toca. La rama guarda la versión de su estructura en `.yggdrasil/memory.json`, y al abrir Drasil se aplica lo que haya cambiado desde esa versión.

### Resumen de cada sesión

Con la rama de memoria creada, activa **Resumen de cada sesión** para que Claude Code guarde y recupere su trabajo solo, sin que se lo pidas. Drasil añade cuatro hooks a `~/.claude/settings.json` sin tocar los que ya tengas, y al abrirse los pone al día para que apunten a la versión instalada:

| Cuándo | Qué hace |
| --- | --- |
| Al empezar una sesión | Le da a Claude el índice de la memoria y las cinco últimas sesiones del proyecto. |
| Al acabar cada respuesta | Actualiza el resumen. En la app de escritorio las sesiones casi nunca se cierran, así que no espera al final. |
| Al compactar la conversación | Guarda el resumen hasta ese momento. |
| Al terminar | Guarda el resumen completo. |

Solo la creación de la hoja queda en el historial; las actualizaciones de cada respuesta no lo llenan.

Cada sesión queda en una hoja de `Sesiones/<proyecto>`. El proyecto es la carpeta donde trabajaba Claude, y una sesión retomada sigue en la misma hoja. La hoja reúne lo que pediste, los avances que Claude anotó, los archivos que cambió, los comandos que ejecutó (sin los que solo leían) y su última respuesta.

El resumen se saca de la transcripción en tu equipo, sin llamar a ningún modelo ni gastar tokens. Las palabras que parecen claves, como el valor tras `password=` o un token largo, se guardan como ‹oculto›. Es un filtro aproximado: no pegues secretos en la conversación.

Las hojas son Markdown normal. Las encuentras con **Memorias**, la IA las busca con `search_notes` y cada una queda en el historial, de donde se puede revertir. Con contraseña puesta, los hooks no hacen nada mientras la app está cerrada o bloqueada. Al apagar el interruptor se quitan los hooks, y los resúmenes ya guardados se quedan en la rama. Si mueves Drasil de sitio, pulsa **Conectar** otra vez para que los hooks apunten a la copia nueva.
