import React, {createContext, useContext} from 'react';
import {Easing, interpolate, useCurrentFrame} from 'remotion';
import {loadFont as sans} from '@remotion/google-fonts/InstrumentSans';
import {loadFont as mono} from '@remotion/google-fonts/JetBrainsMono';
import {C, PARTE} from './config';
import {ICONOS} from './iconos';
import {aBase} from './tiempos.mjs';

// Las dos fuentes bloquean el primer fotograma hasta estar cargadas.
export const UI = sans('normal', {weights: ['400', '500', '600', '700'], subsets: ['latin', 'latin-ext']}).fontFamily;
export const MONO = mono('normal', {weights: ['400', '600'], subsets: ['latin', 'latin-ext']}).fontFamily;

/** Verdadero en la versión vertical (1080 × 1920). Se dibuja en las mismas coordenadas: de 143 a 817 a lo ancho y de −330 a 870 a lo alto. */
export const Alto = createContext(false);
export const useAlto = () => useContext(Alto);

/** Escena en curso: con ella, `useF` da el fotograma base, que se detiene en las pausas de lectura. */
export const Escena = createContext('');
export const useF = () => {
  const r = useCurrentFrame();
  const n = useContext(Escena);
  return n ? aBase(n, r) : r;
};

export const E = {
  salta: Easing.bezier(0.34, 1.56, 0.64, 1),
  suave: Easing.bezier(0.65, 0, 0.35, 1),
  llega: Easing.bezier(0.16, 1, 0.3, 1),
  sale: Easing.bezier(0.55, 0, 0.9, 0.45),
};
/** Avance de 0 a 1 entre `ini` e `ini + dur`. */
export const p = (f: number, ini: number, dur: number, e: (n: number) => number = E.suave) =>
  interpolate(f, [ini, ini + dur], [0, 1], {easing: e, extrapolateLeft: 'clamp', extrapolateRight: 'clamp'});
export const mix = (a: number, b: number, t: number) => a + (b - a) * t;
/** Deriva lenta, con el fotograma real: sigue viva también en las pausas. Lee el fotograma, así que solo vale al dibujar. */
export const deriva = (amp = 2, periodo = 150, fase = 0) => Math.sin((useCurrentFrame() / periodo) * Math.PI * 2 + fase) * amp;

type Caja = {x: number; y: number; w: number; h: number};
export const caja = (a: Caja, b: Caja, t: number): Caja => ({x: mix(a.x, b.x, t), y: mix(a.y, b.y, t), w: mix(a.w, b.w, t), h: mix(a.h, b.h, t)});
export const enCaja = (c: Caja): React.CSSProperties => ({position: 'absolute', left: c.x, top: c.y, width: c.w, height: c.h, boxSizing: 'border-box'});

export const Icono: React.FC<{n: string; s?: number; c?: string; w?: number}> = ({n, s = 16, c = C.suave, w = 1.75}) => (
  <svg width={s} height={s} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={w} strokeLinecap="round" strokeLinejoin="round"
    style={{flex: 'none', color: c, display: 'block'}} dangerouslySetInnerHTML={{__html: ICONOS[n]}} />
);

/** Entrada con rebote; salida más corta (60 %). */
export const Entra: React.FC<{en: number; dur?: number; sale?: number; y?: number; x?: number; s?: number; r?: number; style?: React.CSSProperties; children?: React.ReactNode}> =
  ({en, dur = 28, sale, y = 16, x = 0, s = 0.94, r = 0, style, children}) => {
    const f = useF();
    const a = p(f, en, dur, E.salta);
    const o = p(f, en, dur * 0.4, E.llega);
    const q = sale === undefined ? 0 : p(f, sale, Math.round(dur * 0.55), E.sale);
    return (
      <div style={{...style, opacity: o * (1 - q), transform: `translate(${(1 - a) * x}px, ${(1 - a) * y - q * 10}px) scale(${mix(s, 1, a) * (1 - q * 0.05)}) rotate(${r}deg)`}}>
        {children}
      </div>
    );
  };

/** Titular, palabra a palabra. */
export const Titular: React.FC<{t: string; en?: number; sale?: number; top?: number; c?: string; size?: number}> = ({t, en = 4, sale, top = 44, c = C.tinta, size = 46}) => {
  const f = useF();
  const alto = useAlto();
  const q = sale === undefined ? 0 : p(f, sale, 11, E.sale);
  const palabras = t.split(' ');
  const corte = alto ? PARTE[t] : undefined;
  return (
    <div style={{position: 'absolute', left: 60, top: alto ? (corte ? -122 : -84) : top, width: 840, textAlign: 'center', fontSize: alto ? 62 : size, lineHeight: alto ? '68px' : '54px', fontWeight: 700, letterSpacing: alto ? -1.8 : -1.2, color: c, opacity: 1 - q, transform: `translateY(${-q * 14 + deriva(0.8, 200)}px)`}}>
      {palabras.map((w, i) => {
        const a = p(f, en + i * 3, 26, E.salta);
        const fin = i === palabras.length - 1 || i + 1 === corte;
        return <React.Fragment key={i}>{i === corte && <br />}<span style={{display: 'inline-block', whiteSpace: 'pre', opacity: p(f, en + i * 3, 9), transform: `translateY(${(1 - a) * 24}px)`}}>{w + (fin ? '' : ' ')}</span></React.Fragment>;
      })}
    </div>
  );
};

/** Una cámara por escena. `k` son [fotograma, zoom, x, y]; x,y es el punto al que mira. */
export const Camara: React.FC<{k: [number, number, number, number][]; children: React.ReactNode}> = ({k, children}) => {
  const f = useF();
  const fs = k.map((q) => q[0]);
  const v = (i: number) => interpolate(f, fs, k.map((q) => q[i]), {easing: E.suave, extrapolateLeft: 'clamp', extrapolateRight: 'clamp'});
  // En vertical la ventana ya llena el ancho: el zoom se queda en un tercio para no cortarla.
  const z = 1 + (v(1) - 1) * (useAlto() ? 0.35 : 1);
  // El punto mirado se acerca al centro según crece el zoom.
  const x = (480 - v(2)) * (z - 1);
  const y = (300 - v(3)) * (z - 1);
  return <div style={{position: 'absolute', inset: 0, transformOrigin: '480px 300px', transform: `translate(${x}px, ${y}px) scale(${z})`}}>{children}</div>;
};

/** Cursor en arco, con asentamiento y pulsación. */
export const Cursor: React.FC<{de: [number, number]; a: [number, number]; en: number; dur?: number; clic?: number; sale?: number; x?: number; y?: number}> = ({de, a, en, dur = 26, clic, sale, x, y}) => {
  const f = useF();
  const g = useAlto() ? 1.35 : 1;
  const t = p(f, en, dur, Easing.bezier(0.5, 0, 0.2, 1.12));
  const dx = a[0] - de[0];
  const dy = a[1] - de[1];
  const cx = (de[0] + a[0]) / 2 - dy * 0.15;
  const cy = (de[1] + a[1]) / 2 + dx * 0.15;
  const q = (m: number, c: number, n: number) => (1 - t) ** 2 * m + 2 * (1 - t) * t * c + t * t * n;
  const o = p(f, en, 6) * (1 - (sale === undefined ? 0 : p(f, sale, 9)));
  return (
    <svg width={26 * g} height={30 * g} viewBox="0 0 26 30" style={{position: 'absolute', left: (x ?? q(de[0], cx, a[0])) + deriva(0.6, 90), top: (y ?? q(de[1], cy, a[1])) + deriva(0.6, 110, 1), opacity: o, transformOrigin: '3px 3px', transform: `scale(${1 - pulsa(f, clic) * 4})`, zIndex: 20}}>
      <path d="M3 2v20l5-4.600 3.400 8 3.700-1.600-3.400-7.800H19z" fill="#111" stroke="#fff" strokeWidth={1.8} strokeLinejoin="round" />
    </svg>
  );
};
/** Pulsación: 1 → 0,96 → 1 en 8 fotogramas; devuelve cuánto se encoge. */
export const pulsa = (f: number, clic?: number) => clic === undefined ? 0 : interpolate(f, [clic, clic + 3, clic + 8], [0, 0.04, 0], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp'});

export const teclea = (t: string, f: number, en: number, cada = 3) => t.slice(0, Math.max(0, Math.floor((f - en) / cada) + 1));

export const Casilla: React.FC<{on: number; s?: number}> = ({on, s = 16}) => (
  <span style={{flex: 'none', position: 'relative', width: s, height: s, borderRadius: 5, boxSizing: 'border-box', border: `1.5px solid ${on > 0.5 ? C.ambar : '#7b847f'}`, background: on > 0.5 ? C.ambar : '#fff', display: 'flex', alignItems: 'center', justifyContent: 'center'}}>
    <span style={{transform: `scale(${on})`}}><Icono n="check" s={12} c={C.sobreAmbar} w={2.6} /></span>
  </span>
);
export const Tarea: React.FC<{t: React.ReactNode; on?: number; size?: number}> = ({t, on = 0, size = 15}) => (
  <div style={{display: 'flex', alignItems: 'center', gap: 9, fontSize: size, lineHeight: '20px', whiteSpace: 'nowrap', color: on ? C.suave : C.tinta}}><Casilla on={on} /><span>{t}</span></div>
);

export const V: Caja = {x: 170, y: 136, w: 620, h: 360};
export const VALTA: Caja = {x: 170, y: 43, w: 620, h: 540};
/** Agranda un grupo desde el centro de la nota. */
export const Grupo: React.FC<{s: number; children: React.ReactNode}> = ({s, children}) => <div style={{position: 'absolute', inset: 0, transformOrigin: '480px 313px', transform: `scale(${s})`}}>{children}</div>;
/** Cuánto se agranda la nota partida en vertical. */
export const NOTA = 1.22;
/** La ventana de Drasil: ocupa el mismo sitio en las escenas 5 a 8, así el contenido cambia sin cortes. */
export const Ventana: React.FC<{c?: Caja; style?: React.CSSProperties; children?: React.ReactNode}> = ({c, style, children}) => {
  const v = useAlto() ? VALTA : V;
  return <div style={{...enCaja(c ?? v), borderRadius: 14, overflow: 'hidden', background: '#fff', boxShadow: `0 0 0 1px ${C.linea}, 0 24px 60px rgba(29,33,31,.18)`, ...style}}>{children}</div>;
};
export const Barra: React.FC<{l: React.ReactNode; r?: React.ReactNode; o?: number}> = ({l, r, o = 1}) => (
  <div style={{height: 40, boxSizing: 'border-box', padding: '0 18px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', background: C.lado, borderBottom: `1px solid ${C.linea}`, fontSize: 14}}>
    <span style={{fontWeight: 600, opacity: o}}>{l}</span><span style={{color: C.suave, opacity: o}}>{r}</span>
  </div>
);
