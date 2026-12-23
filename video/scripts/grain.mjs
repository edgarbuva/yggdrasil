// Grano fijo de los fondos del vídeo de 45 s: public/grain.png. Como imagen cuesta mucho menos que un filtro por fotograma.
import {writeFileSync} from 'node:fs';
import {crc32, deflateSync} from 'node:zlib';
const N = 256, raw = Buffer.alloc((N * 2 + 1) * N);
let s = 11; const rnd = () => (s = (s * 16807) % 2147483647) / 2147483647;
for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {const i = y * (N * 2 + 1) + 1 + x * 2; raw[i] = rnd() < 0.5 ? 0 : 255; raw[i + 1] = Math.floor(rnd() * 12);}
const chunk = (type, data) => {const b = Buffer.concat([Buffer.from(type), data]), n = Buffer.alloc(4), c = Buffer.alloc(4); n.writeUInt32BE(data.length); c.writeUInt32BE(crc32(b)); return Buffer.concat([n, b, c]);};
const head = Buffer.alloc(13); head.writeUInt32BE(N, 0); head.writeUInt32BE(N, 4); head.set([8, 4, 0, 0, 0], 8);
writeFileSync(new URL('../public/grain.png', import.meta.url), Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', deflateSync(raw, {level: 9})), chunk('IEND', Buffer.alloc(0))]));
