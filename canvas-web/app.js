"use strict";
const $ = (id) => document.getElementById(id),
  c = document.querySelector("canvas"),
  ctx = c.getContext("2d"),
  uuid = () => {
    let b = crypto.getRandomValues(new Uint8Array(16));
    b[6] = (b[6] & 15) | 64;
    b[8] = (b[8] & 63) | 128;
    return Array.from(
      b,
      (v, i) =>
        ([4, 6, 8, 10].includes(i) ? "-" : "") +
        v.toString(16).padStart(2, "0"),
    ).join("");
  };
// LAN browsers expose platform hints, not the user-assigned system name.
function browserDevice({ userAgent: ua, maxTouchPoints }) {
  if (/iPad/.test(ua) || (/Macintosh/.test(ua) && maxTouchPoints > 1))
    return "iPad";
  if (/iPhone|iPod/.test(ua)) return "iPhone";
  if (/Android/.test(ua)) {
    const model = ua.match(/Android [^;()]+;\s*(?:[a-z]{2}[-_][A-Z]{2};\s*)?([^;()]+?)(?: Build\/|[;)])/i)?.[1].trim();
    if (model && !/^(K|wv|Mobile|Tablet|[a-z]{2}[-_][A-Z]{2})$/i.test(model))
      return model.slice(0, 36);
    return /Mobile/.test(ua) ? "Teléfono Android" : "Tablet Android";
  }
  if (/Windows/.test(ua)) return "PC Windows";
  if (/Macintosh/.test(ua)) return "Mac";
  if (/CrOS/.test(ua)) return "Chromebook";
  if (/Linux/.test(ua)) return "PC Linux";
  return "Dispositivo";
}
const client = uuid(),
  token = location.hash.slice(1),
  historyStack = [],
  future = [],
  ops = [],
  touches = new Map();
let objects = Object.create(null),
  rev = -1,
  peers = {},
  host = false,
  deviceName = browserDevice(navigator),
  alias = "",
  pointer,
  view = { x: 0, y: 0, z: 1 },
  follow = false,
  tool = "Pluma",
  selection = [],
  draft,
  gesture,
  pinch,
  grid = true,
  guides = true,
  ruler = false,
  correct = false,
  stylus = false,
  opacity = 1,
  fill = "",
  clipboard = [],
  rejected = false,
  revoked = false;
const ink = () =>
  "hsl(" + (parseInt(client.slice(0, 6), 16) % 360) + " 68% 32%)";

// Tema: el de la app (?app=) salvo que el tablero tenga uno propio (?look=). Los invitados,
// sin app, siguen al sistema. Los colores guardados no cambian: los neutros oscuros se pintan
// claros sobre el papel oscuro y al revés, y al exportar todo sale como se guardó.
const params = new URLSearchParams(location.search),
  systemDark = matchMedia("(prefers-color-scheme: dark)");
let appDark = params.has("app")
    ? params.get("app") === "dark"
    : systemDark.matches,
  look = ["light", "dark"].includes(params.get("look"))
    ? params.get("look")
    : "auto";
const paper = {
  dark: false,
  dot: "#d3d7d3",
  select: "#c98516",
  guide: "#d26a2c",
};
function applyTheme() {
  const dark = look === "auto" ? appDark : look === "dark";
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  Object.assign(
    paper,
    dark
      ? { dark, dot: "#343a37", select: "#e5a33d", guide: "#f08a4b" }
      : { dark, dot: "#d3d7d3", select: "#c98516", guide: "#d26a2c" },
  );
  const button = document.getElementById("look");
  if (button) {
    const name = { auto: "como la app", light: "claro", dark: "oscuro" }[look];
    button.title = "Tema del tablero: " + name;
    button.setAttribute("aria-label", button.title);
    button.dataset.look = look;
  }
  if ($("swatches")?.children.length) paintSwatches();
  if (typeof draw === "function") draw();
}
// La app avisa al cambiar de tema mientras el tablero está abierto.
window.appTheme = (mode) => {
  appDark = mode === "dark";
  applyTheme();
};
if (!params.has("app"))
  systemDark.addEventListener?.("change", (e) => {
    appDark = e.matches;
    applyTheme();
  });
function rgbOf(color) {
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6})([0-9a-f]{2})?$/i.exec(String(color));
  if (!m) return null;
  const hex =
    m[1].length === 3
      ? [...m[1]].map((c) => c + c).join("")
      : m[1];
  return [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
}
const luminance = ([r, g, b]) =>
  [r, g, b]
    .map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
    .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
// Un neutro se pinta con la luminosidad al revés: el negro de tinta se ve claro de noche.
function adapt(color) {
  if (!paper.dark) return color;
  const rgb = rgbOf(color);
  if (!rgb || Math.max(...rgb) - Math.min(...rgb) > 0.15) return color;
  const alpha = String(color).length === 9 ? String(color).slice(7) : "";
  const v = rgb.map((c) => 1 - c);
  const shade = (c) =>
    Math.round(Math.min(1, Math.max(0, c)) * 255)
      .toString(16)
      .padStart(2, "0");
  // Ni blanco puro ni negro puro: el papel oscuro no es negro.
  const lift = luminance(rgb) < 0.5 ? -0.06 : 0.08;
  return "#" + v.map((c) => shade(c + lift)).join("") + alpha;
}
const isLight = (color) => {
  const rgb = rgbOf(color);
  return !!rgb && luminance(rgb) > 0.45;
};
const scene = (o) => o?.type === "Escena";
const list = () =>
  Object.keys(objects)
    .filter((k) => objects[k] && !scene(objects[k]))
    .sort((a, b) => objects[a].z - objects[b].z);
const selected = () =>
  selection.filter((k) => objects[k] && !objects[k].locked);
function apply({ key, value }) {
  if (value === null) delete objects[key];
  else objects[key] = { ...objects[key], ...value };
}
function commit(changes, stack = historyStack, reset = true) {
  if (rev < 0) return;
  if (changes.some(([, v]) => v?.data || v?.points)) {
    const next = { ...objects };
    for (const [k, v] of changes) {
      if (v === null) delete next[k];
      else next[k] = { ...next[k], ...v };
    }
    if (new Blob([JSON.stringify(next)]).size > 32 * 1024 * 1024 - 1024) {
      alert(
        "El cambio supera los 32 MiB. Elimina adjuntos antes de continuar.",
      );
      return;
    }
  }
  // Detach surviving connectors at their current positions. Keep this in the
  // same undo group as the deletion so restoring a shape restores its links.
  const removed = new Set(
    changes.filter(([, v]) => v === null).map(([k]) => k),
  );
  if (removed.size)
    for (const key of list()) {
      const line = objects[key];
      if (
        removed.has(key) ||
        !lines.includes(line.type) ||
        (!removed.has(line.start) && !removed.has(line.end))
      )
        continue;
      const [a, b] = endpoints(line);
      changes.push([
        key,
        {
          x: a.x,
          y: a.y,
          w: b.x - a.x,
          h: b.y - a.y,
          start: removed.has(line.start) ? null : (line.start ?? null),
          end: removed.has(line.end) ? null : (line.end ?? null),
        },
      ]);
    }
  const inv = [];
  for (const [key, value, , originalText] of changes) {
    const prev = objects[key];
    const back = !prev
      ? null
      : value === null
        ? prev
        : Object.fromEntries(
            Object.keys(value).map((k) => [k, prev[k] ?? null]),
          );
    const op = { key, value, id: uuid(), create: !prev };
    if (prev && typeof value?.text === "string") {
      op.base_text = originalText ?? prev.text ?? "";
      back.text = op.base_text;
    }
    inv.unshift([key, back, value === null, value?.text]);
    ops.push(op);
    apply(op);
  }
  if (inv.length) {
    wakeSync();
    stack.push(inv);
    if (stack.length > 100) stack.shift();
    if (reset) future.length = 0;
    status(revoked ? "Sesión cerrada · guarda una copia" : "Pendiente");
  }
  draw();
}
function reverse(from, to) {
  let actions = from.pop();
  if (actions)
    commit(
      actions.filter(([k, v, restore]) => objects[k] || restore),
      to,
      false,
    );
}
function patch(fn) {
  commit(selected().map((k, i) => [k, fn(objects[k], i)]));
}
function create(o) {
  let key = uuid();
  selection = scene(o) ? [] : [key];
  commit([[key, { z: Date.now(), ...o }]]);
  return key;
}
function status(s) {
  const label = $("status");
  if (label.textContent !== s) {
    label.textContent = s;
    label.title = s;
  }
  label.dataset.state = s.startsWith("Guardado") ? "ok" : "notice";
  $("undo").disabled = !historyStack.length;
  $("redo").disabled = !future.length;
}
// Keep one request in flight. Never shorten a network or disk retry.
let syncTimer,
  syncDue = Infinity,
  syncing = false,
  backingOff = false,
  activeUntil = 0,
  peerSnapshot = "";
function scheduleSync(ms) {
  clearTimeout(syncTimer);
  syncDue = performance.now() + ms;
  syncTimer = setTimeout(sync, ms);
}
function wakeSync() {
  if (revoked || backingOff) return;
  const now = performance.now();
  activeUntil = now + 900;
  if (syncing) return;
  const ms = ops.length ? 0 : 16;
  if (now + ms < syncDue) scheduleSync(ms);
}
async function sync() {
  syncing = true;
  let delay = null,
    count = Math.min(ops.length, 1000);
  if (ops.some((o) => o.value?.data)) {
    const index = ops.findIndex((o) => o.value?.data);
    count = Math.min(count, index || 1);
  }
  try {
    const response = await fetch("/sync", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        client,
        token,
        rev,
        delta: true,
        ops: ops.slice(0, count),
        presence: {
          name: alias || deviceName,
          color: ink(),
          pointer,
          view,
          width: innerWidth,
          height: innerHeight,
          draft: draft?.points?.length < 4000 ? draft : null,
        },
      }),
      signal: AbortSignal.timeout?.(8000),
    });
    if (!response.ok) {
      peers = {};
      peerSnapshot = "";
      draw();
      if (response.status === 403) {
        revoked = true;
        status("Sesión cerrada · guarda una copia");
        return;
      }
      if (response.status === 413) {
        // Remove only rejected local creations subsequently deleted by their author.
        // The host accepts each batch atomically. Other pending changes stay queued.
        let discarded = false;
        for (const entry of ops.slice(0, count)) {
          if (!entry.create || !entry.value || objects[entry.key]) continue;
          if (
            !ops.some((edit) => edit.key === entry.key && edit.value === null)
          )
            continue;
          for (let j = ops.length - 1; j >= 0; j--)
            if (ops[j].key === entry.key) ops.splice(j, 1);
          discarded = true;
        }
        if (discarded) {
          status("Reintentando…");
          return;
        }
        rejected = true;
      }
      delay = 3000;
      status(
        {
          429: "Sesión llena · reintentando",
          507: "Error de disco · cambios pendientes",
          409: "Conflicto de archivo",
          413: "Sin espacio · ver Menú",
        }[response.status] || "No se pudo guardar",
      );
      return;
    }
    let data = await response.json();
    rejected = false;
    ops.splice(0, count);
    if (data.objects) {
      objects = Object.assign(Object.create(null), data.objects);
      ops.forEach(apply);
    } else if (data.delta) {
      for (const [key, value] of Object.entries(data.delta)) {
        if (value === null) delete objects[key];
        else objects[key] = value;
      }
      ops.forEach(apply);
    }
    const snapshot = JSON.stringify(data.peers || {});
    const changed = rev !== data.rev || count || snapshot !== peerSnapshot;
    peerSnapshot = snapshot;
    if (changed) activeUntil = performance.now() + 900;
    rev = data.rev;
    peers = data.peers || {};
    host = data.host;
    if (data.deviceName) deviceName = data.deviceName;
    if (data.title) {
      $("title").textContent = data.title;
      document.title = data.title + " · Drasil";
    }
    let viewChanged = false;
    if (follow && !gesture) {
      const p = Object.values(peers).find((p) => p.host);
      if (p?.view) {
        const { x, y } = p.view;
        const scale = Math.min(innerWidth / p.width, innerHeight / p.height);
        const z = Math.max(0.03, Math.min(p.view.z * scale, 32));
        viewChanged = x !== view.x || y !== view.y || z !== view.z;
        if (viewChanged) view = { x, y, z };
      }
    }
    if (images.size && (data.objects || data.delta)) {
      const used = new Set();
      for (const o of Object.values(objects)) if (o.data) used.add(o.data);
      for (const key of images.keys()) if (!used.has(key)) images.delete(key);
    }
    const participants = 1 + Object.keys(peers).length;
    status(
      ops.length
        ? "Pendiente"
        : participants === 1
          ? "Guardado"
          : `Guardado · ${participants} en línea`,
    );
    if (changed || viewChanged) draw();
    retry = 500;
  } catch {
    status("Sin conexión · " + ops.length + " pendientes");
    peers = {};
    peerSnapshot = "";
    draw();
    delay = retry * (1 + Math.random());
    retry = Math.min(10000, retry * 2);
  } finally {
    syncing = false;
    backingOff = delay !== null;
    if (!revoked) {
      const shared = Object.keys(peers).length > 0;
      const interval = !shared ? 120 : performance.now() < activeUntil ? 16 : 60;
      scheduleSync(delay ?? (ops.length ? 0 : interval));
    }
  }
}
let retry = 500;
window.addEventListener("beforeunload", (e) => {
  if (ops.length) {
    e.preventDefault();
    e.returnValue = true;
  }
});

const center = (o) => ({ x: o.x + o.w / 2, y: o.y + o.h / 2 });
function box(o) {
  return {
    x: Math.min(o.x, o.x + o.w),
    y: Math.min(o.y, o.y + o.h),
    w: Math.abs(o.w),
    h: Math.abs(o.h),
  };
}
function bounds(keys) {
  let x = Infinity,
    y = x,
    r = -x,
    b = r;
  for (let k of keys) {
    let o = objects[k];
    if (!o || ![o.x, o.y, o.w, o.h].every(Number.isFinite)) continue;
    let p = center(o),
      a = ((o.angle || 0) * Math.PI) / 180,
      u = Math.abs(Math.cos(a)),
      v = Math.abs(Math.sin(a)),
      w = (Math.abs(o.w) * u + Math.abs(o.h) * v) / 2 + (o.size || 1),
      h = (Math.abs(o.h) * u + Math.abs(o.w) * v) / 2 + (o.size || 1);
    x = Math.min(x, p.x - w);
    y = Math.min(y, p.y - h);
    r = Math.max(r, p.x + w);
    b = Math.max(b, p.y + h);
  }
  return isFinite(x)
    ? { x: x - 20, y: y - 20, w: r - x + 40, h: b - y + 40 }
    : { x: -200, y: -200, w: 400, h: 400 };
}
// Lo que lleva cada tarjeta de hoja o imagen. Solo lo tiene quien abrió el tablero en su
// equipo: un invitado ve el nombre. Se pide lo que está a la vista, y se suelta lo demás.
const contents = new Map(),
  FRESH = 15000;
let wanting;
const roomy = (o) => Math.abs(o.h) >= 110 && Math.abs(o.w) >= 120;
const picture = (file) => /\.(png|jpe?g|gif|webp)$/i.test(file);
const cardKey = (o) => o.file + "\n" + (o.subpath || "");
function content(o) {
  if (!host || !roomy(o) || typeof o.file !== "string") return null;
  if (!picture(o.file) && !/\.md$/i.test(o.file)) return null;
  const known = contents.get(cardKey(o));
  if (!known || (!known.busy && performance.now() - known.at > FRESH && !picture(o.file)))
    want();
  return known?.value ?? null;
}
function inView(o) {
  const { x, y, w, h } = box(o),
    r = c.getBoundingClientRect();
  return (
    x < view.x + r.width / 2 / view.z &&
    x + w > view.x - r.width / 2 / view.z &&
    y < view.y + r.height / 2 / view.z &&
    y + h > view.y - r.height / 2 / view.z
  );
}
function want() {
  wanting ??= setTimeout(load, 120);
}
const askApp = (body) =>
  fetch("/app", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token, ...body }),
  });
async function load() {
  const seen = new Map();
  for (const k of list()) {
    const o = objects[k];
    if (card(o) && typeof o.file === "string" && roomy(o) && inView(o))
      seen.set(cardKey(o), o);
  }
  for (const [key, known] of contents)
    if (!seen.has(key) && !known.busy) {
      known.value?.close?.();
      contents.delete(key);
    }
  const now = performance.now(),
    texts = [],
    pictures = [];
  for (const [key, o] of seen) {
    const known = contents.get(key);
    if (known && (known.busy || picture(o.file) || now - known.at < FRESH)) continue;
    if (picture(o.file)) {
      if (pictures.length < 24) pictures.push([key, o]);
    } else if (/\.md$/i.test(o.file) && texts.length < 64) texts.push([key, o]);
  }
  const put = (key, value) => contents.set(key, { value, at: performance.now() });
  for (const [key] of [...texts, ...pictures])
    contents.set(key, { ...contents.get(key), busy: true });
  let changed = false;
  if (texts.length)
    try {
      const response = await askApp({
        files: texts.map(([, o]) => ({ file: o.file, sub: o.subpath })),
      });
      const found = response.ok ? (await response.json()).texts : [];
      texts.forEach(([key], i) => {
        const value = found[i] ?? null;
        changed ||= value !== contents.get(key)?.value;
        put(key, value);
      });
    } catch {
      texts.forEach(([key]) => put(key, contents.get(key)?.value ?? null));
    }
  for (const [key, o] of pictures)
    try {
      const response = await askApp({ image: o.file });
      const blob = response.ok ? await response.blob() : null;
      // Al tamaño de una tarjeta: una foto entera ocuparía decenas de MB.
      put(key, blob && (await createImageBitmap(blob, { resizeWidth: 800, resizeQuality: "high" })));
      changed = true;
    } catch {
      put(key, null);
    }
  wanting = null;
  if (changed) draw();
}
// Una línea de Markdown como se lee: sin símbolos, con su viñeta y su peso.
function readable(line) {
  const title = /^#{1,6} +(.*)$/.exec(line);
  let text = title ? title[1] : line;
  text = text
    .replace(/^(\s*)[-*+] \[[ ]\] /, "$1☐ ")
    .replace(/^(\s*)[-*+] \[[^\]]\] /, "$1☑ ")
    .replace(/^(\s*)[-*+] /, "$1• ")
    .replace(/^\s*> ?/, "")
    .replace(/!?\[\[([^\]|]*\|)?([^\]]*)\]\]/g, "$2")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/(\*\*|__|~~|==|`)/g, "")
    .replace(/<[^>]+>/g, "")
    .replace(/ \^[\w-]+$/, "");
  return { text, bold: !!title };
}
const ruler2d = document.createElement("canvas").getContext("2d");
function wrap(text, font, width) {
  ruler2d.font = font;
  const out = [];
  let line = "";
  for (const word of text.split(/(?<=\s)/)) {
    if (line && ruler2d.measureText(line + word).width > width) {
      out.push(line);
      line = "";
    }
    line += word;
  }
  if (line.trim()) out.push(line);
  return out;
}
// El título arriba y debajo lo que cabe de la hoja, o la imagen entera.
function cardBody(g, o, value, { x, y, w, h }, color) {
  g.fillStyle = color;
  g.textAlign = "left";
  g.font = "bold 14px sans-serif";
  const name = String(o.text || o.file).split("\n")[0];
  g.fillText(name, x + 32, y + 20, Math.max(1, w - 40));
  if (typeof value !== "string") {
    const s = Math.min((w - 16) / value.width, (h - 40) / value.height);
    g.drawImage(
      value,
      x + (w - value.width * s) / 2,
      y + 32 + (h - 40 - value.height * s) / 2,
      value.width * s,
      value.height * s,
    );
    return;
  }
  let at = y + 42;
  for (const raw of value.split("\n")) {
    if (!raw.trim()) continue;
    const { text, bold } = readable(raw);
    const font = (bold ? "bold " : "") + "13px sans-serif";
    for (const line of wrap(text, font, w - 20)) {
      if (at > y + h - 8) return;
      g.font = font;
      g.fillText(line, x + 10, at, Math.max(1, w - 20));
      at += 17;
    }
  }
}
// La app suelta aquí las hojas que se arrastran desde el explorador.
window.appDrop = (cards, clientX, clientY) => {
  if (rev < 0) return;
  const p = pos({ clientX, clientY });
  const made = cards.map((o, i) => [
    uuid(),
    { ...o, x: p.x + i * 24, y: p.y + i * 24, z: Date.now() + i },
  ]);
  selection = made.map(([k]) => k);
  commit(made);
  choose("Seleccionar");
};
const images = new Map();
function image(o) {
  if (!/^data:image\/(jpeg|webp|png|gif);base64,/.test(o.data)) return;
  if (!images.has(o.data)) {
    let i = new Image();
    i.onload = draw;
    images.set(o.data, i);
    i.src = o.data;
  }
  return images.get(o.data);
}
function endpoints(o) {
  const moving = (k) =>
    gesture?.moves?.[k] ? { ...objects[k], ...gesture.moves[k] } : objects[k];
  const start = moving(o.start),
    end = moving(o.end);
  const a = start ? center(start) : { x: o.x, y: o.y },
    b = end ? center(end) : { x: o.x + o.w, y: o.y + o.h };
  function edge(shape, from, to) {
    if (!shape) return from;
    let dx = to.x - from.x,
      dy = to.y - from.y;
    if (["Curva", "Angular"].includes(o.type) && dx) dy = 0;
    const angle = ((shape.angle || 0) * Math.PI) / 180;
    let u =
        (dx * Math.cos(angle) + dy * Math.sin(angle)) /
        (Math.abs(shape.w) || 1),
      v =
        (dy * Math.cos(angle) - dx * Math.sin(angle)) /
        (Math.abs(shape.h) || 1);
    let t =
      0.5 /
      ((shape.type === "Óvalo"
        ? Math.hypot(u, v)
        : shape.type === "Rombo"
          ? Math.abs(u) + Math.abs(v)
          : Math.max(Math.abs(u), Math.abs(v))) || 1);
    return { x: from.x + dx * t, y: from.y + dy * t };
  }
  return [edge(start, a, b), edge(end, b, a)];
}
function render(g, o, Path = Path2D) {
  if (!o || ![o.x, o.y, o.w, o.h].every(Number.isFinite)) return;
  g.save();
  try {
    let { x, y, w, h } = box(o),
      p = center(o);
    g.translate(p.x, p.y);
    g.rotate(((o.angle || 0) * Math.PI) / 180);
    g.translate(-p.x, -p.y);
    g.lineJoin = g.lineCap = "round";
    g.lineWidth = o.size || 2;
    g.strokeStyle = adapt(o.color || "#224538");
    g.globalAlpha = o.opacity ?? 1;
    let shape = new Path();
    if (Array.isArray(o.points)) {
      let pts = o.points;
      if (o.fill && pts.length > 2) {
        for (let [i, a] of pts.entries())
          shape[i ? "lineTo" : "moveTo"](o.x + a[0] * o.w, o.y + a[1] * o.h);
        shape.closePath();
        g.fillStyle = adapt(o.fill);
        g.fill(shape);
      }
      // A single path for constant-pressure ink avoids dark joins and excess SVG nodes.
      if (
        pts.length > 1 &&
        pts.every((a) => a[2] === pts[0][2]) &&
        !["Cálamo", "Crayón", "Estilográfica"].includes(o.type)
      ) {
        g.lineWidth = Math.max(0.1, o.size * (pts[0][2] || 1));
        g.beginPath();
        pts.forEach((a, i) =>
          g[i ? "lineTo" : "moveTo"](o.x + a[0] * o.w, o.y + a[1] * o.h),
        );
        g.stroke();
        return;
      }
      for (let i = 0; i < pts.length; i++) {
        let a = pts[i],
          b = pts[i - 1] || a;
        const direction = Math.atan2((a[1] - b[1]) * o.h, (a[0] - b[0]) * o.w);
        const factor =
          o.type === "Cálamo"
            ? 0.25 + Math.abs(Math.sin(direction - 0.8))
            : o.type === "Crayón"
              ? 0.7 + 0.3 * Math.sin(i * 5)
              : o.type === "Estilográfica"
                ? 0.45 + Math.abs(Math.sin(direction))
                : 1;
        g.lineWidth = Math.max(0.1, o.size * (a[2] || 1) * factor);
        g.beginPath();
        g.moveTo(o.x + b[0] * o.w, o.y + b[1] * o.h);
        g.lineTo(o.x + a[0] * o.w + 0.001, o.y + a[1] * o.h);
        g.stroke();
      }
      return;
    }
    if (["Flecha", "Línea", "Curva", "Angular"].includes(o.type)) {
      let [a, b] = endpoints(o);
      shape.moveTo(a.x, a.y);
      let mid = (b.x + a.x) / 2;
      if (o.type === "Angular") {
        shape.lineTo(mid, a.y);
        shape.lineTo(mid, b.y);
      }
      if (o.type === "Curva") shape.bezierCurveTo(mid, a.y, mid, b.y, b.x, b.y);
      else shape.lineTo(b.x, b.y);
      const arrows = o.arrows || (o.type === "Línea" ? "ninguno" : "fin");
      function arrow(from, to) {
        const ang = ["Flecha", "Línea"].includes(o.type)
          ? Math.atan2(to.y - from.y, to.x - from.x)
          : to.x < from.x
            ? Math.PI
            : 0;
        for (let t of [-0.55, 0.55]) {
          shape.moveTo(to.x, to.y);
          shape.lineTo(
            to.x - 16 * Math.cos(ang + t),
            to.y - 16 * Math.sin(ang + t),
          );
        }
      }
      if (["fin", "ambos"].includes(arrows)) arrow(a, b);
      if (["inicio", "ambos"].includes(arrows)) arrow(b, a);
      g.stroke(shape);
      return;
    }
    if (o.type === "Óvalo" || o.mask)
      shape.ellipse(p.x, p.y, w / 2, h / 2, 0, 0, 2 * Math.PI);
    else if (o.type === "Rombo" || o.type === "Triángulo") {
      shape.moveTo(p.x, y);
      shape.lineTo(x + w, o.type === "Rombo" ? p.y : y + h);
      shape.lineTo(o.type === "Rombo" ? p.x : x, y + h);
      shape.lineTo(x, o.type === "Rombo" ? p.y : y + h);
      shape.closePath();
    } else shape.rect(x, y, w, h);
    // El fondo que de verdad se ve, para elegir encima un texto que se lea.
    let shown = null;
    if (o.fill || o.type === "Nota" || card(o)) {
      shown =
        o.type === "Nota" && !o.fill
          ? "#ffeb95"
          : adapt(o.fill || (o.url ? "#e8f1fb" : "#f4f1ea"));
      g.fillStyle = shown;
      g.fill(shape);
    }
    if (o.data) {
      let i = image(o);
      if (i) {
        g.clip(shape);
        const crop = o.crop || 1;
        if (i.naturalWidth)
          g.drawImage(
            i,
            x - (w * (crop - 1)) / 2,
            y - (h * (crop - 1)) / 2,
            w * crop,
            h * crop,
          );
        return;
      }
    }
    if (!["Texto", "Nota"].includes(o.type)) g.stroke(shape);
    if (card(o)) {
      g.save();
      g.font = "16px sans-serif";
      g.textAlign = "left";
      g.fillText(cardIcon(o), x + 8, y + 21);
      g.restore();
      const inside = content(o);
      if (inside) {
        const color = o.color || "#222";
        g.clip(shape);
        cardBody(g, o, inside, { x, y, w, h }, shown && isLight(shown) ? color : adapt(color));
        return;
      }
    }
    if (o.text) {
      let sz = o.fontSize || 20;
      g.font =
        (o.italic ? "italic " : "") +
        (o.bold ? "bold " : "") +
        sz +
        "px " +
        (o.font || "sans-serif");
      g.textAlign = o.align || "center";
      const text = o.color || (o.url ? "#165980" : "#222");
      g.fillStyle = shown && isLight(shown) ? text : adapt(text);
      g.clip(shape);
      let lines = String(o.text).split("\n");
      lines.forEach((l, i) =>
        g.fillText(
          l,
          o.align === "left" ? x + 6 : p.x,
          p.y + (i - (lines.length - 1) / 2) * sz * 1.2 + sz * 0.35,
          Math.max(1, w - 10),
        ),
      );
    }
  } catch {
    /* Ignorar objetos incompletos sin interrumpir la sincronización. */
  } finally {
    g.restore();
  }
}
function draw() {
  if (
    ![view.z, view.x, view.y].every(Number.isFinite) ||
    Math.abs(view.x) > 1e10 ||
    Math.abs(view.y) > 1e10
  )
    view = { x: 0, y: 0, z: 1 };
  view.z = Math.max(0.03, Math.min(view.z, 32));
  const { width, height } = c.getBoundingClientRect();
  if (!width || !height) return;
  const d = devicePixelRatio || 1;
  const pixelWidth = Math.round(width * d);
  const pixelHeight = Math.round(height * d);
  if (c.width !== pixelWidth) c.width = pixelWidth;
  if (c.height !== pixelHeight) c.height = pixelHeight;
  let g = ctx,
    z = view.z;
  g.setTransform(c.width / width, 0, 0, c.height / height, 0, 0);
  g.clearRect(0, 0, width, height);
  g.translate(width / 2 - view.x * z, height / 2 - view.y * z);
  g.scale(z, z);
  if (grid) {
    let step = 32 * Math.pow(2, -Math.floor(Math.log2(z)));
    g.fillStyle = paper.dot;
    for (
      let x = Math.floor((view.x - width / 2 / z) / step) * step;
      x < view.x + width / 2 / z;
      x += step
    )
      for (
        let y = Math.floor((view.y - height / 2 / z) / step) * step;
        y < view.y + height / 2 / z;
        y += step
      ) {
        g.beginPath();
        g.arc(x, y, 1 / z, 0, 2 * Math.PI);
        g.fill();
      }
  }
  for (let k of list()) {
    let o = objects[k];
    if (gesture?.moves?.[k]) o = { ...o, ...gesture.moves[k] };
    render(g, o);
    if (selection.includes(k) && [o.x, o.y, o.w, o.h].every(Number.isFinite)) {
      g.strokeStyle = paper.select;
      g.lineWidth = 1.6 / z;
      g.strokeRect(o.x, o.y, o.w, o.h);
    }
  }
  if (gesture?.mode === "Seleccionar" && !gesture.key && pointer) {
    g.strokeStyle = paper.select;
    g.lineWidth = 1 / view.z;
    g.strokeRect(
      gesture.p.x,
      gesture.p.y,
      pointer.x - gesture.p.x,
      pointer.y - gesture.p.y,
    );
  }
  if (gesture?.guides) {
    g.save();
    g.strokeStyle = paper.guide;
    g.lineWidth = 1 / view.z;
    g.setLineDash([5 / view.z, 4 / view.z]);
    g.beginPath();
    for (const [axis, value] of Object.entries(gesture.guides)) {
      if (axis === "x") {
        g.moveTo(value, view.y - innerHeight / view.z);
        g.lineTo(value, view.y + innerHeight / view.z);
      } else {
        g.moveTo(view.x - innerWidth / view.z, value);
        g.lineTo(view.x + innerWidth / view.z, value);
      }
    }
    g.stroke();
    g.restore();
  }
  render(g, draft);
  for (let [id, p] of Object.entries(peers)) {
    if (id === client) continue;
    render(g, p.draft);
    if (
      p.pointer &&
      Number.isFinite(p.pointer.x) &&
      Number.isFinite(p.pointer.y) &&
      typeof p.name === "string"
    ) {
      g.fillStyle = typeof p.color === "string" ? p.color : "#225544";
      g.font = 14 / z + "px sans-serif";
      g.fillText("◉ " + p.name, p.pointer.x, p.pointer.y);
    }
  }
  $("fit").textContent = Math.round(z * 100) + "%";
}
const lines = ["Flecha", "Línea", "Angular", "Curva"],
  pens = [
    "Pluma",
    "Lápiz",
    "Marcador",
    "Resaltador",
    "Acuarela",
    "Crayón",
    "Cálamo",
    "Estilográfica",
  ],
  shapes = ["Rectángulo", "Óvalo", "Triángulo", "Rombo", ...lines];
function pos(e) {
  const rect = c.getBoundingClientRect();
  return {
    x: view.x + (e.clientX - rect.left - rect.width / 2) / view.z,
    y: view.y + (e.clientY - rect.top - rect.height / 2) / view.z,
  };
}
function hit(p) {
  return list()
    .reverse()
    .find((k) => {
      if (lines.includes(objects[k].type)) {
        let [a, b] = endpoints(objects[k]);
        const mid = (a.x + b.x) / 2,
          path = new Path2D();
        path.moveTo(a.x, a.y);
        if (objects[k].type === "Angular") {
          path.lineTo(mid, a.y);
          path.lineTo(mid, b.y);
        }
        if (objects[k].type === "Curva")
          path.bezierCurveTo(mid, a.y, mid, b.y, b.x, b.y);
        else path.lineTo(b.x, b.y);
        ctx.save();
        ctx.resetTransform();
        ctx.lineWidth = 14 / view.z + Number(objects[k].size || 1);
        const found = ctx.isPointInStroke(path, p.x, p.y);
        ctx.restore();
        return found;
      }
      let o = box(objects[k]),
        r = 7 / view.z;
      return (
        p.x > o.x - r &&
        p.x < o.x + o.w + r &&
        p.y > o.y - r &&
        p.y < o.y + o.h + r
      );
    });
}
function point(e) {
  let p = pos(e);
  return [
    p.x,
    p.y,
    e.pointerType === "pen" ? Math.max(0.1, e.pressure * 2) : 1,
  ];
}
function stroke() {
  let a = gesture.path,
    x = Infinity,
    y = x,
    r = -x,
    b = r;
  for (let [u, v] of a) {
    x = Math.min(x, u);
    y = Math.min(y, v);
    r = Math.max(r, u);
    b = Math.max(b, v);
  }
  let w = r - x || 0.01,
    h = b - y || 0.01;
  Object.assign(draft, {
    x,
    y,
    w,
    h,
    points: a.map(([u, v, s]) => [(u - x) / w, (v - y) / h, s]),
  });
}
function choose(t) {
  tool = t;
  selection = [];
  for (const b of document.querySelectorAll("[data-tool]")) {
    const id = b.dataset.tool;
    const active =
      id === t ||
      (id === "Pluma" && pens.includes(t)) ||
      (id === "Figuras" && shapes.includes(t)) ||
      (id === "Borrar" && t === "Segmento");
    b.classList.toggle("active", active);
    b.setAttribute("aria-pressed", String(active));
  }
  $("ink").title = "Herramientas de dibujo · " + t;
  c.style.cursor =
    t === "Mano" ? "grab" : t === "Seleccionar" ? "default" : "crosshair";
  draw();
}
function zoom(z, e) {
  follow = false;
  let a = e && pos(e);
  view.z = Math.max(0.03, Math.min(32, z));
  if (e) {
    let b = pos(e);
    view.x += a.x - b.x;
    view.y += a.y - b.y;
  }
  draw();
}
function distance() {
  let [a, b] = touches.values();
  return Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY) || 1;
}
c.onpointerdown = (e) => {
  window.ipc?.postMessage("active");
  c.setPointerCapture(e.pointerId);
  if (e.pointerType === "touch") {
    touches.set(e.pointerId, e);
    if (touches.size > 1) {
      if (gesture?.pen) return;
      gesture = draft = null;
      pinch = distance();
      draw();
      return;
    }
  }
  if (gesture || rev < 0) return;
  if (Object.keys(peers).length) wakeSync();
  let p = pos(e),
    key = hit(p),
    mode =
      (stylus && e.pointerType === "touch") || e.button === 1 ? "Mano" : tool;
  gesture = {
    id: e.pointerId,
    mode,
    p,
    key,
    view: { ...view },
    pen: e.pointerType === "pen",
    path: [point(e)],
  };
  if (mode === "Seleccionar") {
    if (!e.shiftKey && !selection.includes(key)) selection = [];
    if (key)
      selection = [
        ...new Set([
          ...selection,
          key,
          ...list().filter(
            (k) =>
              objects[key].group && objects[key].group === objects[k].group,
          ),
        ]),
      ];
  } else if (mode === "Segmento") {
    const o = objects[key];
    if (o?.points && !o.locked) {
      let nearest = Infinity,
        index = 0;
      o.points.forEach(([x, y], i) => {
        const d = Math.hypot(o.x + x * o.w - p.x, o.y + y * o.h - p.y);
        if (d < nearest) {
          nearest = d;
          index = i;
        }
      });
      const left = o.points.slice(0, index),
        right = o.points.slice(index + 1);
      commit([
        [key, left.length ? { points: left, fill: null } : null],
        ...(right.length
          ? [[uuid(), { ...o, points: right, fill: null }]]
          : []),
      ]);
    }
  } else if (mode === "Borrar") {
    if (key && !objects[key].locked) commit([[key, null]]);
  } else if (mode !== "Mano") {
    const size = +$("size").value;
    draft = {
      type: mode,
      ...p,
      w: 0,
      h: 0,
      size:
        size *
        ({ Marcador: 3, Resaltador: 6, Acuarela: 5, Crayón: 2, Cálamo: 2 }[
          mode
        ] || 1),
      color: $("color").value,
      opacity:
        opacity * ({ Resaltador: 0.28, Acuarela: 0.15, Lápiz: 0.6 }[mode] || 1),
      fill,
    };
    if (pens.includes(mode) || mode === "Lazo") {
      stroke();
      document.body.classList.add("drawing");
    }
    if (lines.includes(mode) && key) draft.start = key;
  }
  draw();
};
c.onpointermove = (e) => {
  if (touches.has(e.pointerId)) {
    let old = touches.get(e.pointerId);
    touches.set(e.pointerId, e);
    if (pinch) {
      let dist = distance();
      view.x -= (e.clientX - old.clientX) / 2 / view.z;
      view.y -= (e.clientY - old.clientY) / 2 / view.z;
      zoom((view.z * dist) / pinch, e);
      pinch = dist;
      return;
    }
  }
  pointer = pos(e);
  if (Object.keys(peers).length) wakeSync();
  if (!gesture || gesture.id !== e.pointerId) return;
  let { p, mode } = gesture,
    dx = pointer.x - p.x,
    dy = pointer.y - p.y;
  if (mode === "Mano") {
    follow = false;
    view.x -= dx;
    view.y -= dy;
  } else if (mode === "Seleccionar" && gesture.key) {
    gesture.guides = {};
    const current = objects[gesture.key];
    if (
      guides &&
      current &&
      !current.locked &&
      !lines.includes(current.type) &&
      !e.altKey
    ) {
      const base = center(current),
        excluded = new Set(selection);
      let sx = 5 / view.z,
        sy = sx;
      for (const key of list()) {
        if (excluded.has(key) || lines.includes(objects[key].type)) continue;
        const q = center(objects[key]),
          x = Math.abs(q.x - base.x - dx),
          y = Math.abs(q.y - base.y - dy);
        if (x < sx) {
          gesture.guides.x = q.x;
          sx = x;
        }
        if (y < sy) {
          gesture.guides.y = q.y;
          sy = y;
        }
      }
      if ("x" in gesture.guides) dx = gesture.guides.x - base.x;
      if ("y" in gesture.guides) dy = gesture.guides.y - base.y;
    }
    gesture.moves = Object.fromEntries(
      selected().map((k) => [
        k,
        { x: objects[k].x + dx, y: objects[k].y + dy },
      ]),
    );
  } else if (draft) {
    if (draft.points) {
      if (ruler && mode !== "Lazo") {
        const a = gesture.path[0],
          b = point(e),
          angle =
            (Math.round(Math.atan2(b[1] - a[1], b[0] - a[0]) / (Math.PI / 12)) *
              Math.PI) /
            12,
          len = Math.hypot(b[0] - a[0], b[1] - a[1]);
        gesture.path = [
          a,
          [a[0] + len * Math.cos(angle), a[1] + len * Math.sin(angle), 1],
        ];
      } else {
        const samples = e.getCoalescedEvents?.();
        for (const sample of samples?.length ? samples : [e])
          gesture.path.push(point(sample));
      }
      stroke();
    } else {
      draft.w = dx;
      draft.h = dy;
    }
  }
  draw();
};
function finish(e, cancel) {
  touches.delete(e.pointerId);
  document.body.classList.remove("drawing");
  pinch = null;
  if (!gesture || gesture.id !== e.pointerId) return;
  if (!cancel && draft?.points && !ruler) {
    const last = gesture.path.at(-1),
      end = pos(e);
    if (last[0] !== end.x || last[1] !== end.y) {
      gesture.path.push([end.x, end.y, last[2]]);
      stroke();
    }
  }
  let { moves, mode, p, key } = gesture,
    o = draft;
  draft = gesture = null;
  wakeSync();
  if (!cancel) {
    if (o && !o.points) {
      let q = pos(e);
      o.w = q.x - p.x;
      o.h = q.y - p.y;
    }
    if (moves) commit(Object.entries(moves).filter(([k]) => objects[k]));
    if (mode === "Seleccionar" && !key) {
      let q = pos(e);
      selection = list().filter((k) => {
        let a = center(objects[k]);
        return (a.x - p.x) * (a.x - q.x) <= 0 && (a.y - p.y) * (a.y - q.y) <= 0;
      });
    }
    if (
      correct &&
      pens.includes(mode) &&
      o?.points?.length >= 8 &&
      o.w > 10 &&
      o.h > 10
    ) {
      const first = o.points[0],
        last = o.points.at(-1);
      if (Math.hypot(first[0] - last[0], first[1] - last[1]) < 0.3) {
        const corners = o.points.filter(
          ([x, y]) => Math.abs(x - 0.5) > 0.37 && Math.abs(y - 0.5) > 0.37,
        );
        o.type =
          corners.length > o.points.length * 0.1 ? "Rectángulo" : "Óvalo";
        delete o.points;
      }
    }
    if (mode === "Lazo" && o) {
      let area = new Path2D();
      o.points.forEach(([x, y], i) =>
        area[i ? "lineTo" : "moveTo"](o.x + x * o.w, o.y + y * o.h),
      );
      area.closePath();
      ctx.save();
      ctx.resetTransform();
      selection = list().filter((k) => {
        let a = center(objects[k]);
        return ctx.isPointInPath(area, a.x, a.y);
      });
      ctx.restore();
      const found = selection;
      choose("Seleccionar");
      selection = found;
      draw();
      return;
    }
    if (o) {
      if (lines.includes(mode)) {
        let end = hit(pos(e));
        if (end && end !== key) o.end = end;
      }
      if (!o.points && Math.abs(o.w) + Math.abs(o.h) < 5) {
        o.w = 160;
        o.h = 100;
      }
      if (["Texto", "Nota"].includes(mode)) {
        editText(o);
        return;
      }
      const inserted = create(o);
      if (lines.includes(mode) && o.start && !o.end) {
        page("Conectar con una figura");
        for (const type of shapes.filter((s) => !lines.includes(s)))
          btn(type, () => {
            if (!objects[inserted]) return;
            let id = uuid();
            commit([
              [
                id,
                {
                  type,
                  x: o.x + o.w - 70,
                  y: o.y + o.h - 40,
                  w: 140,
                  h: 80,
                  color: o.color,
                  size: o.size,
                  z: Date.now(),
                },
              ],
              [inserted, { end: id }],
            ]);
          });
        btn("Conservar línea", () => {});
      }
      if (!o.points) choose("Seleccionar");
      else selection = [];
    }
  }
  draw();
}
c.onpointerup = (e) => finish(e, false);
c.onpointercancel = (e) => finish(e, true);
c.onwheel = (e) => {
  e.preventDefault();
  zoom(view.z * Math.exp(-e.deltaY * 0.001), e);
};
// Una tarjeta lleva a una nota o archivo de la bóveda (`file`) o a una web (`url`).
function card(o) {
  return !!o && !o.data && (typeof o.file === "string" || typeof o.url === "string");
}
function web(url) {
  return /^https?:\/\//i.test(String(url));
}
function cardIcon(o) {
  if (o.url) return "🔗";
  const ext = String(o.file).split(".").pop().toLowerCase();
  if (ext === "md") return "📝";
  if (ext === "pdf") return "📕";
  if (["png", "jpg", "jpeg", "gif", "webp", "svg"].includes(ext)) return "🖼️";
  if (["canvas", "ycanvas"].includes(ext)) return "🧩";
  return "📎";
}
// A la app: por la ventana que la contiene o, desde el navegador del equipo, por su servidor.
function askHost(message) {
  if (window.ipc) return window.ipc.postMessage(JSON.stringify(message));
  askApp({ ask: message })
    .then((r) => {
      if (!r.ok) throw Error();
    })
    .catch(() => alert("Drasil no responde: comprueba que el tablero siga abierto en la app."));
}
// Las notas y archivos los abre Yggdrasil: el tablero no lee nada más de la bóveda.
function openCard(o) {
  // Lo pidió la persona (doble clic o el botón del menú): la app solo abre tras un clic.
  window.ipc?.postMessage("active");
  if (o.url) {
    if (!web(o.url)) return;
    if (window.ipc) window.ipc.postMessage(JSON.stringify({ web: o.url }));
    else window.open(o.url, "_blank", "noopener,noreferrer");
  } else if (host) {
    askHost({ open: o.file });
  } else {
    alert("«" + o.file + "» está en la bóveda de quien comparte: ábrelo desde Yggdrasil.");
  }
}
// Las tarjetas y textos elegidos, en orden de lectura (de arriba abajo, de izquierda a
// derecha), sin líneas, escenas, dibujos ni imágenes adjuntas.
function summarize() {
  const keys = selected().filter((k) => {
    const o = objects[k];
    return o && !o.group && !lines.includes(o.type) && !scene(o) && !o.points && !o.data;
  });
  keys.sort((k, l) => {
    const [a, b] = [objects[k], objects[l]];
    return Math.round(a.y / 40) - Math.round(b.y / 40) || a.x - b.x;
  });
  const items = keys
    .map((k) => objects[k])
    .map((o) => ({ file: o.file, sub: o.subpath, url: o.url, text: String(o.text ?? "") }));
  // Las flechas entre lo elegido, aunque no estén elegidas ellas.
  const relations = list()
    .map((k) => objects[k])
    .filter((o) => lines.includes(o.type) && keys.includes(o.start) && keys.includes(o.end))
    .map((o) => ({
      from: keys.indexOf(o.start),
      to: keys.indexOf(o.end),
      arrows: o.arrows || (o.type === "Línea" ? "ninguno" : "fin"),
      text: String(o.text ?? ""),
    }));
  if (!items.length) return alert("Elige tarjetas o textos para la nota.");
  const b = bounds(keys);
  window.ipc?.postMessage("active");
  askHost({ summary: items, relations, at: { x: b.x + b.w + 60, y: b.y } });
}
c.ondblclick = (e) => {
  let k = hit(pos(e));
  if (tool !== "Seleccionar" || !k) return;
  // Doble clic abre la tarjeta; con Alt, edita su texto como en cualquier forma.
  if (card(objects[k]) && !e.altKey) return openCard(objects[k]);
  if (!objects[k].locked) editText(objects[k], k);
};
const menu = $("menu"),
  panel = $("panel");
function page(title) {
  closePop();
  menu.dataset.anchor =
    title === "Herramientas" || title === "Tabla" ? "center" : "right";
  panel.replaceChildren();
  let h = document.createElement("h3");
  h.textContent = title;
  panel.append(h);
  if (!menu.open) menu.showModal();
}
function btn(label, action, parent = panel) {
  let b = document.createElement("button");
  b.textContent = label;
  b.onclick = () => {
    const old = panel.firstChild;
    action();
    if (menu.open && panel.firstChild === old) menu.close();
  };
  parent.append(b);
}
function actions(map, parent) {
  for (let [l, f] of Object.entries(map)) btn(l, f, parent);
}
function editText(o, k) {
  page("Texto");
  let t = document.createElement("textarea");
  t.rows = 5;
  t.cols = 30;
  const originalText = String(o.text ?? "");
  t.value = originalText;
  panel.append(t);
  btn("Aceptar", () => {
    if (k) {
      if (objects[k] && !objects[k].locked && t.value !== originalText)
        commit([[k, { text: t.value }, false, originalText]]);
    } else create({ ...o, text: t.value });
    choose("Seleccionar");
  });
  t.focus();
}
function duplicate(keys) {
  let id = uuid();
  commit(
    keys.map((o) => [
      uuid(),
      {
        ...o,
        x: o.x + 24,
        y: o.y + 24,
        z: Date.now(),
        group: o.group ? id : null,
      },
    ]),
  );
}
let styleCopy;
function pickArrows() {
  page("Extremos de línea");
  for (let arrows of ["inicio", "fin", "ambos", "ninguno"])
    btn(arrows, () => patch(() => ({ arrows })));
}
function edit() {
  page("Editar selección");
  const target = selected().map((k) => objects[k]).find(card);
  if (target) btn(target.url ? "Abrir web" : "Abrir en Yggdrasil", () => openCard(target));
  // De tablero a nota: Yggdrasil escribe una nota con lo elegido, enlazada a cada tarjeta.
  if (host && selected().length)
    btn("Crear nota con la selección", summarize);
  actions({
    Texto: () => {
      let k = selected()[0];
      if (k) editText(objects[k], k);
    },
    Duplicar: () => duplicate(selected().map((k) => objects[k])),
    Copiar: () => (clipboard = selected().map((k) => objects[k])),
    Pegar: () => duplicate(clipboard),
    Eliminar: () => commit(selected().map((k) => [k, null])),
    Girar: () => patch((o) => ({ angle: (o.angle || 0) + 15 })),
    Ampliar: () => patch((o) => ({ w: o.w * 1.2, h: o.h * 1.2 })),
    Reducir: () => patch((o) => ({ w: o.w / 1.2, h: o.h / 1.2 })),
    Bloquear: () => patch(() => ({ locked: true })),
    Desbloquear: () =>
      commit(
        selection.filter((k) => objects[k]).map((k) => [k, { locked: false }]),
      ),
    Agrupar: () => {
      let group = uuid();
      patch(() => ({ group }));
    },
    Separar: () => patch(() => ({ group: null })),
    Alinear: () => patch(() => ({ x: bounds(selected()).x + 20 })),
    Distribuir: () => {
      let b = bounds(selected());
      patch((o, i) => ({
        x:
          b.x +
          20 +
          ((b.w - 40 - o.w) * i) / Math.max(1, selected().length - 1),
      }));
    },
    "Al frente": () => patch(() => ({ z: Date.now() })),
    "Al fondo": () => patch(() => ({ z: -Date.now() })),
    Relleno: () => patch(() => ({ fill: $("color").value })),
    "Sin relleno": () => patch(() => ({ fill: null })),
    Extremos: () => pickArrows(),
    Recortar: () =>
      patch((o) => ({ crop: (o.crop || 1) >= 3 ? 1 : (o.crop || 1) + 0.5 })),
    Cursiva: () => patch((o) => ({ italic: !o.italic })),
    Viñetas: () =>
      patch((o) => ({
        text: String(o.text || "")
          .split("\n")
          .map((l) => (l.startsWith("• ") ? l.slice(2) : "• " + l))
          .join("\n"),
      })),
    "Copiar estilo": () => {
      let o = objects[selected()[0]];
      if (o)
        styleCopy = Object.fromEntries(
          [
            "fill",
            "color",
            "size",
            "opacity",
            "bold",
            "italic",
            "font",
            "fontSize",
            "align",
          ].map((k) => [k, o[k] ?? null]),
        );
    },
    "Aplicar estilo": () => {
      if (styleCopy) patch(() => styleCopy);
    },
    Máscara: () => patch((o) => ({ mask: !o.mask })),
    Negrita: () => patch((o) => ({ bold: !o.bold })),
    "Alinear texto": () =>
      patch((o) => ({ align: o.align === "left" ? "center" : "left" })),
    Tipografía: () =>
      patch((o) => ({ font: o.font === "serif" ? "sans-serif" : "serif" })),
    Tamaño: () => patch(() => ({ fontSize: +$("size").value + 10 })),
  });
  for (let k of selected()) {
    let o = objects[k];
    if (
      typeof o.data === "string" &&
      /^data:(audio|video)\/[a-z0-9.-]+;base64,/i.test(o.data)
    )
      btn("Reproducir", () => {
        page(o.text);
        let media = document.createElement(
          o.data.startsWith("data:audio/") ? "audio" : "video",
        );
        media.controls = true;
        media.src = o.data;
        panel.append(media);
        menu.addEventListener("close", () => media.pause(), { once: true });
      });
    if (
      typeof o.data === "string" &&
      o.data.startsWith("data:application/pdf;base64,")
    )
      btn("Ver PDF", () => {
        page(o.text);
        let url = URL.createObjectURL(
          new Blob(
            [
              Uint8Array.from(atob(o.data.split(",")[1]), (ch) =>
                ch.charCodeAt(0),
              ),
            ],
            { type: "application/pdf" },
          ),
        );
        let preview = document.createElement("iframe");
        preview.title = "PDF";
        preview.width = "100%";
        preview.height = "360";
        preview.src = url;
        panel.append(preview);
        menu.addEventListener("close", () => URL.revokeObjectURL(url), {
          once: true,
        });
      });
    if (typeof o.data === "string" && /^data:[^,]*;base64,/.test(o.data))
      btn("Descargar adjunto", () =>
        save(
          new Blob(
            [
              Uint8Array.from(atob(o.data.split(",")[1]), (ch) =>
                ch.charCodeAt(0),
              ),
            ],
            { type: "application/octet-stream" },
          ),
          o.text,
        ),
      );
  }
}
actions(
  {
    Seleccionar: () => choose("Seleccionar"),
    Mano: () => choose("Mano"),
    Pluma: () => choose("Pluma"),
    Borrar: () => choose("Borrar"),
    Figuras: () => shapeTray(),
    Tabla: () => tableTray(),
    Texto: () => choose("Texto"),
    Nota: () => choose("Nota"),
    Adjuntar: () => $("file").click(),
    Editar: edit,
  },
  $("tools"),
);
const icons = {
  Seleccionar: "M4 3l16 10-7 1 4 6-3 2-4-7-5 5z",
  Mano: "M7 13V6a1.5 1.5 0 0 1 3 0v5-7a1.5 1.5 0 0 1 3 0v7-6a1.5 1.5 0 0 1 3 0v7-4a1.5 1.5 0 0 1 3 0v7a7 7 0 0 1-12 5l-4-6c-1-2 1-3 2-2l2 2",
  Borrar: "M9 20l-6-6L14 3l7 7-10 10H9zm-2-10 7 7m-4 3h11",
  Adjuntar:
    "M8 14l8-8c3-3 7 1 4 4l-9 9c-5 5-12-2-7-7l9-9M7 14c-1 2 1 3 2 2l7-7",
  Editar: "M3 7h5m4 0h9M3 17h11m4 0h3M8 5h4v4H8zM14 15h4v4h-4z",

  Pluma: "M5 22 10.9 5q1.1-3 2.2 0L19 22M8 15q4 2 8 0M12 5v6",
  Texto:
    "M2 8V5q0-2 2-2h16q2 0 2 2v3M2 16v3q0 2 2 2h16q2 0 2-2v-3M2 11v2M22 11v2M8 17l4-10 4 10M9 14h6",
  Figuras: "M9 11q0-2 2-2h9q2 0 2 2v9q0 2-2 2h-9q-2 0-2-2zM9 16a7 7 0 1 1 7-7",
  Nota: "M3 6q0-3 3-3h12q3 0 3 3v13q0 2-2 2H5q-2 0-2-2zM3 7h18M7 11h10M7 15h7",
  Tabla:
    "M2 5q0-2 2-2h16q2 0 2 2v14q0 2-2 2H4q-2 0-2-2zM2 9h20M2 15h20M12 3v18",
};
const controls = new Map();
for (const b of [...$("tools").children]) {
  const label = b.textContent;
  b.title = label;
  b.dataset.tool = label;
  controls.set(label, b);
  b.setAttribute("aria-label", label);
  const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg"),
    path = document.createElementNS(icon.namespaceURI, "path");
  icon.setAttribute("viewBox", "0 0 24 24");
  icon.setAttribute("aria-hidden", "true");
  path.setAttribute("d", icons[label]);
  icon.append(path);
  b.replaceChildren(icon);
}
$("tools").replaceChildren(
  ...["Pluma", "Texto", "Figuras", "Nota", "Tabla", "Adjuntar"].map((k) =>
    controls.get(k),
  ),
);
$("palette").append(controls.get("Borrar"), controls.get("Editar"));

document
  .querySelector("footer")
  .prepend(controls.get("Seleccionar"), controls.get("Mano"));
$("ink").onclick = () => brushTray();

// ——— Bandejas emergentes: se eligen las herramientas por su dibujo, no por una lista. ———
const pop = $("pop"),
  svgNS = "http://www.w3.org/2000/svg";
let popFrom = null;
function svgIcon(paths, viewBox = "0 0 24 24") {
  const icon = document.createElementNS(svgNS, "svg");
  icon.setAttribute("viewBox", viewBox);
  icon.setAttribute("aria-hidden", "true");
  for (const spec of paths) {
    const { d, ...attrs } = typeof spec === "string" ? { d: spec } : spec;
    const path = document.createElementNS(svgNS, "path");
    path.setAttribute("d", d);
    for (const [k, v] of Object.entries(attrs)) path.setAttribute(k, v);
    icon.append(path);
  }
  return icon;
}
function openPop(anchor, build, above = false) {
  if (!pop.hidden && popFrom === anchor) return closePop();
  if (menu.open) menu.close();
  popFrom = anchor;
  pop.replaceChildren();
  build(pop);
  pop.hidden = false;
  pop.style.animation = "none";
  const a = anchor.getBoundingClientRect(),
    r = pop.getBoundingClientRect();
  const left = Math.min(
    innerWidth - r.width - 8,
    Math.max(8, a.left + a.width / 2 - r.width / 2),
  );
  let top = above ? a.top - r.height - 10 : a.bottom + 10;
  if (!above && top + r.height > innerHeight - 8) top = a.top - r.height - 10;
  pop.style.left = left + "px";
  pop.style.top = Math.max(8, top) + "px";
  pop.style.setProperty(
    "--from",
    `${a.left + a.width / 2 - left}px ${top < a.top ? r.height : 0}px`,
  );
  void pop.offsetWidth;
  pop.style.animation = "";
  anchor.setAttribute("aria-expanded", "true");
  pop.querySelector(".active, button, [tabindex]")?.focus({ preventScroll: true });
}
function closePop(refocus = false) {
  if (pop.hidden) return;
  pop.hidden = true;
  pop.replaceChildren();
  popFrom?.setAttribute("aria-expanded", "false");
  if (refocus) popFrom?.focus({ preventScroll: true });
  popFrom = null;
}
document.addEventListener(
  "pointerdown",
  (e) => {
    if (!pop.hidden && !pop.contains(e.target) && !popFrom?.contains(e.target))
      closePop();
  },
  true,
);
function heading(box, text) {
  const h = document.createElement("h4");
  h.textContent = text;
  box.append(h);
}
function tiles(box, items, className = "") {
  const grid = document.createElement("div");
  grid.className = "tiles " + className;
  items.forEach(({ label, icon, active, action }, i) => {
    const b = document.createElement("button");
    b.className = "tile" + (active ? " active" : "");
    b.title = label;
    b.setAttribute("aria-label", label);
    b.setAttribute("aria-pressed", String(!!active));
    b.style.setProperty("--i", i);
    const name = document.createElement("span");
    name.textContent = label;
    b.append(icon, name);
    b.onclick = () => {
      action();
      closePop();
    };
    grid.append(b);
  });
  box.append(grid);
  return grid;
}
const shapeIcons = {
  Rectángulo: ["M4 6q0-1.5 1.5-1.5h13Q20 4.5 20 6v12q0 1.5-1.5 1.5h-13Q4 19.5 4 18z"],
  Óvalo: ["M12 5c5 0 9 3.1 9 7s-4 7-9 7-9-3.1-9-7 4-7 9-7z"],
  Triángulo: ["M12 4.5 21 19.5H3z"],
  Rombo: ["M12 3l9 9-9 9-9-9z"],
  Línea: ["M4.5 19.5 19.5 4.5"],
  Flecha: ["M4.5 19.5 19.5 4.5M11 4.5h8.5V13"],
  Curva: ["M3 18.5c7 0 5-13 13-13h4.5M17 2.5l3.5 3-3.5 3"],
  Angular: ["M3 18.5h8.5v-13h9M17 2.5l3.5 3-3.5 3"],
};
function shapeTray() {
  openPop(controls.get("Figuras"), (box) => {
    const item = (type) => ({
      label: type,
      icon: svgIcon(shapeIcons[type]),
      active: tool === type,
      action: () => choose(type),
    });
    heading(box, "Figuras");
    tiles(box, ["Rectángulo", "Óvalo", "Triángulo", "Rombo"].map(item));
    heading(box, "Líneas y conectores");
    tiles(box, lines.map(item).sort((a, b) => lines.indexOf(a.label) - lines.indexOf(b.label)));
  });
}
// Cada punta se enseña con un trazo de muestra, del color que se está usando.
const brushLook = {
  Pluma: [{ "stroke-width": 2.4 }],
  Lápiz: [{ "stroke-width": 2, opacity: 0.6, "stroke-dasharray": "5 1.2" }],
  Marcador: [{ "stroke-width": 6 }],
  Resaltador: [{ "stroke-width": 11, opacity: 0.32, "stroke-linecap": "butt" }],
  Acuarela: [
    { "stroke-width": 13, opacity: 0.16 },
    { "stroke-width": 7, opacity: 0.18 },
  ],
  Crayón: [{ "stroke-width": 5, "stroke-dasharray": "2.2 1.4" }],
  Cálamo: [
    { "stroke-width": 1.4 },
    { "stroke-width": 1.4, transform: "translate(2 -2)" },
  ],
  Estilográfica: [{ "stroke-width": 3.2 }],
};
const sample = "M5 22c6-12 11-12 14-4s8 6 13-6 8-6 11-2";
function brushTray() {
  openPop(
    $("ink"),
    (box) => {
      box.style.setProperty("color", "var(--ink)");
      heading(box, "Puntas");
      const grid = tiles(
        box,
        pens.map((pen) => {
          const icon = svgIcon(
            brushLook[pen].map((attrs) => ({ d: sample, ...attrs })),
            "0 0 48 32",
          );
          icon.style.color = "var(--pen, var(--ink))";
          return {
            label: pen,
            icon,
            active: tool === pen,
            action: () => choose(pen),
          };
        }),
        "brushes",
      );
      grid.setAttribute("role", "group");
      heading(box, "Elegir y borrar");
      tiles(box, [
        {
          label: "Lazo",
          icon: svgIcon([
            "M12 4c5 0 8.5 2.5 8.5 5.5S17 15 12 15 3.5 12.5 3.5 9.5 7 4 12 4z",
            "M7.5 13.5c-1.5 2-.5 4.5 2 5.5l-1.5 2.5",
          ]),
          active: tool === "Lazo",
          action: () => choose("Lazo"),
        },
        {
          label: "Segmento",
          icon: svgIcon([
            "M9 20l-6-6L14 3l7 7-10 10H9z",
            "M7 10l7 7",
            { d: "M15 21h6", "stroke-dasharray": "1.5 2.5" },
          ]),
          active: tool === "Segmento",
          action: () => choose("Segmento"),
        },
        {
          label: "Borrar",
          icon: svgIcon(["M9 20l-6-6L14 3l7 7-10 10H9z", "M7 10l7 7", "M14 20h7"]),
          active: tool === "Borrar",
          action: () => choose("Borrar"),
        },
      ]);
      const row = document.createElement("div");
      row.className = "row";
      const toggle = (label, icon, on, flip) => {
        const b = document.createElement("button");
        b.className = "toggle";
        b.setAttribute("aria-pressed", String(on));
        b.append(icon, document.createTextNode(label));
        b.onclick = () => {
          const next = flip();
          b.setAttribute("aria-pressed", String(next));
          if (!pens.includes(tool)) choose("Pluma");
        };
        row.append(b);
      };
      toggle(
        "Regla 15°",
        svgIcon(["M3 17 17 3l4 4L7 21z", "M7 13l2 2M10 10l2 2M13 7l2 2"]),
        ruler,
        () => (ruler = !ruler),
      );
      toggle(
        "Corregir figuras",
        svgIcon([
          { d: "M12 4a8 8 0 1 0 8 8", "stroke-dasharray": "2 2.6" },
          "M17 3l1 2.5L20.5 6.5 18 7.5 17 10l-1-2.5L13.5 6.5 16 5.5z",
        ]),
        correct,
        () => (correct = !correct),
      );
      box.append(row);
    },
    true,
  );
}
// Tablas como en un procesador de textos: se señala el tamaño sobre una rejilla.
function tableTray() {
  const COLS = 10,
    ROWS = 8;
  let pick = { r: 3, c: 3 };
  openPop(controls.get("Tabla"), (box) => {
    heading(box, "Insertar tabla");
    const grid = document.createElement("div");
    grid.className = "grid-pick";
    grid.tabIndex = 0;
    grid.setAttribute("role", "grid");
    grid.style.setProperty("--cols", COLS);
    const cells = [];
    for (let r = 1; r <= ROWS; r++)
      for (let c = 1; c <= COLS; c++) {
        const b = document.createElement("b");
        b.dataset.r = r;
        b.dataset.c = c;
        cells.push(b);
        grid.append(b);
      }
    const size = document.createElement("div");
    size.className = "grid-size";
    const label = document.createElement("strong"),
      hint = document.createElement("span");
    hint.textContent = "Clic o Intro para insertar";
    size.append(label, hint);
    const show = () => {
      for (const b of cells)
        b.classList.toggle("on", +b.dataset.r <= pick.r && +b.dataset.c <= pick.c);
      label.textContent = `${pick.r} × ${pick.c}`;
      grid.setAttribute(
        "aria-label",
        `Tabla de ${pick.r} filas y ${pick.c} columnas`,
      );
    };
    grid.onpointermove = (e) => {
      const b = e.target.closest("b");
      if (!b) return;
      pick = { r: +b.dataset.r, c: +b.dataset.c };
      show();
    };
    grid.onclick = (e) => {
      if (!e.target.closest("b")) return;
      insertTable(pick.r, pick.c);
      closePop();
    };
    grid.onkeydown = (e) => {
      const step = {
        ArrowRight: [0, 1],
        ArrowLeft: [0, -1],
        ArrowDown: [1, 0],
        ArrowUp: [-1, 0],
      }[e.key];
      if (step) {
        e.preventDefault();
        pick = {
          r: Math.min(ROWS, Math.max(1, pick.r + step[0])),
          c: Math.min(COLS, Math.max(1, pick.c + step[1])),
        };
        show();
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        insertTable(pick.r, pick.c);
        closePop();
      }
    };
    box.append(grid, size);
    show();
  });
}
function insertTable(rows, cols) {
  const group = uuid(),
    cells = [],
    w = 132,
    h = 44,
    z = Date.now();
  for (let y = 0; y < rows; y++)
    for (let x = 0; x < cols; x++)
      cells.push([
        uuid(),
        {
          type: "Rectángulo",
          z: z + y * cols + x,
          x: view.x + w * (x - cols / 2),
          y: view.y + h * (y - rows / 2),
          w,
          h,
          size: 1,
          color: "#8b938e",
          // Blanco neutro: con el tema oscuro se pinta oscuro. La cabecera va en negrita.
          fill: "#ffffff",
          bold: y === 0,
          text: "",
          group,
        },
      ]);
  commit(cells);
  choose("Seleccionar");
  selection = cells.map(([k]) => k);
  draw();
}

// ——— Color y grosor ———
const swatchColors = [
  ["Tinta", "#1d211f"],
  ["Rojo", "#d9483b"],
  ["Ámbar", "#e5a33d"],
  ["Verde", "#2f9e6a"],
  ["Azul", "#2f7fd1"],
  ["Violeta", "#8a5cd6"],
];
for (const [name, value] of swatchColors) {
  const b = document.createElement("button");
  b.className = "swatch";
  b.title = name;
  b.setAttribute("role", "radio");
  b.setAttribute("aria-label", name);
  b.dataset.color = value;
  b.onclick = () => {
    $("color").value = value;
    $("color").dispatchEvent(new Event("input"));
    $("color").dispatchEvent(new Event("change"));
  };
  $("swatches").append(b);
}
function paintSwatches() {
  const current = $("color").value.toLowerCase();
  for (const b of $("swatches").children) {
    b.style.setProperty("--c", adapt(b.dataset.color));
    b.setAttribute("aria-checked", String(b.dataset.color === current));
  }
  document.documentElement.style.setProperty("--pen", adapt(current));
}
$("color").oninput = paintSwatches;
$("size").oninput = () =>
  document
    .querySelector(".size i")
    .style.setProperty("--dot", Math.max(3, Math.min(22, +$("size").value)) + "px");
$("size").oninput();

// ——— Sin interfaz: para dibujar con el tablero entero a la vista. ———
function setBare(on) {
  document.body.classList.toggle("bare", on);
  closePop();
  if (menu.open) menu.close();
  $("bare").setAttribute("aria-pressed", String(on));
  (on ? $("reveal") : $("bare")).focus({ preventScroll: true });
}
$("bare").onclick = () => setBare(true);
$("reveal").onclick = () => setBare(false);

// ——— Tema del tablero: como la app, claro u oscuro. ———
const lookIcons = {
  auto: [{ d: "M12 3a9 9 0 1 0 0 18Z", fill: "currentColor", stroke: "none" }, "M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18Z"],
  light: [
    "M12 8a4 4 0 1 1 0 8 4 4 0 0 1 0-8Z",
    "M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4",
  ],
  dark: ["M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5Z"],
};
$("look").onclick = () => {
  look = { auto: "light", light: "dark", dark: "auto" }[look];
  applyTheme();
  $("look").replaceChildren(svgIcon(lookIcons[look]));
  paintSwatches();
  // La app la recuerda para la próxima vez que se abra un tablero.
  window.ipc?.postMessage(JSON.stringify({ look }));
};
$("look").replaceChildren(svgIcon(lookIcons[look]));
$("grid").setAttribute("aria-pressed", String(grid));
$("grid").onclick = () => {
  grid = !grid;
  $("grid").setAttribute("aria-pressed", String(grid));
  draw();
};
menu.addEventListener("pointerdown", (e) => {
  if (e.target !== menu) return;
  const r = menu.getBoundingClientRect();
  if (
    e.clientX < r.left ||
    e.clientX > r.right ||
    e.clientY < r.top ||
    e.clientY > r.bottom
  )
    menu.close();
});
$("document").onclick = () => {
  page($("title").textContent);
  const summary = document.createElement("p");
  summary.textContent = $("status").textContent;
  panel.append(summary);
  btn("Encuadrar todo", () => $("fit").click());
  btn("Acercar", () => $("zoomIn").click());
  btn("Alejar", () => $("zoomOut").click());
  btn("Rehacer", () => $("redo").click());
  btn("Compartir y exportar", () => $("share").click());
  menu.dataset.anchor = "left";
};
$("color").onchange = () => patch(() => ({ color: $("color").value }));
$("size").onchange = () => patch(() => ({ size: +$("size").value }));
$("undo").onclick = () => reverse(historyStack, future);
$("redo").onclick = () => reverse(future, historyStack);
$("zoomIn").onclick = () => zoom(view.z * 1.25);
$("zoomOut").onclick = () => zoom(view.z / 1.25);
$("fit").onclick = () => {
  let b = bounds(list());
  view = { ...center(b), z: 1 };
  zoom(Math.min(innerWidth / b.w, (innerHeight - 220) / b.h));
};
$("file").onchange = (e) => {
  let f = e.target.files[0];
  if (!f) return;
  if (f.size > 20e6) return alert("Archivo demasiado grande");
  let reader = new FileReader();
  reader.onload = () =>
    create({
      type: "Archivo",
      data: reader.result,
      text: f.name,
      x: view.x - 120,
      y: view.y - 80,
      w: 240,
      h: 160,
      color: "#225544",
    });
  reader.readAsDataURL(f);
  e.target.value = "";
};
$("share").onclick = () => {
  page("Compartir y exportar");
  if (host && window.ipc)
    btn("Compartir en la red local", () => window.ipc.postMessage("share"));
  const info = document.createElement("p");
  info.textContent = host
    ? "Para invitar a otras personas, abre la pestaña del canvas en Yggdrasil y elige «Compartir en la red local»."
    : "El anfitrión administra el enlace en Yggdrasil.";
  if (!window.ipc) panel.append(info);
  for (const ext of ["PNG", "SVG", "PDF"])
    btn("Exportar " + ext, () => exportFile(ext));
  btn("Guardar copia editable", downloadBoard);
};
function downloadBoard() {
  save(
    new Blob([JSON.stringify({ version: 1, objects })], {
      type: "application/json",
    }),
    "canvas.ycanvas",
  );
}
$("options").onclick = () => {
  page("Canvas");
  if (rejected) {
    const note = document.createElement("p");
    note.textContent =
      "No se pudieron guardar los cambios. Elimina el último adjunto o descarga el archivo editable antes de descartar los cambios pendientes.";
    panel.append(note);
    btn("Descartar pendientes y recargar", () => {
      if (
        !rejected ||
        !confirm("¿Descartar todos los cambios pendientes de esta pestaña?")
      )
        return;
      ops.length = 0;
      location.reload();
    });
  }
  actions({
    "Mi nombre": () => {
      const value = prompt(
        "Nombre visible (deja en blanco para usar " + deviceName + ")",
        alias || deviceName,
      );
      if (value === null) return;
      alias = Array.from(value.trim()).slice(0, 36).join("");
      wakeSync();
    },
    [guides ? "Desactivar guías" : "Activar guías"]: () => {
      guides = !guides;
    },
    Cuadrícula: () => $("grid").click(),
    [stylus ? "Dibujar con dedo" : "Solo lápiz"]: () => (stylus = !stylus),
    Opacidad: () =>
      (opacity = Math.max(
        0.05,
        Math.min(
          1,
          Number(prompt("Opacidad de 1 a 100", opacity * 100)) / 100 || 1,
        ),
      )),
    Adhesivo: () => {
      page("Adhesivos");
      for (let text of [
        "🍃",
        "⭐",
        "🎯",
        "❤️",
        "✅",
        "📌",
        "💡",
        "👀",
        "👏",
        "🔥",
      ])
        btn(text, () =>
          create({
            type: "Texto",
            text,
            x: view.x - 45,
            y: view.y - 45,
            w: 90,
            h: 90,
            fontSize: 64,
            color: "#333",
          }),
        );
    },
    Enlace: () => {
      let url = String(prompt("Dirección web (https://…)") || "").trim();
      if (!url) return;
      if (!web(url)) url = "https://" + url;
      create({
        type: "Rectángulo",
        url,
        text: url.replace(/^https?:\/\//i, "").replace(/\/$/, ""),
        x: view.x - 160,
        y: view.y - 36,
        w: 320,
        h: 72,
        size: 1,
      });
    },
    "Captura o escaneo": () => {
      let camera = document.createElement("input");
      camera.type = "file";
      camera.accept = "image/*";
      camera.capture = "environment";
      camera.onchange = $("file").onchange;
      camera.click();
    },
    "Editar selección": edit,
    "Guardar escena": () => {
      let text = prompt("Nombre de la escena");
      if (text) create({ type: "Escena", text, view: { ...view } });
    },
    "Archivo editable": downloadBoard,
  });
  if (!host)
    btn(
      follow ? "Dejar de seguir" : "Seguir al anfitrión",
      () => (follow = !follow),
    );
  for (let ext of ["PNG", "SVG", "PDF"]) btn(ext, () => exportFile(ext));
  const scenes = Object.entries(objects)
    .filter(([, v]) => scene(v))
    .sort((a, b) => a[1].z - b[1].z);
  if (scenes.length)
    btn("Ordenar escenas", () => {
      page("Escenas");
      scenes.forEach(([k, o], i) => {
        let label = document.createElement("h3");
        label.textContent = o.text;
        panel.append(label);
        if (i)
          btn("↑ Subir", () => {
            const [previous, before] = scenes[i - 1];
            commit([
              [previous, { z: o.z }],
              [k, { z: before.z }],
            ]);
          });
        btn("Eliminar", () => commit([[k, null]]));
      });
    });
  for (let [, o] of scenes)
    btn("▣ " + o.text, () => {
      follow = false;
      view = { ...o.view };
      draw();
    });
};
function save(data, filename) {
  let a = document.createElement("a");
  a.download = filename;
  a.href = typeof data === "string" ? data : URL.createObjectURL(data);
  if (a.href.startsWith("blob:")) a.click();
  if (a.href.startsWith("blob:"))
    setTimeout(() => URL.revokeObjectURL(a.href), 30000);
}
window.addEventListener("keydown", (e) => {
  if (!pop.hidden && e.key === "Escape") {
    e.preventDefault();
    return closePop(true);
  }
  if ((e.ctrlKey || e.metaKey) && (e.key === "." || e.code === "Period")) {
    e.preventDefault();
    return setBare(!document.body.classList.contains("bare"));
  }
  if (menu.open || e.target.matches("input,textarea,select")) return;
  if (e.key === "Escape" && document.body.classList.contains("bare")) {
    e.preventDefault();
    return setBare(false);
  }
  // Una letra elige herramienta, como en otros editores de dibujo.
  const quick = {
    v: "Seleccionar",
    h: "Mano",
    p: "Pluma",
    e: "Borrar",
    t: "Texto",
    n: "Nota",
    r: "Rectángulo",
    o: "Óvalo",
    l: "Línea",
    a: "Flecha",
  }[e.key];
  if (quick && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey) {
    e.preventDefault();
    return choose(quick);
  }
  if (!e.ctrlKey && !e.metaKey && (e.key === "+" || e.key === "=")) return $("zoomIn").click();
  if (!e.ctrlKey && !e.metaKey && e.key === "-") return $("zoomOut").click();
  if (!e.ctrlKey && !e.metaKey && e.shiftKey && e.key === "!") return $("fit").click();
  if (e.key === "Delete" || e.key === "Backspace") {
    e.preventDefault();
    commit(selected().map((k) => [k, null]));
  }
  if (e.key === "Escape") choose("Seleccionar");
  if (!e.ctrlKey && !e.metaKey) return;
  if (e.key.toLowerCase() === "z") {
    e.preventDefault();
    $(e.shiftKey ? "redo" : "undo").click();
  }
  if (e.key === "a") {
    e.preventDefault();
    choose("Seleccionar");
    selection = list();
    draw();
  }
  if (e.key === "c") clipboard = selected().map((k) => objects[k]);
  if (e.key === "v") duplicate(clipboard);
});
window.onresize = () => {
  closePop();
  draw();
};
applyTheme();
paintSwatches();
choose("Pluma");
sync();
function exportFile(ext) {
  // Lo exportado sale con los colores guardados, sobre blanco, sea cual sea el tema.
  const dark = paper.dark;
  paper.dark = false;
  try {
    exportBoard(ext);
  } finally {
    paper.dark = dark;
  }
}
function exportBoard(ext) {
  const b = bounds(list()),
    s = Math.min(2, 4096 / Math.max(b.w, b.h)),
    out = document.createElement("canvas");
  const w = (out.width = Math.max(1, Math.ceil(s * b.w))),
    h = (out.height = Math.max(1, Math.ceil(s * b.h))),
    g = out.getContext("2d");
  try {
    g.fillStyle = "#ffffff";
    g.fillRect(0, 0, w, h);
    g.scale(s, s);
    g.translate(-b.x, -b.y);
    for (let k of list()) {
      let o = objects[k];
      if (o.data && image(o) && !image(o).naturalWidth)
        throw Error("Espera a que se carguen las imágenes");
      render(g, o);
    }
    if (ext === "PNG")
      out.toBlob((blob) =>
        blob ? save(blob, "canvas.png") : alert("Error al exportar"),
      );
    if (ext === "SVG")
      save(new Blob([vectorSvg(b)], { type: "image/svg+xml" }), "canvas.svg");
    if (ext === "PDF") {
      const jpg = atob(out.toDataURL("image/jpeg", 0.98).split(",")[1]);
      let pdf = "%PDF-1.4\n",
        positions = [];
      function obj(v) {
        positions.push(pdf.length);
        pdf += positions.length + " 0 obj\n" + v + "\nendobj\n";
      }
      obj("<< /Type /Catalog /Pages 2 0 R >>");
      obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
      obj(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 " +
          w +
          " " +
          h +
          "] /Resources << /XObject << /I 4 0 R >> >> /Contents 5 0 R >>",
      );
      obj(
        "<< /Type /XObject /Subtype /Image /Width " +
          w +
          " /Height " +
          h +
          " /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length " +
          jpg.length +
          " >>\nstream\n" +
          jpg +
          "\nendstream",
      );
      let body = "q " + w + " 0 0 " + h + " 0 0 cm /I Do Q";
      obj("<< /Length " + body.length + " >>\nstream\n" + body + "\nendstream");
      let xref = pdf.length;
      pdf +=
        "xref\n0 6\n0000000000 65535 f \n" +
        positions
          .map((v) => String(v).padStart(10, "0") + " 00000 n \n")
          .join("") +
        "trailer\n<< /Root 1 0 R /Size 6 >>\nstartxref\n" +
        xref +
        "\n%%EOF";
      save(
        new Blob([Uint8Array.from(pdf, (ch) => ch.charCodeAt(0))], {
          type: "application/pdf",
        }),
        "canvas.pdf",
      );
    }
  } catch (e) {
    alert("No se pudo exportar. " + e.message);
  }
}
