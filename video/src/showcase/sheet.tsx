import React from 'react';
import {AbsoluteFill, Easing, interpolate, useCurrentFrame} from 'remotion';
import {Cursor, E, mix, p} from '../kit';
import {COPY, S, SHEET as K} from './config';
import {FLY, Plane, Pose, Rim, Sweep, Whip, pose} from './stage';
import {AppWindow, BUTTON, WIN} from './window';

export const ANCHOR: [number, number] = [BUTTON.x + BUTTON.w / 2, BUTTON.y + BUTTON.h / 2];
const CLOSE: Pose = {x: 0, y: 0, s: 8.4, rx: 0, ry: 0, rz: 0};
/** Donde acaba esta escena empieza la siguiente. */
export const REST: Pose = {x: -194, y: -204, s: 1.19, rx: 5, ry: 0, rz: 0};

/** Escena 3: el botón «Nueva», en primer plano, se abre hasta ser la ventana entera. */
export const SheetScene: React.FC = () => {
  const f = useCurrentFrame();
  const camera = pose(f, CLOSE, [
    {at: K.strip, dur: K.click - K.strip, to: {...CLOSE, s: 7.5}, ease: Easing.out(Easing.quad)},
    {at: K.open, dur: 66, to: {x: -215, y: -330, s: 1.5, rx: 9, ry: 24, rz: -2.5}, ease: FLY},
    {at: K.open + 60, dur: 90, to: {x: -260, y: -350, s: 1.56, rx: 8, ry: 20, rz: -2}},
    {at: K.settle, dur: 72, to: {x: -188, y: -196, s: 1.16, rx: 7, ry: 0, rz: 0}, ease: FLY},
    {at: K.settle + 66, dur: K.total - K.settle - 66, to: REST, ease: Easing.inOut(Easing.sin)},
  ]);
  // La franja se abre: la máscara crece desde la cabecera de la lista hasta la ventana entera, con el borde difuso.
  const open = p(f, K.open - 2, 46, Easing.bezier(0.6, 0, 0.25, 1));
  const soft = mix(38, 90, Math.sin(Math.PI * Math.min(1, open * 1.1)));
  const edge = (from: number, to: number, size: number) => {
    const feather = to < 5 ? mix(1, 60, open) : soft;
    return [mix(from, -feather, open), mix(from, -feather, open) + feather, mix(to < 5 ? WIN.head : ANCHOR[0] + 122, size + feather, open) - feather, mix(to < 5 ? WIN.head : ANCHOR[0] + 122, size + feather, open)];
  };
  const [l0, l1, r1, r0] = edge(ANCHOR[0] - 122, 9, WIN.w);
  const [t0, t1, b1, b0] = edge(0, 0, WIN.h);
  // La luz cae en curva: con un degradado recto se vería el escalón.
  const ramp = (from: number, to: number) => [0, 0.2, 0.4, 0.6, 0.8, 1].map((q) => `rgba(0,0,0,${(q * q * (3 - 2 * q)).toFixed(3)}) ${mix(from, to, q)}px`);
  const fade = (angle: number, a: number, b: number, c: number, d: number) => `linear-gradient(${angle}deg, ${[...ramp(a, b), ...ramp(d, c).reverse()].join(', ')})`;
  const mask = open < 1 ? `${fade(90, l0, l1, r1, r0)}, ${fade(180, t0, t1, b1, b0)}` : undefined;
  const halo = p(f, K.open + 14, 34);
  const flash = interpolate(f, [K.click + 1, K.click + 8, K.click + 38], [0, 1, 0], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp'});
  return (
    <AbsoluteFill style={{overflow: 'hidden'}}>
      {f < K.strip + 12 && <Whip x={(g) => -p(g, K.whip, 20, Easing.bezier(0.7, 0, 0.9, 0.5)) * 2100}><Sweep text={COPY.opening} start={K.opening} /></Whip>}
      {f >= K.strip - 2 && (
        <Whip x={(g) => (1 - p(g, K.strip - 2, 30, E.llega)) * 2100}>
          {/* Luz de detrás de la franja; el clic la dispara. */}
          <AbsoluteFill style={{opacity: 1 - halo, background: `radial-gradient(${mix(1250, 1600, flash)}px ${mix(430, 700, flash)}px at 50% 50%, rgba(143,240,203,${mix(0.34, 0.72, flash)}), rgba(47,174,131,.24) 45%, transparent 75%)`}} />
          <Plane pose={camera} anchor={ANCHOR} w={WIN.w} h={WIN.h}>
            <Rim turn={f} o={halo} />
            <div style={{position: 'absolute', inset: 0, maskImage: mask, maskComposite: 'intersect'}}>
              <AppWindow hot={1 - p(f, K.open + 12, 32)} tilt={camera.ry / 24} />
            </div>
          </Plane>
        </Whip>
      )}
      <div style={{position: 'absolute', left: '50%', top: '50%', transform: 'scale(3.4)', transformOrigin: '0 0'}}>
        <Cursor de={[210, 150]} a={[-22, 14]} en={K.cursor} dur={36} clic={K.click} sale={K.open + 4} />
      </div>
      <Sweep text={COPY.saved} start={K.saved} size={84} y={-372} />
    </AbsoluteFill>
  );
};
