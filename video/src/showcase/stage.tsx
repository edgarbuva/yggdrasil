import React, {useId} from 'react';
import {AbsoluteFill, Easing, interpolateColors, staticFile, useCurrentFrame} from 'remotion';
import {E, UI, mix, p} from '../kit';
import {S} from './config';

const Grain: React.FC<{o?: number}> = ({o = 1}) => <AbsoluteFill style={{opacity: o, backgroundImage: `url(${staticFile('grain.png')})`}} />;
/** Fondo casi negro con un resplandor que respira. El grano evita que el degradado salga a franjas en el mp4. */
export const Backdrop: React.FC<{glow?: number}> = ({glow = 1}) => {
  const f = useCurrentFrame();
  const b = 1 + 0.08 * Math.sin(f / 38);
  return (
    <AbsoluteFill style={{background: S.bg}}>
      <AbsoluteFill style={{opacity: glow, background: `radial-gradient(${1150 * b}px ${520 * b}px at ${50 + 5 * Math.sin(f / 70)}% 108%, rgba(47,174,131,.62), rgba(31,110,84,.26) 48%, transparent 76%)`}} />
      <AbsoluteFill style={{opacity: glow * 0.8, background: `radial-gradient(700px 420px at ${88 - 4 * Math.sin(f / 60)}% -8%, rgba(229,163,61,.16), transparent 72%)`}} />
      <Grain />
    </AbsoluteFill>
  );
};

/** El fondo del cierre: blanco, con las mismas luces. */
export const LightBackdrop: React.FC = () => {
  const f = useCurrentFrame();
  return (
    <AbsoluteFill style={{background: '#fbfdfc'}}>
      <AbsoluteFill style={{opacity: p(f, 0, 50), background: `radial-gradient(1000px 560px at ${12 + 4 * Math.sin(f / 60)}% 104%, rgba(47,174,131,.3), transparent 72%), radial-gradient(820px 480px at ${92 - 4 * Math.sin(f / 70)}% -6%, rgba(229,163,61,.22), transparent 72%)`}} />
      <Grain o={p(f, 0, 50)} />
    </AbsoluteFill>
  );
};

/** Frase que se escribe letra a letra con un barrido de color. `end`: cuándo se va. `wait`: a partir de qué letra se detiene, y cuántos fotogramas. */
export const Sweep: React.FC<{text: string; start: number; size?: number; y?: number; step?: number; end?: number; wait?: [number, number]; light?: boolean}> = ({text, start, size = 92, y = 0, step = 1.7, end, wait, light = false}) => {
  const f = useCurrentFrame();
  const out = end === undefined ? 0 : p(f, end, 15, E.sale);
  const colors = light ? [S.sprout, '#1d7a55', S.ink] : [S.sprout, S.mint, S.text];
  let i = 0;
  return (
    <div style={{position: 'absolute', left: 0, right: 0, top: '50%', textAlign: 'center', fontFamily: UI, fontSize: size, lineHeight: 1.2, fontWeight: 500, letterSpacing: '-0.035em', opacity: 1 - out, transform: `translateY(calc(-50% + ${y - out * 34}px)) scale(${1 + (f - start) * 0.00025})`}}>
      {text.split(' ').map((word, w) => (
        <span key={w} style={{display: 'inline-block', whiteSpace: 'pre'}}>
          {[...word, ' '].map((ch, k) => {
            const at = start + i * step + (wait && i >= wait[0] ? wait[1] : 0);
            i++;
            const a = p(f, at, 12, E.llega);
            return <span key={k} style={{display: 'inline-block', whiteSpace: 'pre', opacity: a, color: interpolateColors(p(f, at + 4, 26), [0, 0.45, 1], colors), transform: `translate(${(1 - a) * 14}px, ${(1 - a) * 6}px)`}}>{ch}</span>;
          })}
        </span>
      ))}
    </div>
  );
};

/** Desplaza a lo ancho con desenfoque de movimiento: la cantidad sale de la velocidad de `x`, sin renderizar fotogramas de más. */
export const Whip: React.FC<{x: (f: number) => number; children: React.ReactNode}> = ({x, children}) => {
  const f = useCurrentFrame();
  const id = useId().replace(/[^a-zA-Z0-9]/g, '');
  const blur = Math.min(70, Math.abs(x(f + 0.5) - x(f - 0.5)) * 0.24);
  return (
    <AbsoluteFill style={{transform: `translateX(${x(f)}px)`, filter: blur > 0.6 ? `url(#${id})` : undefined}}>
      <svg width={0} height={0} style={{position: 'absolute'}}><filter id={id} x="-20%" width="140%" y="0" height="100%"><feGaussianBlur stdDeviation={`${blur} 0`} /></filter></svg>
      {children}
    </AbsoluteFill>
  );
};

/** Dónde se ve el punto de anclaje (desde el centro del cuadro), a qué escala y con qué inclinación. */
export type Pose = {x: number; y: number; s: number; rx: number; ry: number; rz: number};
export type Move = {at: number; dur: number; to: Pose; ease?: (n: number) => number};
/** La cámara: cada movimiento parte de donde vaya el anterior, así que pueden solaparse. La escala va en logaritmo para que el zoom sea uniforme. */
export const pose = (f: number, from: Pose, moves: Move[]): Pose => moves.reduce((c, {at, dur, to, ease = E.suave}) => {
  const t = p(f, at, dur, ease);
  return {x: mix(c.x, to.x, t), y: mix(c.y, to.y, t), s: Math.exp(mix(Math.log(c.s), Math.log(to.s), t)), rx: mix(c.rx, to.rx, t), ry: mix(c.ry, to.ry, t), rz: mix(c.rz, to.rz, t)};
}, from);

/** La pose que deja el punto `to` del plano en `at` de la pantalla (desde el centro), contando la perspectiva. */
export const look = ([ax, ay]: [number, number], to: [number, number], s: number, [rx, ry, rz]: [number, number, number] = [0, 0, 0], at: [number, number] = [0, 0]): Pose => {
  const [a, b, c] = [rx, ry, rz].map((d) => (d * Math.PI) / 180);
  const u = (to[0] - ax) * s, v = (to[1] - ay) * s;
  const x = u * Math.cos(c) - v * Math.sin(c), y = u * Math.sin(c) + v * Math.cos(c);
  const X = x * Math.cos(b), z = -x * Math.sin(b);
  const Y = y * Math.cos(a) - z * Math.sin(a), Z = y * Math.sin(a) + z * Math.cos(a);
  const k = PERSPECTIVE / (PERSPECTIVE - Z);
  return {x: at[0] / k - X, y: at[1] / k - Y, s, rx, ry, rz};
};
const PERSPECTIVE = 2200;

/** El plano se dibuja al triple y se reduce: con la inclinación, el navegador rasteriza a 1× y el texto saldría blando. */
const DETAIL = 3;
/** Un plano en 3D sujeto por `anchor`, un punto suyo que la cámara coloca en pantalla. */
export const Plane: React.FC<{pose: Pose; anchor: [number, number]; w: number; h: number; detail?: number; children: React.ReactNode}> = ({pose: c, anchor: [ax, ay], w, h, detail = DETAIL, children}) => (
  <AbsoluteFill style={{perspective: PERSPECTIVE}}>
    <div style={{position: 'absolute', left: '50%', top: '50%', width: w * detail, height: h * detail, transformOrigin: '0 0', transform: `translate(${c.x}px, ${c.y}px) rotateX(${c.rx}deg) rotateY(${c.ry}deg) rotateZ(${c.rz}deg) scale(${c.s / detail}) translate(${-ax * detail}px, ${-ay * detail}px)`}}><div style={{position: 'relative', width: w, height: h, zoom: detail}}>{children}</div></div>
  </AbsoluteFill>
);

/** El borde encendido de una ventana. `turn` gira la luz; `o` la enciende. */
export const Rim: React.FC<{turn: number; o: number; radius?: number}> = ({turn, o, radius = 15}) => {
  const light = `linear-gradient(${100 + turn * 0.35}deg, ${S.sprout}, ${S.mint} 28%, ${S.amber} 58%, ${S.sprout})`;
  return (
    <>
      <div style={{position: 'absolute', inset: -26, borderRadius: radius + 25, background: light, filter: 'blur(26px)', opacity: o * 0.62}} />
      <div style={{position: 'absolute', inset: -2.5, borderRadius: radius, background: light, opacity: o}} />
    </>
  );
};
export const FLY = Easing.bezier(0.7, 0, 0.12, 1);
