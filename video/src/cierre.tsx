import React from 'react';
import {Img, staticFile, useCurrentFrame} from 'remotion';
import {C, T} from './config';
import {Camara, E, Entra, Icono, Titular, deriva, mix, p, useAlto} from './kit';

const FICHAS: [string, string][] = [['calendar', 'Diario'], ['pencil', 'Captura rápida'], ['sigma', 'Fórmulas'], ['chart', 'Diagramas'], ['lang-sql', 'Archivos SQL'], ['export', 'PDF y Word'], ['undo-time', 'Historial'], ['graph', 'Mapa de hojas'], ['search', 'Búsqueda']];
const ORDEN = [5, 1, 6, 2, 0, 3, 7, 4, 8];
const G = 14;
const rejilla = (alto: boolean) => alto ? {W: 194, H: 164, X0: 175, Y0: 53} : {W: 184, H: 106, X0: 190, Y0: 140};
const centro = (i: number, alto: boolean): [number, number] => {const {W, H, X0, Y0} = rejilla(alto); return [X0 + (i % 3) * (W + G) + W / 2, Y0 + Math.floor(i / 3) * (H + G) + H / 2];};

export const DeSerie: React.FC = () => {
  const f = useCurrentFrame();
  const alto = useAlto();
  const {W, H} = rejilla(alto);
  return (
    <>
      <Camara k={[[0, 1.06, 480, 306], [80, 1, 480, 306]]}>
        {FICHAS.map(([ic, n], i) => {
          const en = 2 + ORDEN[i] * 2;
          const a = p(f, en, 26, E.salta);
          const q = p(f, 76 + ORDEN[i] * 0.6, 9, E.sale);
          const [cx, cy] = centro(i, alto);
          return (
            <div key={n} style={{position: 'absolute', left: cx - W / 2, top: cy - H / 2 + deriva(f, 0.8, 100, i), width: W, height: H, borderRadius: 14, background: '#fff', boxShadow: `0 0 0 1px ${C.linea}`, display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', gap: alto ? 16 : 10, fontSize: alto ? 22 : 18, lineHeight: '24px', fontWeight: 600,
              opacity: p(f, en, 8) * (1 - p(f, 82 + ORDEN[i] * 0.5, 4)), transform: `translate(${(480 - cx) * (1 - a) * 0.6}px, ${(306 - cy) * (1 - a) * 0.6}px) scale(${mix(0.5, 1, a) * (1 - q * 0.8)})`}}>
              <Icono n={ic} s={alto ? 50 : 32} c={C.verde} /><span>{n}</span>
            </div>
          );
        })}
      </Camara>
      <Titular t={T.deSerie} en={0} sale={78} />
    </>
  );
};

// Los nueve cristales del logo, recortados del PNG original (640 × 640).
const PIEZAS = [
  '320,30 388,155 320,278 252,155', '80,110 208,150 254,274 160,242', '560,110 432,150 386,274 480,242',
  '48,256 164,266 281,350 134,346', '592,256 476,266 359,350 506,346',
  '207,150 320,278 433,150 361,350 363,428 412,522 338,470 320,443 302,470 228,522 277,428 279,350',
  '80,572 162,466 278,427 230,522', '560,572 478,466 362,427 410,522', '320,443 357,498 320,560 283,498',
];
export const Cierre: React.FC = () => {
  const f = useCurrentFrame();
  const alto = useAlto();
  const L = alto ? {x: 380, y: -150, s: 200} : {x: 290, y: 66, s: 124};
  const zl = alto ? 1.2 : 1, zb = alto ? 1.25 : 1;
  const k = L.s / 640;
  const entero = p(f, 34, 6);
  return (
    <Camara k={[[0, 1, 480, 290], [180, 1.02, 480, 290]]}>
      <svg width={960} height={540} style={{position: 'absolute', left: 0, top: 0, overflow: 'visible'}}>
        <defs>{PIEZAS.map((d, i) => <clipPath key={i} id={`c${i}`}><polygon points={d} /></clipPath>)}</defs>
        {f < 42 && PIEZAS.map((d, i) => {
          const pts = d.split(' ').map((q) => q.split(',').map(Number));
          const mx = pts.reduce((s, q) => s + q[0], 0) / pts.length, my = pts.reduce((s, q) => s + q[1], 0) / pts.length;
          const [cx, cy] = centro(i, alto);
          const a = p(f, i * 1.2, 24, E.suave), r = p(f, i * 1.2, 30, E.llega);
          const dx = cx - L.x - mx * k, dy = cy - L.y - my * k;
          const lado = i % 2 ? 1 : -1;
          // Vuelo en arco desde el sitio de cada ficha.
          const x = L.x + dx * (1 - a) - dy * 0.15 * lado * Math.sin(a * Math.PI), y = L.y + dy * (1 - a) + dx * 0.15 * lado * Math.sin(a * Math.PI);
          return (
            <g key={i} opacity={p(f, -4, 6)} transform={`translate(${x} ${y}) scale(${k}) translate(${mx} ${my}) rotate(${(1 - r) * 160 * lado}) scale(${mix(1.5, 1, a)}) translate(${-mx} ${-my})`}>
              <g clipPath={`url(#c${i})`}><image href={staticFile('logo.png')} width={640} height={640} /></g>
            </g>
          );
        })}
      </svg>
      <Img src={staticFile('logo.png')} style={{position: 'absolute', left: L.x, top: L.y, width: L.s, height: L.s, opacity: entero, transform: `scale(${1 + 0.05 * Math.sin(p(f, 34, 18) * Math.PI)})`}} />
      <Entra en={26} x={alto ? 0 : 26} y={alto ? 26 : 0} dur={26} style={{position: 'absolute', fontWeight: 700, ...(alto ? {left: 0, width: 960, top: 62, textAlign: 'center', fontSize: 104, lineHeight: '112px', letterSpacing: -3.5} : {left: 432, top: 87, fontSize: 76, lineHeight: '82px', letterSpacing: -2.5})}}>Drasil</Entra>
      <div style={{position: 'absolute', zoom: zl, left: alto ? 191 / zl : 243, top: alto ? 208 / zl : 212, display: 'flex', flexDirection: 'column', gap: alto ? 14 : 9}}>
        {T.bondades.map((b, i) => (
          <Entra key={b} en={30 + i * 4} x={-20} y={0} dur={24} style={{display: 'flex', alignItems: 'center', gap: 14, fontSize: 25, lineHeight: '34px', fontWeight: 500, whiteSpace: 'nowrap'}}>
            <span style={{transform: `scale(${p(f, 38 + i * 4, 18, E.salta)})`}}><Icono n="check" s={26} c={C.verde} w={2.6} /></span><span>{b}</span>
          </Entra>
        ))}
      </div>
      <Entra en={48} dur={26} style={{position: 'absolute', zoom: zb, left: 0, width: 960 / zb, top: alto ? 466 / zb : 408, display: 'flex', justifyContent: 'center'}}>
        <div style={{padding: '12px 24px', borderRadius: 12, background: C.ambar, color: C.sobreAmbar, fontSize: 19, lineHeight: '26px', fontWeight: 600, transform: `scale(${1 + deriva(f, 0.006, 90)})`}}>{T.boton}</div>
      </Entra>
      <Entra en={54} dur={24} style={{position: 'absolute', left: 0, width: 960, top: alto ? 554 : 468, textAlign: 'center', fontSize: alto ? 23 : 16, lineHeight: alto ? '30px' : '22px', color: C.suave}}>{T.enlace}</Entra>
    </Camara>
  );
};
