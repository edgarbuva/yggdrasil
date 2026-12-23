import React from 'react';
import {AbsoluteFill, Easing, interpolate, interpolateColors, useCurrentFrame} from 'remotion';
import {Cursor, E, Icono, MONO, UI, mix, p, pulsa} from '../kit';
import {COPY, S} from './config';
import {Paper} from './files';
import {Spark} from './projects';
import {FLY, Plane, Rim, Sweep, look, pose} from './stage';

const W = {w: 1120, h: 640, list: 316};
const MID: [number, number] = [W.w / 2, W.h / 2];
const K = {open: 8, lines: 58, title: 40, second: 172, cursor: 206, click: 248, fold: 362};
const BUTTON: [number, number] = [W.w - 88, 40];
const LINES: ['=' | '-' | '+', string][] = [['=', 'Reservar el coche con tracción total'], ['=', 'Descargar los mapas sin conexión'], ['-', 'Comprar gas para el hornillo'], ['+', 'Comprar gas en Reikiavik'], ['+', 'Cambiar coronas'], ['+', 'Revisar el seguro'], ['=', 'Avisar al banco']];
const CHANGES: [string, string, string][] = [['Viaje a Islandia', 'Editó', 'ahora'], ['Ruta por el sur', 'Editó', 'hace 2 min'], ['Equipaje', 'Creó', 'hace 5 min'], ['Seguro de viaje', 'Editó', 'ayer']];

/** Escena 6: la IA cambia la hoja; tú lo ves y lo reviertes. */
export const AgentScene: React.FC = () => {
  const f = useCurrentFrame();
  const camera = pose(f, look(MID, MID, 1.3, [10, 22, -2], [0, 140]), [
    {at: 34, dur: 84, to: look(MID, [650, 330], 1.56, [6, 13, -1], [0, 250]), ease: FLY},
    {at: 118, dur: 74, to: look(MID, [670, 335], 1.6, [5, 10, -1], [0, 250]), ease: Easing.inOut(Easing.sin)},
    {at: 188, dur: 60, to: look(MID, [800, 235], 1.76, [5, -12, 1], [60, 170]), ease: FLY},
    {at: 262, dur: 66, to: look(MID, MID, 1.26, [3, 0, 0], [0, 100]), ease: FLY},
    {at: K.fold, dur: 50, to: look(MID, MID, 1), ease: FLY},
  ]);
  const born = p(f, K.open, 34, E.llega);
  const back = p(f, K.click + 6, 26);
  const fold = p(f, K.fold, 46, Easing.bezier(0.6, 0, 0.2, 1));
  const undone = f > K.click + 5;
  // La ventana se pliega hasta el tamaño del archivo de la escena siguiente.
  const w = mix(W.w, 250, fold), h = mix(W.h, 310, fold);
  return (
    <AbsoluteFill>
      <Plane pose={{...camera, s: camera.s * mix(0.06, 1, born)}} anchor={MID} w={W.w} h={W.h}>
        <div style={{position: 'absolute', left: (W.w - w) / 2, top: (W.h - h) / 2, width: w, height: h, opacity: p(f, K.open, 10)}}>
          <Rim turn={f + 260} o={1 - fold * 0.75} />
          <div style={{position: 'absolute', inset: 0, overflow: 'hidden', borderRadius: 13, background: S.canvas, color: S.ink, fontFamily: UI}}>
            <div style={{position: 'absolute', left: (w - W.w) / 2, top: (h - W.h) / 2, width: W.w, height: W.h, opacity: 1 - p(f, K.fold, 18)}}>
              <div style={{position: 'absolute', left: 0, top: 0, width: W.list, height: W.h, boxSizing: 'border-box', padding: '0 10px', background: S.side, borderRight: `1px solid ${S.line}`}}>
                <div style={{height: 80, display: 'flex', alignItems: 'center', gap: 10, padding: '0 10px', fontSize: 18, fontWeight: 700}}><Icono n="spark" s={21} c="#1d7a55" />Cambios de la IA</div>
                {CHANGES.map(([t, what, when], i) => {const a = p(f, 26 + i * 6, 26, E.llega); return <div key={t} style={{padding: '12px 14px', marginBottom: 4, borderRadius: 9, background: i ? undefined : S.amberSoft, opacity: a, transform: `translateX(${(a - 1) * 30}px)`}}><div style={{fontSize: 16, lineHeight: '22px', fontWeight: 600}}>{t}</div><div style={{fontSize: 14, lineHeight: '20px', color: S.muted}}>{what} · {when}</div></div>;})}
              </div>
              <div style={{position: 'absolute', left: W.list, top: 0, right: 0, height: 80, display: 'flex', alignItems: 'center', padding: '0 24px', borderBottom: `1px solid ${S.line}`}}><div><div style={{fontSize: 19, lineHeight: '26px', fontWeight: 700}}>Viaje a Islandia</div><div style={{fontSize: 14, lineHeight: '19px', color: S.muted}}>Editó · ahora</div></div></div>
              <div style={{position: 'absolute', left: W.w - 306, top: 21, width: 130, height: 38, borderRadius: 8, boxShadow: `inset 0 0 0 1px ${S.lineStrong}`, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 15, fontWeight: 500}}>Abrir la hoja</div>
              <div style={{position: 'absolute', left: BUTTON[0] - 64, top: BUTTON[1] - 19, width: 128, height: 38, borderRadius: 8, background: undone ? '#dcefe5' : S.amber, color: undone ? '#17573f' : S.onAmber, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 7, fontSize: 15, fontWeight: 600, transform: `scale(${1 - pulsa(f, K.click) * 1.6})`, boxShadow: undone ? undefined : `0 0 ${14 + 6 * Math.sin(f / 9)}px rgba(229,163,61,${0.55 * p(f, 190, 30)})`}}>{undone && <Icono n="check" s={17} c="#17573f" w={2.6} />}{undone ? 'Revertido' : 'Revertir'}</div>
              <div style={{position: 'absolute', left: W.list + 24, top: 104, right: 24}}>
                {LINES.map(([kind, t], i) => {
                  const at = kind === '=' ? 30 + i * 3 : K.lines + (i - 2) * 13;
                  const a = p(f, at, 26, E.llega), added = kind === '+', removed = kind === '-';
                  const flash = interpolate(f, [at, at + 8, at + 40], [0, 1, 0], {extrapolateLeft: 'clamp', extrapolateRight: 'clamp'});
                  // Al revertir, lo añadido se pliega y lo quitado vuelve a ser una línea más.
                  const keep = added ? a * (1 - back) : removed ? 1 : a;
                  const tone = removed ? a * (1 - back) : 1;
                  const bg = added ? interpolateColors(flash, [0, 1], ['#dcefe5', '#8fe3bf']) : removed ? interpolateColors(tone, [0, 1], ['#ffffff', '#f8dfda']) : '#ffffff';
                  return <div key={t} style={{height: 56 * keep, overflow: 'hidden', opacity: removed ? p(f, 36, 16) : added ? a * (1 - p(f, K.click + 6, 14)) : a}}><div style={{height: 48, display: 'flex', alignItems: 'center', gap: 16, padding: '0 18px', borderRadius: 9, background: bg, color: added ? '#17573f' : removed ? interpolateColors(tone, [0, 1], [S.ink, '#8f2a1c']) : S.ink, fontSize: 19, whiteSpace: 'nowrap', transform: `translateX(${added ? (1 - a) * 44 : 0}px)`}}><span style={{width: 14, fontFamily: MONO, opacity: tone}}>{added ? '+' : removed ? '−' : ''}</span>{t}</div></div>;
                })}
              </div>
              <Cursor de={[700, 520]} a={[BUTTON[0] + 6, BUTTON[1] + 4]} en={K.cursor} dur={36} clic={K.click} sale={K.click + 44} />
            </div>
            <div style={{position: 'absolute', left: w / 2 - 125, top: h / 2 - 155, opacity: p(f, K.fold + 10, 20)}}><Paper name="Viaje a Islandia" ext=".md" icon="note" /></div>
          </div>
        </div>
      </Plane>
      <Spark x={0} y={mix(0, 60, born)} size={1} heat={1} o={1 - p(f, K.open + 2, 20)} />
      <Sweep text={COPY.agent} start={K.title} size={84} y={-442} wait={[13, K.second - K.title - 22]} end={K.fold - 4} />
    </AbsoluteFill>
  );
};
