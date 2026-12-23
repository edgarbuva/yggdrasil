import React, {useId} from 'react';
import {AbsoluteFill, Easing, staticFile, useCurrentFrame} from 'remotion';
import {E, Icono, MONO, UI, mix, p} from '../kit';
import {COPY, S} from './config';
import {LightBackdrop, Sweep, Whip} from './stage';

const LEAVE = Easing.bezier(0.7, 0, 0.9, 0.5);
const dark: React.CSSProperties = {background: '#161c19', color: S.text, boxShadow: 'inset 0 0 0 1px rgba(255,255,255,.1), 0 30px 70px rgba(0,0,0,.5)'};
const pale: React.CSSProperties = {background: '#fff', color: S.ink, boxShadow: '0 30px 70px rgba(0,0,0,.5)'};
const Head: React.FC<{icon: string; name: string; color?: string}> = ({icon, name, color = S.muted}) => <div style={{display: 'flex', alignItems: 'center', gap: 10, fontSize: 17, fontWeight: 600, color}}><Icono n={icon} s={20} c={color} />{name}</div>;

/** Los trozos del viaje: contenido, sitio de llegada (x, y, z), giro y ancho. */
const PIECES: {at: [number, number, number]; r: number; w: number; css: React.CSSProperties; body: React.ReactNode}[] = [
  {at: [-580, -300, -60], r: -4, w: 380, css: dark, body: <><Head icon="comment" name="Grupo del viaje" color="#abb2ad" /><div style={{marginTop: 14, padding: '12px 16px', borderRadius: '4px 16px 16px 16px', background: '#26302b', fontSize: 21}}>El coche, ¿lo reservas tú?</div><div style={{margin: '10px 0 0 90px', padding: '12px 16px', borderRadius: '16px 4px 16px 16px', background: '#1f5f49', fontSize: 21}}>Pensaba que tú</div></>},
  {at: [540, -320, 40], r: 3, w: 430, css: pale, body: <><Head icon="mail" name="Correo" /><div style={{marginTop: 12, fontSize: 23, fontWeight: 600}}>Tus billetes a Keflavík</div><div style={{marginTop: 6, fontSize: 18, color: S.muted}}>Salida el 4 de marzo. Adjuntamos…</div><div style={{marginTop: 14, display: 'inline-flex', gap: 8, alignItems: 'center', padding: '7px 12px', borderRadius: 8, background: S.side, fontSize: 16}}><Icono n="export" s={17} />Billetes.pdf</div></>},
  {at: [-560, 270, 110], r: 5, w: 270, css: {background: '#f7d272', color: '#3a2a05', borderRadius: 6, boxShadow: '0 30px 60px rgba(0,0,0,.45)'}, body: <div style={{fontSize: 30, lineHeight: '38px', fontWeight: 600, padding: '14px 4px 30px'}}>Gas para el hornillo</div>},
  {at: [590, 270, -20], r: -3, w: 400, css: dark, body: <><svg viewBox="0 0 352 170" width="100%" style={{borderRadius: 10, background: '#20382f', display: 'block'}}><path d="M-10 130C60 90 90 150 150 110S260 40 370 70V190H-10Z" fill="#1b4d5c" /><path d="M20 40C90 20 120 80 190 62S290 20 340 34" stroke="#8b938e" strokeWidth={4} fill="none" /><path d="M60 -5C70 50 120 60 130 180" stroke="#56605a" strokeWidth={3} fill="none" /><path d="M190 62m0-6c-12-14-16-20-16-28a16 16 0 0 1 32 0c0 8-4 14-16 28Z" fill={S.amber} /></svg><div style={{marginTop: 12, fontFamily: MONO, fontSize: 17, color: '#abb2ad'}}>captura-final-2.png</div></>},
  {at: [40, 420, -260], r: 1, w: 420, css: pale, body: <><Head icon="table" name="presupuesto_v3" />{[['Coche', '640'], ['Tienda', '¿?'], ['Ferry', '85']].map(([a, b]) => <div key={a} style={{display: 'flex', justifyContent: 'space-between', marginTop: 9, paddingTop: 9, borderTop: `1px solid ${S.line}`, fontSize: 19}}><span>{a}</span><span>{b}</span></div>)}</>},
  {at: [-20, -440, -320], r: -2, w: 400, css: dark, body: <><Head icon="mic" name="Nota de voz" color="#abb2ad" /><div style={{display: 'flex', alignItems: 'center', gap: 5, height: 60}}>{Array.from({length: 34}, (_, i) => <i key={i} style={{flex: 1, borderRadius: 4, height: 8 + 44 * Math.abs(Math.sin(i * 1.7) * Math.cos(i * 0.6)), background: i < 13 ? S.sprout : '#4a544f'}} />)}</div></>},
];
/** Escena 1: el viaje, repartido en seis sitios. */
export const ScatteredScene: React.FC = () => {
  const f = useCurrentFrame();
  const push = p(f, 158, 62, Easing.bezier(0.6, 0, 0.4, 1));
  return (
    <Whip x={(g) => -p(g, 218, 22, LEAVE) * 2300}>
      <AbsoluteFill style={{perspective: 1400}}>
        {PIECES.map(({at: [x, y, z], r, w, css, body}, i) => {
          const a = p(f, 1 + i * 8, 46, E.llega);
          const depth = z - 420 * (1 - a) + f * 0.75 + push * 520;
          // Lo que se acerca a la cámara pierde foco.
          const blur = Math.max(0, (depth - 190) / 45) + (1 - a) * 8;
          return (
            <div key={i} style={{position: 'absolute', left: '50%', top: '50%', width: w, boxSizing: 'border-box', padding: 20, borderRadius: 16, ...css, opacity: a * (1 - p(f, 196, 24)) * (z < -200 ? 0.62 : 1), filter: blur > 0.4 ? `blur(${blur}px)` : undefined,
              transform: `translate(-50%, -50%) translate3d(${x * (1 + push * 0.5) + Math.sin(f / 50 + i) * 9}px, ${y * (1 + push * 0.5) + Math.cos(f / 44 + i * 2) * 9}px, ${depth}px) rotateY(${-x * 0.022}deg) rotateX(${y * 0.02}deg) rotateZ(${r + Math.sin(f / 60 + i) * 0.8}deg)`}}>{body}</div>
          );
        })}
      </AbsoluteFill>
      <AbsoluteFill style={{background: 'radial-gradient(900px 210px at 50% 50%, rgba(8,11,10,.86), transparent 78%)'}} />
      <AbsoluteFill style={{transform: `scale(${1 + push * 0.13})`}}><Sweep text={COPY.scattered} start={12} size={96} /></AbsoluteFill>
    </Whip>
  );
};

// Los nueve cristales del logo, recortados del PNG (640 × 640).
const SHARDS = [
  '320,30 388,155 320,278 252,155', '80,110 208,150 254,274 160,242', '560,110 432,150 386,274 480,242', '48,256 164,266 281,350 134,346', '592,256 476,266 359,350 506,346',
  '207,150 320,278 433,150 361,350 363,428 412,522 338,470 320,443 302,470 228,522 277,428 279,350', '80,572 162,466 278,427 230,522', '560,572 478,466 362,427 410,522', '320,443 357,498 320,560 283,498',
].map((d) => ({d, c: d.split(' ').map((q) => q.split(',').map(Number)).reduce((s, q, _, all) => [s[0] + q[0] / all.length, s[1] + q[1] / all.length], [0, 0])}));
const Logo: React.FC<{start: number; size: number}> = ({start, size}) => {
  const f = useCurrentFrame();
  const id = useId().replace(/[^a-zA-Z0-9]/g, '');
  const whole = p(f, start + 46, 8);
  return (
    <svg width={size} height={size} viewBox="0 0 640 640" style={{overflow: 'visible', flex: 'none', transform: `scale(${1 + 0.05 * Math.sin(p(f, start + 44, 22) * Math.PI)})`}}>
      {whole < 1 && SHARDS.map(({d, c: [cx, cy]}, i) => {
        const a = p(f, start + i * 2, 42, E.llega), far = 1 - a;
        return (
          <g key={i} opacity={p(f, start + i * 2, 10)} transform={`translate(${cx + (cx - 320) * far * 3} ${cy + (cy - 320) * far * 3}) rotate(${far * (i % 2 ? 200 : -200)}) scale(${mix(0.3, 1, a)}) translate(${-cx} ${-cy})`}>
            <clipPath id={`${id}${i}`}><polygon points={d} /></clipPath><g clipPath={`url(#${id}${i})`}><image href={staticFile('logo.png')} width={640} height={640} /></g>
          </g>
        );
      })}
      <image href={staticFile('logo.png')} width={640} height={640} opacity={whole} />
    </svg>
  );
};
const Name: React.FC<{start: number; size: number; color: string}> = ({start, size, color}) => {
  const f = useCurrentFrame();
  return <div style={{display: 'flex', fontFamily: UI, fontSize: size, lineHeight: 1.1, fontWeight: 700, letterSpacing: '-0.045em', color}}>{[...'Drasil'].map((ch, i) => {const a = p(f, start + i * 3, 30, E.llega); return <span key={i} style={{opacity: p(f, start + i * 3, 12), filter: a < 0.96 ? `blur(${(1 - a) * 12}px)` : undefined, transform: `translateX(${(1 - a) * 60}px)`}}>{ch}</span>;})}</div>;
};

/** Escena 2: presentación. */
export const BrandScene: React.FC = () => {
  const f = useCurrentFrame();
  const pill = p(f, 88, 30, E.salta);
  const out = p(f, 160, 20, E.sale);
  const turn = f * 3.2;
  return (
    <AbsoluteFill>
      {f < 72 && <Whip x={(g) => (1 - p(g, 0, 26, E.llega)) * 2000 - p(g, 48, 20, LEAVE) * 2100}><Sweep text={COPY.meet} start={-14} size={104} /></Whip>}
      <AbsoluteFill style={{alignItems: 'center', justifyContent: 'center', gap: 44, opacity: 1 - out, transform: `scale(${(1 + (f - 56) * 0.0003) * (1 + out * 0.14)})`, filter: out > 0 ? `blur(${out * 10}px)` : undefined}}>
        {f >= 54 && <div style={{display: 'flex', alignItems: 'center', gap: 36}}><Logo start={54} size={230} /><Name start={66} size={176} color={S.text} /></div>}
        {/* La píldora: la luz recorre su borde. */}
        <div style={{position: 'relative', opacity: p(f, 88, 12), transform: `translateY(${(1 - pill) * 34}px) scale(${mix(0.86, 1, pill)})`}}>
          <div style={{position: 'absolute', inset: -10, borderRadius: 60, filter: 'blur(16px)', opacity: 0.6, background: `conic-gradient(from ${turn}deg, transparent 20%, ${S.sprout} 45%, ${S.mint} 52%, transparent 75%)`}} />
          <div style={{position: 'absolute', inset: -2, borderRadius: 60, background: `conic-gradient(from ${turn}deg, rgba(255,255,255,.16) 20%, ${S.sprout} 45%, ${S.mint} 52%, rgba(255,255,255,.16) 75%)`}} />
          <div style={{position: 'relative', padding: '18px 38px', borderRadius: 60, background: '#0c1210', color: S.text, fontSize: 34, lineHeight: '44px', fontWeight: 500, letterSpacing: '-0.02em', whiteSpace: 'nowrap'}}>{COPY.pill}</div>
        </div>
      </AbsoluteFill>
    </AbsoluteFill>
  );
};

/** Escena 8: logo y descarga, sobre blanco. */
export const ClosingScene: React.FC = () => {
  const f = useCurrentFrame();
  const enter = (at: number): React.CSSProperties => {const a = p(f, at, 32, E.salta); return {opacity: p(f, at, 14), transform: `translateY(${(1 - a) * 36}px)`};};
  return (
    <AbsoluteFill>
      <LightBackdrop />
      <AbsoluteFill style={{alignItems: 'center', justifyContent: 'center', transform: `scale(${1 + f * 0.00012})`}}>
        <div style={{display: 'flex', alignItems: 'center', gap: 36}}><Logo start={0} size={250} /><Name start={20} size={190} color={S.ink} /></div>
        <div style={{...enter(66), marginTop: 50, padding: '20px 42px', borderRadius: 60, background: S.ink, color: S.text, fontSize: 36, lineHeight: '46px', fontWeight: 500, letterSpacing: '-0.02em'}}>{COPY.platforms}</div>
        <div style={{...enter(76), marginTop: 28, color: S.muted, fontSize: 34, lineHeight: '44px'}}>{COPY.url}</div>
      </AbsoluteFill>
    </AbsoluteFill>
  );
};
