// Música y efectos del vídeo de presentación, sintetizados aquí, sin muestras ajenas. Escribe public/showcase.wav (48 kHz, estéreo).
// 120 pulsos por minuto: un pulso cada 30 fotogramas. Los tiempos salen de src/showcase/config.ts.
import {writeFileSync} from 'node:fs';
import {LENGTH, SCENES, SHEET, VIEWS} from '../src/showcase/config.ts';
const SR = 48000, N = Math.round((LENGTH / 60) * SR);
const bus = () => [new Float32Array(N), new Float32Array(N)];
const drums = bus(), music = bus(), effects = bus(), wet = bus();
const at = (f) => Math.round((f / 60) * SR);
const hz = (m) => 440 * 2 ** ((m - 69) / 12);
let seed = 11; const noise = () => ((seed = (seed * 16807) % 2147483647) / 2147483647) * 2 - 1;
/** Suma `fn(segundos, avance)` a una pista desde el fotograma `f`; `send` es lo que va a la reverberación. */
const put = (to, f, dur, gain, pan, send, fn) => {
  const a = at(f), n = Math.round(dur * SR), l = gain * Math.cos(((pan + 1) * Math.PI) / 4) * 1.414, r = gain * Math.sin(((pan + 1) * Math.PI) / 4) * 1.414;
  for (let i = Math.max(0, -a); i < n && a + i < N; i++) {const v = fn(i / SR, i / n); to[0][a + i] += v * l; to[1][a + i] += v * r; if (send) {wet[0][a + i] += v * l * send; wet[1][a + i] += v * r * send;}}
};
const lowpass = () => {let y = 0, z = 0; return (x, cut) => {const k = 1 - Math.exp((-6.283 * cut) / SR); y += k * (x - y); z += k * (y - z); return z;};};
const TAU = 2 * Math.PI;

// Instrumentos.
const kick = (f, g = 0.62) => put(drums, f, 0.42, g, 0, 0, (t) => Math.sin(TAU * (47 * t + 6.2 * (1 - Math.exp(-t * 34)))) * Math.exp(-t * 8.5) * Math.min(1, t * 1500) + Math.exp(-t * 700) * 0.25);
const hiss = (to, f, dur, g, from, till, pan = 0, send = 0, env = (x) => Math.sin(Math.PI * x)) => {const lp = lowpass(), hp = lowpass(); put(to, f, dur, g, pan, send, (_t, x) => {const cut = from * (till / from) ** x, v = lp(noise(), cut); return (v - hp(v, cut * 0.35)) * env(x) * 3.2;});};
const hat = (f, g = 0.05, pan = 0.25, dur = 0.05) => hiss(drums, f, dur, g * 2.1, 14000, 10000, pan, 0, (x) => (1 - x) ** 2.4);
const clap = (f, g = 0.17) => {for (const d of [0, 0.7, 1.3]) hiss(drums, f + d, 0.03, g * 0.7, 3600, 2600, d - 0.6, 0.3, (x) => (1 - x) ** 2); hiss(drums, f + 1.8, 0.2, g * 1.5, 4800, 1900, 0, 0.4, (x) => (1 - x) ** 3);};
const sub = (f, m, dur, g = 0.3) => put(music, f, dur, g * 0.42, 0, 0, (t, x) => {const w = TAU * hz(m) * t; return (Math.sin(w) + 0.55 * Math.sin(2 * w) + 0.28 * Math.sin(3 * w) + 0.12 * Math.sin(5 * w)) * Math.min(1, t * 120, (1 - x) * 14);});
/** Colchón de sierras desafinadas; `open` abre el filtro. */
const pad = (f, notes, dur, g, open, fade = 0.12) => notes.forEach((m, n) => [-1, 1].forEach((side) => {
  const lp = lowpass(), ph = [0.1, 0.43, 0.77].map((v) => (v + n * 0.21 + side * 0.13 + 1) % 1), de = [-0.09, 0.02, 0.11].map((d) => hz(m + d * side) / SR);
  put(music, f, dur, g * 2.1, side * 0.9, 0.35, (_t, x) => {let v = 0; for (let i = 0; i < 3; i++) {ph[i] = (ph[i] + de[i]) % 1; v += ph[i] * 2 - 1;} return lp(v / 3, open * 1.6 * (0.7 + 0.5 * Math.sin(Math.PI * x))) * Math.min(1, x / fade, (1 - x) / fade);});
}));
/** Punteo brillante de FM. */
const pluck = (f, m, g = 0.1, pan = 0, dur = 0.7, bright = 2.2) => put(music, f, dur, g * 1.75, pan * 1.5, 0.5, (t, x) => {const w = TAU * hz(m) * t; return Math.sin(w + bright * Math.exp(-t * 14) * Math.sin(2 * w)) * Math.exp(-t * 6) * Math.min(1, t * 700, (1 - x) * 12);});
const bell = (f, m, g = 0.05, pan = 0, dur = 1.6, to = effects) => put(to, f, dur, g * 1.6, pan, 0.8, (t, x) => {const w = TAU * hz(m) * t; return (Math.sin(w) + 0.4 * Math.sin(2.756 * w) * Math.exp(-t * 7) + 0.2 * Math.sin(5.4 * w) * Math.exp(-t * 14)) * Math.exp(-t * 3.4) * Math.min(1, t * 900, (1 - x) * 8);});

// Efectos.
const click = (f, g = 0.2) => {hiss(effects, f, 0.018, g * 1.5, 6500, 3000, 0, 0.08, (x) => (1 - x) ** 3); hiss(effects, f + 4.5, 0.014, g * 0.8, 8500, 5000, 0, 0.05, (x) => (1 - x) ** 3);};
const key = (f, g = 0.05) => hiss(effects, f, 0.014, g * (1 + 0.3 * noise()), 5200, 3200, 0.2 * noise(), 0.05, (x) => (1 - x) ** 3);
const keys = (f, n, step, g) => {for (let i = 0; i < n; i++) key(f + i * step, g);};
const whoosh = (f, dur = 0.55, g = 0.2, pan = 0) => {hiss(effects, f - dur * 24, dur, g, 350, 5200, pan, 0.3, (x) => x ** 1.8 * (1 - x) ** 0.7 * 2.4);};
const rise = (f, frames, g) => hiss(effects, f - frames, frames / 60, g, 260, 9000, 0, 0.35, (x) => x ** 2.6);
const boom = (f, g = 0.5) => {put(effects, f, 1.5, g, 0, 0.12, (t) => Math.sin(TAU * (36 * t + 5 * (1 - Math.exp(-t * 16)))) * Math.exp(-t * 3) * Math.min(1, t * 700)); hiss(effects, f, 1.3, g * 0.22, 9000, 700, 0, 0.5, (x) => (1 - x) ** 3);};
const thud = (f, g = 0.22) => put(effects, f, 0.22, g, 0, 0.2, (t) => Math.sin(TAU * (88 * t + 2.2 * (1 - Math.exp(-t * 40)))) * Math.exp(-t * 20) * Math.min(1, t * 900));

// Armonía: si menor, sol, re, la. Un acorde por compás, empezando de nuevo en cada escena.
const CHORDS = [[47, [59, 62, 66, 69]], [43, [59, 62, 67, 71]], [50, [57, 62, 66, 69]], [45, [57, 61, 64, 69]]];
const ARP = [0, 2, 1, 3, 2, 1, 3, 2];
/** Una sección: `level` 0 sin batería, 1 bombo suave, 2 con palmas, 3 completa. */
const section = (from, to, {level, open, arp = 0.075, bass = 0.26, first = 0}) => {
  for (let c = 0, f = from; f < to; c++, f += 120) {
    const [root, notes] = CHORDS[(c + first) % 4], len = Math.min(120, to - f);
    pad(f, notes, len / 60 + 0.12, 0.05, open);
    if (level >= 3) pad(f, notes.slice(1).map((m) => m + 12), len / 60 + 0.1, 0.018, open * 1.7);
    for (let q = 0; q * 15 < len; q++) {
      const g = f + q * 15, beat = q % 2 === 0;
      if (arp) pluck(g, notes[ARP[q % 8]] + (q % 4 === 3 ? 12 : 0), arp * (beat ? 1 : 0.8), q % 2 ? 0.45 : -0.45);
      if (arp && level >= 3 && q % 4 === 1) pluck(g + 7.5, notes[ARP[(q + 3) % 8]] + 12, arp * 0.5, 0.65);
      if (level === 0) {if (q === 0) sub(g, root - 12, len / 60, bass * 0.6);} else if (!beat || level < 2) sub(g, root - (level < 2 || q % 8 < 5 ? 12 : 0), 0.23, bass);
      if (level >= 1 && beat) kick(g, level === 1 ? 0.42 : 0.62);
      if (level >= 2 && q % 4 === 2) clap(g);
      if (level >= 2 && !beat) hat(g, 0.075, 0.2, 0.09);
      if (level >= 3) {hat(g + 7.5, 0.032, -0.3); hat(g, 0.03, 0.4);}
    }
  }
};
const s = Object.fromEntries(Object.entries(SCENES).map(([k, [f]]) => [k, f]));
const ram = s.features + VIEWS.ram, more = s.features + VIEWS.more, END = LENGTH;
section(0, s.brand, {level: 0, open: 520, arp: 0});
[[24, 66], [54, 69], [84, 62], [114, 71], [144, 66], [174, 69], [204, 74]].forEach(([f, m], i) => pluck(f, m, 0.07, i % 2 ? 0.4 : -0.4, 1.1, 1.2));
section(s.brand, s.sheet, {level: 0, open: 1100, arp: 0.055, first: 2});
section(s.sheet, s.kanban, {level: 1, open: 1500, arp: 0.07});
section(s.kanban, s.board, {level: 2, open: 2000});
section(s.board, s.agent, {level: 0, open: 1500, arp: 0.085, first: 2, bass: 0.34});
section(s.agent, s.features, {level: 1, open: 1300, arp: 0.06});
section(s.features, ram, {level: 3, open: 2900, arp: 0.085, bass: 0.3});
section(ram, s.files, {level: 0, open: 1500, arp: 0.05, first: 2, bass: 0.36});
section(s.files, s.closing, {level: 2, open: 2100, first: 0});
// Cierre: acorde largo de re.
sub(s.closing, 38, 4.6, 0.19); pad(s.closing, [57, 62, 66, 69, 74], 4.95, 0.042, 1900, 0.04);
[62, 66, 69, 74, 78, 81, 86].forEach((m, i) => pluck(s.closing + i * 7.5, m, 0.1, i / 4 - 0.75, 1.8));
[86, 90, 93].forEach((m, i) => bell(s.closing + 90 + i * 15, m, 0.03, i / 2 - 0.5, 2.2));

// Golpes y subidas en los cambios de sección.
[[s.brand, 0.3], [s.kanban, 0.35], [s.agent, 0.25], [s.features, 0.6], [ram, 0.65], [s.closing, 0.45]].forEach(([f, g]) => boom(f, g));
rise(s.sheet, 60, 0.12); rise(s.kanban, 60, 0.13); rise(s.features, 75, 0.22); rise(ram, 60, 0.2); rise(s.closing, 34, 0.24);
for (let i = 0; i < 8; i++) clap(s.features - 60 + i * 7.5, 0.04 + i * 0.013);

// Efectos de cada escena.
[20, 24, 36, 44, 56, 66].forEach((f, i) => bell(f, [78, 74, 81, 76, 83, 79][i], 0.022, i % 2 ? 0.5 : -0.5, 0.8));
whoosh(180, 0.7, 0.16); whoosh(s.brand - 6, 0.5, 0.24, -0.2); whoosh(s.brand + 58, 0.5, 0.22, -0.2);
for (let i = 0; i < 9; i++) bell(s.brand + 62 + i * 3, [74, 78, 81, 83, 86, 90, 93, 95, 98][i], 0.026, i / 4.5 - 1, 1);
whoosh(s.sheet + SHEET.whip + 8, 0.5, 0.22, -0.2); click(s.sheet + SHEET.click, 0.26); whoosh(s.sheet + SHEET.open + 26, 0.9, 0.2);
keys(s.sheet + SHEET.typing, 16, 2.5, 0.07); [0, 16].forEach((d, i) => bell(s.sheet + SHEET.check + d, 81 + i * 5, 0.045, 0.2, 0.9));
[52, 60, 68, 76].forEach((d, i) => {whoosh(s.kanban + d + 16, 0.4, 0.1, i / 2 - 0.7); thud(s.kanban + d + 38, 0.13);});
click(s.kanban + 214, 0.18); thud(s.kanban + 262, 0.24); bell(s.kanban + 264, 86, 0.04, -0.3); whoosh(s.board - 20, 0.8, 0.2);
[84, 132, 176].forEach((d, i) => {thud(s.board + d, 0.16); bell(s.board + d, [78, 81, 86][i], 0.035, i * 0.4 - 0.4);});
hiss(effects, s.board + 192, 0.5, 0.09, 2600, 4200, 0.4, 0.1, (x) => 0.5 + 0.5 * Math.sin(x * 40)); whoosh(s.board + 236, 0.8, 0.14);
[0, 1, 2, 3, 4, 5].forEach((i) => bell(s.board + 306 + i * 7, 93 - i * 3, 0.028, 0.6 - i * 0.12, 0.8));
[58, 71, 84, 97].forEach((d, i) => bell(s.agent + d, [74, 78, 81, 86][i], 0.045, i * 0.25 - 0.4, 1)); click(s.agent + 248, 0.26);
[0, 1, 2, 3].forEach((i) => pluck(s.agent + 254 + i * 3, 86 - i * 4, 0.06, 0.2, 0.5)); whoosh(s.agent + 384, 0.7, 0.2);
const v = Object.fromEntries(Object.entries(VIEWS).map(([k, f]) => [k, s.features + f]));
keys(v.blocks + 72, 3, 7, 0.1); click(v.blocks + 104, 0.16); keys(v.blocks + 112, 16, 2.4, 0.07);
[v.data, v.links, v.layout, v.more].forEach((f, i) => whoosh(f + 2, 0.5, 0.3, i % 2 ? 0.25 : -0.25));
[26, 33, 40, 47].forEach((d, i) => bell(v.data + d + 8, [74, 81, 69, 78][i], 0.034, i * 0.25 + 0.05, 0.7)); [44, 56, 80, 86].forEach((d, i) => thud(v.data + d + 6, 0.1 + i * 0.01)); keys(v.data + 34, 22, 2, 0.035);
bell(v.data + 100, 90, 0.045, 0.5, 1.4);
[24, 34, 44].forEach((d, i) => {thud(v.links + d + 18, 0.13); bell(v.links + d + 18, [74, 78, 81][i], 0.03, i * 0.4 - 0.2, 0.7);}); [106, 122].forEach((d, i) => bell(v.links + d, [86, 90][i], 0.05, 0.4, 1.2));
click(v.layout + 54, 0.26); whoosh(v.layout + 72, 0.5, 0.14); whoosh(v.layout + 122, 0.7, 0.12); click(v.layout + 150, 0.24); bell(v.layout + 155, 83, 0.035, -0.4, 0.8);
for (let i = 0; i < 12; i++) hiss(effects, more + 8 + i * 3, 0.02, 0.06, 5000, 7000, i / 6 - 1, 0.2, (x) => (1 - x) ** 2);
for (let i = 0; i < 16; i++) bell(ram + 2 + i * 2, [62, 64, 66, 69, 71, 74, 76, 78, 81, 83, 86, 88, 90, 93, 95, 98][i], 0.014, i / 8 - 1, 0.35); bell(ram + 36, 86, 0.06, 0, 2); bell(ram + 36, 93, 0.035, 0.3, 2);
whoosh(v.end - 14, 0.5, 0.16);
[134, 143, 152].forEach((d) => {thud(s.files + d + 24, 0.2);}); thud(s.files + 182, 0.4); whoosh(s.closing - 6, 0.8, 0.26);
for (let i = 0; i < 9; i++) bell(s.closing + 4 + i * 3, [74, 78, 81, 83, 86, 90, 93, 95, 98][i], 0.024, i / 4.5 - 1, 1.2);

// La música se agacha con cada bombo.
const duck = new Float32Array(N).fill(1);
const pump = (from, to, depth) => {for (let f = from; f < to; f += 30) for (let i = 0, a = at(f); i < SR * 0.4 && a + i < N; i++) duck[a + i] = Math.min(duck[a + i], 1 - depth * Math.exp(-i / SR / 0.11) * Math.min(1, i / 200));};
pump(s.sheet, s.board, 0.35); pump(s.agent, s.features, 0.3); pump(s.features, ram, 0.55); pump(s.files, s.closing, 0.45);

// Reverberación: cuatro peines y dos difusores por lado.
const reverb = (x, off) => {
  const out = new Float32Array(N);
  for (const d of [1687, 1931, 2293, 2689]) {const size = Math.round((d + off) * 1.35), b = new Float32Array(size); let k = 0, low = 0; for (let i = 0; i < N; i++) {const y = b[k]; low += 0.42 * (y - low); b[k] = x[i] + low * 0.83; out[i] += y * 0.25; if (++k === size) k = 0;}}
  for (const d of [347, 113]) {const size = d + (off >> 2), b = new Float32Array(size); let k = 0; for (let i = 0; i < N; i++) {const y = b[k], w = out[i] + y * 0.5; b[k] = w; out[i] = y - 0.5 * w; if (++k === size) k = 0;}}
  return out;
};
const room = [reverb(wet[0], 0), reverb(wet[1], 61)];
const mix = [0, 1].map((c) => {const o = new Float32Array(N); let dc = 0; for (let i = 0; i < N; i++) {const m = drums[c][i] + music[c][i] * duck[i] * 1.15 + effects[c][i] * 0.9 + room[c][i] * 0.7 * (0.5 + 0.5 * duck[i]); dc += 0.0022 * (m - dc); o[i] = m - dc;} return o;});

// Sonoridad integrada según BS.1770, para dejarla en −14 LUFS.
const biquad = (x, b, a) => {const y = new Float32Array(N); let x1 = 0, x2 = 0, y1 = 0, y2 = 0; for (let i = 0; i < N; i++) {const v = b[0] * x[i] + b[1] * x1 + b[2] * x2 - a[0] * y1 - a[1] * y2; x2 = x1; x1 = x[i]; y2 = y1; y1 = v; y[i] = v;} return y;};
const loudness = (ch) => {
  const k = ch.map((x) => biquad(biquad(x, [1.53512485958697, -2.69169618940638, 1.19839281085285], [-1.69065929318241, 0.73248077421585]), [1, -2, 1], [-1.99004745483398, 0.99007225036621]));
  const blocks = []; for (let a = 0; a + SR * 0.4 <= N; a += SR * 0.1) {let e = 0; for (const x of k) for (let i = a; i < a + SR * 0.4; i++) e += x[i] ** 2; blocks.push(e / (SR * 0.4));}
  const db = (e) => -0.691 + 10 * Math.log10(e), mean = (b) => b.reduce((p, q) => p + q, 0) / b.length;
  const loud = blocks.filter((e) => db(e) > -70), gate = db(mean(loud)) - 10;
  return db(mean(loud.filter((e) => db(e) > gate)));
};
const CEIL = 0.84;
const limit = (gain) => { // Limitador con 4 ms de anticipación.
  const look = 192, g = new Float32Array(N); let env = 1;
  for (let i = N - 1; i >= 0; i--) {const pk = Math.max(Math.abs(mix[0][i]), Math.abs(mix[1][i])) * gain, need = pk > CEIL ? CEIL / pk : 1; env = Math.min(need, env + (1 - env) / look); g[i] = env;}
  env = 1; for (let i = 0; i < N; i++) {env = Math.min(g[i], env + (1 - env) / (SR * 0.09)); g[i] = env;}
  return mix.map((x) => x.map((s, i) => s * gain * g[i] * Math.min(1, i / 400, (N - i) / (SR * 0.6))));
};
let gain = 10 ** ((-14 - loudness(mix)) / 20), out = limit(gain);
for (let i = 0; i < 4; i++) {gain *= 10 ** ((-14 - loudness(out)) / 20); out = limit(gain);}

const b = Buffer.alloc(44 + N * 4);
b.write('RIFF', 0); b.writeUInt32LE(36 + N * 4, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(2, 22); b.writeUInt32LE(SR, 24); b.writeUInt32LE(SR * 4, 28); b.writeUInt16LE(4, 32); b.writeUInt16LE(16, 34); b.write('data', 36); b.writeUInt32LE(N * 4, 40);
let peak = 0; for (let i = 0; i < N; i++) for (let c = 0; c < 2; c++) {peak = Math.max(peak, Math.abs(out[c][i])); b.writeInt16LE(Math.round(out[c][i] * 32767), 44 + i * 4 + c * 2);}
writeFileSync(new URL('../public/showcase.wav', import.meta.url), b);
const rms = (x, a, z) => {let e = 0; for (let i = a; i < z; i++) e += x[i] ** 2; return 10 * Math.log10(e / (z - a) + 1e-12);};
console.log(`${(N / SR).toFixed(2)} s · ${loudness(out).toFixed(1)} LUFS · pico ${(20 * Math.log10(peak)).toFixed(1)} dBFS`);
const marks = [...Object.values(s), END].sort((p, q) => p - q);
for (let i = 0; i + 1 < marks.length; i++) {const [a, z] = [at(marks[i]), at(marks[i + 1])], part = (t) => rms(t[0], a, z).toFixed(0); console.log(marks[i], 'total', rms(out[0], a, z).toFixed(1), '· batería', part(drums), 'música', part(music), 'efectos', part(effects), 'sala', part(room));}
