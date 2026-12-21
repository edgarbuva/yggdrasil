# Conectar una IA

[← Documentación](README.md)

Un asistente como Claude puede crear ramas, carpetas y hojas, con iconos e imágenes. Está apagada de fábrica y solo llega a las ramas que elijas. Cada cambio queda en el historial y se puede revertir.

## Activarla

En Configuración → Inteligencia artificial, activa la conexión, elige a qué ramas puede entrar y pulsa **Conectar** para Claude Code. Para otros programas, **Copiar** da el texto de su archivo de configuración.

La IA arranca Drasil con `--mcp` y habla con él por la entrada y la salida estándar ([MCP](https://modelcontextprotocol.io)). No se abre ningún puerto. Para probar sin tocar tus datos, la variable `YGGDRASIL_DATA` cambia la carpeta de ajustes e historial.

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

## Memoria entre conversaciones

Con **Rama de memoria** creas una rama llamada «Memoria», con permiso para la IA, donde guarda lo que deba recordar. El asistente la consulta al empezar.
