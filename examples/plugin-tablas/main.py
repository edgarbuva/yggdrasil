#!/usr/bin/env python3
"""Plugin de ejemplo para Yggdrasil: las tablas de los archivos SQL de la bóveda.

Habla JSON-RPC 2.0 por stdin y stdout, un mensaje por línea. Lo que escribe en
stderr acaba en el registro del plugin (log.txt). Solo usa la biblioteca estándar.
"""
import json
import re
import sys

SQL = (".sql", ".ddl", ".pgsql", ".psql", ".mysql")
CREATE = re.compile(
    r'create\s+table\s+(?:if\s+not\s+exists\s+)?([`"\[]?[\w.]+[`"\]]?)\s*\(',
    re.IGNORECASE,
)
next_id = 0


def send(message):
    message["jsonrpc"] = "2.0"
    sys.stdout.write(json.dumps(message, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def ask(method, params):
    """Pide algo a la app y espera su respuesta. Mientras tanto la app no nos pide
    nada más: está esperando la respuesta a su propia petición."""
    global next_id
    next_id += 1
    mine = f"p{next_id}"
    send({"id": mine, "method": method, "params": params})
    for line in sys.stdin:
        message = json.loads(line)
        if message.get("id") == mine and "method" not in message:
            if "error" in message:
                raise RuntimeError(message["error"]["message"])
            return message["result"]
    sys.exit(0)


def notify(method, params):
    """Un aviso a la app, sin respuesta."""
    send({"method": method, "params": params})


def clean(name):
    return name.strip('`"[]').split(".")[-1]


def statements(text):
    """Cada CREATE TABLE: nombre y lo que va entre sus paréntesis."""
    for found in CREATE.finditer(text):
        depth, start = 1, found.end()
        at = start
        while at < len(text) and depth:
            depth += {"(": 1, ")": -1}.get(text[at], 0)
            at += 1
        yield clean(found.group(1)), text[start : at - 1]


def columns(body):
    """Nombre y tipo de cada columna. Las restricciones de tabla no cuentan."""
    parts, depth, piece = [], 0, ""
    for c in body:
        if c == "," and depth == 0:
            parts.append(piece)
            piece = ""
            continue
        depth += {"(": 1, ")": -1}.get(c, 0)
        piece += c
    parts.append(piece)
    out = []
    for part in parts:
        words = part.split()
        if not words or words[0].upper() in ("PRIMARY", "FOREIGN", "CONSTRAINT", "UNIQUE", "CHECK", "KEY", "INDEX"):
            continue
        out.append([clean(words[0]), words[1] if len(words) > 1 else ""])
    return out


def sql_files(folder=""):
    for entry in ask("vault/list", {"folder": folder}):
        if entry.endswith("/"):
            yield from sql_files(entry[:-1])
        elif entry.lower().endswith(SQL):
            yield entry


def tables():
    """Todas las tablas de la bóveda: nombre → (archivo, columnas)."""
    found = {}
    for path in sql_files():
        try:
            text = ask("vault/read", {"path": path})
        except RuntimeError as error:
            print(f"No se pudo leer {path}: {error}", file=sys.stderr)
            continue
        for name, body in statements(text):
            found.setdefault(name, (path, columns(body)))
    return found


def sidebar():
    found = tables()
    if not found:
        return {"type": "text", "text": "No hay tablas en los archivos SQL.", "style": "muted"}
    nodes = [
        {"id": f"tabla:{name}", "label": name, "icon": "table", "leaf": True}
        for name in sorted(found, key=str.lower)
    ]
    return {"type": "tree", "nodes": nodes}


def view(table):
    found = tables()
    if table not in found:
        return {"type": "text", "text": f"No existe la tabla «{table}».", "style": "muted"}
    path, cols = found[table]
    return {
        "type": "stack",
        "children": [
            {"type": "text", "text": table, "style": "title"},
            {"type": "text", "text": path, "style": "muted"},
            {"type": "table", "columns": ["Columna", "Tipo"], "rows": cols},
        ],
    }


def handle(method, params):
    if method == "initialize":
        print(f"Abierto en la bóveda «{params.get('vault')}».", file=sys.stderr)
        return {}
    if method == "sidebar/children":
        return sidebar()
    if method == "view/render":
        return view(params.get("args", {}).get("table", ""))
    if method == "event":
        target, item = params.get("target"), params.get("id", "")
        if target == "tablas" and item.startswith("tabla:"):
            table = item[6:]
            # El título distingue las pestañas: «Columnas · clientes».
            notify("app/openView", {"view": "columnas", "args": {"table": table}, "title": table})
        # Sin árbol en la respuesta, la app vuelve a pedir lo que se ve.
        return None
    if method == "command/run":
        notify("ui/refresh", {"target": "tablas"})
        notify("app/notify", {"text": "Tablas recargadas.", "kind": "info"})
        return None
    raise KeyError(method)


def main():
    for line in sys.stdin:
        try:
            message = json.loads(line)
        except ValueError:
            continue
        method, mid = message.get("method"), message.get("id")
        if method is None:
            continue
        if method == "shutdown":
            if mid is not None:
                send({"id": mid, "result": None})
            return
        try:
            result = handle(method, message.get("params") or {})
            if mid is not None:
                send({"id": mid, "result": result})
        except KeyError:
            if mid is not None:
                send({"id": mid, "error": {"code": -32601, "message": f"Método desconocido: {method}"}})
        except Exception as error:  # el plugin no debe caerse por un archivo raro
            print(f"Error en {method}: {error}", file=sys.stderr)
            if mid is not None:
                send({"id": mid, "error": {"code": -32000, "message": str(error)}})


if __name__ == "__main__":
    main()
