# Tablas SQL — plugin de ejemplo

Un plugin mínimo, en Python 3 sin dependencias, para aprender cómo se escribe uno.

- Añade la sección **Tablas** bajo «Notas»: lista los `CREATE TABLE` de los archivos SQL
  de la bóveda (pide `vault/list` y `vault/read`, con el permiso `vault:read`).
- Al pulsar una tabla abre la vista **Columnas**, con un componente `table`.
- La orden **Recargar tablas** (paleta) y el botón de la sección vuelven a leerlas.

## Probarlo

1. Configuración › Plugins › **Instalar desde carpeta…** y elige esta carpeta.
2. Despliega «Tablas» en la barra lateral. El proceso arranca en ese momento.

Hace falta `python3` en el PATH (en Windows, `python`).

## Empaquetarlo

```sh
./empaquetar.sh
```

Deja `dist/tablas-sql-0.1.0.tar.gz` y su suma SHA-256 para el catálogo.

La guía completa está en [docs/plugins.md](../../docs/plugins.md).
