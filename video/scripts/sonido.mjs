// Música y efectos sintetizados, sin muestras ajenas. Escribe public/sonido.wav (48 kHz, estéreo, 20 s).
import {writeFileSync} from 'node:fs';
const SR = 48000, N = SR * 20, L = new Float64Array(N), R = new Float64Array(N);
let s = 7; const rnd = () => ((s = (s * 16807) % 2147483647) / 2147483647) * 2 - 1;
const at = (f) => Math.round((f / 60) * SR);
const hz = (m) => 440 * 2 ** ((m - 69) / 12);
const add = (f, dur, g, pan, fn) => {const a = at(f), n = Math.round(dur * SR); for (let i = 0; i < n && a + i < N; i++) {const v = fn(i / SR, i / n) * g; L[a + i] += v * Math.min(1, 1 - pan); R[a + i] += v * Math.min(1, 1 + pan);}};
const nota = (f, m, g = 0.1, d = 0.9, pan = 0) => add(f, d, g, pan, (t) => {const w = 2 * Math.PI * hz(m) * t; return (Math.sin(w) + 0.35 * Math.sin(2 * w) * Math.exp(-t * 6) + 0.12 * Math.sin(3 * w) * Math.exp(-t * 10)) * Math.exp(-t * 4.5) * Math.min(1, t * 250);});
const ruido = (f, d, g, a, b, pan = 0, env = (x) => Math.sin(Math.PI * x)) => {let y = 0, z = 0; add(f, d, g, pan, (_t, x) => {const k = 1 - Math.exp((-2 * Math.PI * (a + (b - a) * x)) / SR); y += k * (rnd() - y); z += k * (y - z); return z * env(x) * 4;});};
const clic = (f, g = 0.2) => {ruido(f, 0.02, g, 5000, 2500, 0, (x) => (1 - x) ** 3); ruido(f + 4, 0.016, g * 0.5, 7000, 4000, 0, (x) => (1 - x) ** 3);};
const bombo = (f, g = 0.4) => add(f, 0.35, g, 0, (t) => Math.sin(2 * Math.PI * (46 * t + 5.5 * (1 - Math.exp(-t * 32)))) * Math.exp(-t * 10) * Math.min(1, t * 900));
const colchon = (f, ms, d, g) => ms.forEach((m, i) => add(f, d, g, (i - 1) * 0.35, (t, x) => {const w = 2 * Math.PI * hz(m); return (Math.sin(w * t) + 0.6 * Math.sin(w * 1.004 * t) + 0.2 * Math.sin(2 * w * t)) * Math.min(1, x * 6, (1 - x) * 5);}));

// Problema: tono grave y tenso.
colchon(0, [38, 45, 53], 6.2, 0.035);
[0, 30, 60, 90].forEach((f) => nota(f, 62, 0.05, 1.2));
ruido(27, 0.42, 0.34, 1500, 6500, 0, (x) => (1 - x) ** 1.4 * (0.6 + 0.4 * Math.sin(x * 95))); // papel
ruido(104, 0.4, 0.12, 400, 2500, 0.3);
for (let i = 0; i < 5; i++) nota(164 + i * 3, 65 - i * 2, 0.045, 0.3);
nota(176, 50, 0.13, 0.7); nota(182, 49, 0.13, 0.8); // sin conexión
ruido(226, 0.35, 0.12, 2500, 400, -0.3);
for (let i = 0; i < 14; i++) clic(254 + i * (4 - i * 0.12), 0.1);
for (let i = 0; i < 4; i++) {bombo(296 + i * 6, 0.16); clic(296 + i * 6, 0.1);}
ruido(364, 0.44, 0.3, 200, 5000, 0, (x) => x ** 2.5);
// Unión, en el fotograma 390: a partir de aquí 120 pulsos por minuto, un pulso cada 30.
bombo(390, 0.75); ruido(390, 0.7, 0.2, 6000, 500, 0, (x) => (1 - x) ** 3);
[50, 57, 62, 66, 69, 74].forEach((m, i) => nota(390 + i, m, 0.09, 2, (i - 2.5) / 6));
const AC = [[50, 62, 66, 69], [47, 62, 66, 71], [43, 62, 67, 71], [45, 61, 64, 69]];
for (let c = 0; c < 6; c++) {
  const f = 390 + c * 120, a = AC[c % 4];
  colchon(f, a.slice(1).map((m) => m - 12), 2.1, 0.02);
  if (f >= 1020) break;
  for (let b = 0; b < 4 && f + b * 30 < 1020; b++) {
    bombo(f + b * 30, 0.3); nota(f + b * 30, a[0] - (b % 2 ? 0 : 12), 0.11, 0.5);
    ruido(f + b * 30 + 15, 0.05, 0.07, 9000, 7000, 0.2, (x) => (1 - x) ** 2);
    if (b % 2) ruido(f + b * 30, 0.14, 0.1, 5000, 2500, -0.1, (x) => (1 - x) ** 3);
  }
  for (let e = 0; e < 8 && f + e * 15 < 1020; e++) nota(f + e * 15, a[1 + [0, 1, 2, 1, 2, 1, 0, 2][e]] + (e % 4 === 2 ? 12 : 0), 0.05, 0.6, e % 2 ? 0.4 : -0.4);
}
// Efectos de cada escena.
[482, 487, 492].forEach((f) => clic(f, 0.1)); clic(520, 0.24); nota(548, 81, 0.07, 0.8); nota(552, 86, 0.06, 0.8);
clic(626, 0.2); bombo(656, 0.3); clic(656, 0.16);
[708, 724, 738, 742].forEach((f, i) => ruido(f, 0.2, 0.09, 3000, 4500, i * 0.15 - 0.2)); ruido(756, 0.37, 0.13, 2500, 4500, 0.3);
[830, 838, 846, 854].forEach((f, i) => nota(f, [69, 74, 78, 81][i], 0.05, 0.5));
clic(898, 0.24); for (let i = 0; i < 6; i++) nota(902 + i * 2, 86 - i * 3, 0.04, 0.25);
for (let i = 0; i < 9; i++) nota(932 + i * 2, [62, 64, 66, 69, 71, 74, 76, 78, 81][i], 0.05, 0.4, i / 9 - 0.45);
ruido(1004, 0.45, 0.13, 500, 5000);
for (let i = 0; i < 9; i++) nota(1030 + i * 2, [74, 78, 81, 83, 86, 90, 93, 95, 98][i], 0.028, 0.7, i / 9 - 0.45);
bombo(1050, 0.45); [38, 50, 57, 62, 66, 69, 74].forEach((m, i) => add(1050 + i * 1.5, 2.45, 0.075, (i - 3) / 8, (t, x) => {const w = 2 * Math.PI * hz(m) * t; return (Math.sin(w) + 0.25 * Math.sin(2 * w)) * Math.exp(-t * 1.1) * Math.min(1, t * 90, (1 - x) * 5);}));

let pico = 0; const suave = (v) => Math.tanh(v * 1.15);
for (let i = 0; i < N; i++) {L[i] = suave(L[i]); R[i] = suave(R[i]); pico = Math.max(pico, Math.abs(L[i]), Math.abs(R[i]));}
const b = Buffer.alloc(44 + N * 4), g = 0.84 / pico;
b.write('RIFF', 0); b.writeUInt32LE(36 + N * 4, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(2, 22); b.writeUInt32LE(SR, 24); b.writeUInt32LE(SR * 4, 28); b.writeUInt16LE(4, 32); b.writeUInt16LE(16, 34); b.write('data', 36); b.writeUInt32LE(N * 4, 40);
for (let i = 0; i < N; i++) {const fin = Math.min(1, (N - i) / (SR * 0.25)); b.writeInt16LE(Math.round(L[i] * g * fin * 32767), 44 + i * 4); b.writeInt16LE(Math.round(R[i] * g * fin * 32767), 46 + i * 4);}
writeFileSync(new URL('../public/sonido.wav', import.meta.url), b);
const rms = []; for (let q = 0; q < 20; q++) {let t = 0; for (let i = q * SR; i < (q + 1) * SR; i++) t += (L[i] * g) ** 2; rms.push((10 * Math.log10(t / SR)).toFixed(0));}
console.log('pico previo', pico.toFixed(2), '· dB por segundo', rms.join(' '));
