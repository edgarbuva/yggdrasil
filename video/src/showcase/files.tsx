import React from 'react';
import {AbsoluteFill, Easing, useCurrentFrame} from 'remotion';
import {E, Icono, MONO, UI, mix, p} from '../kit';
import {COPY, S} from './config';
import {Rim, Sweep} from './stage';

/** Un archivo del disco, de 250 × 310. */
export const Paper: React.FC<{name: string; ext: string; icon: string}> = ({name, ext, icon}) => (
  <div style={{position: 'relative', width: 250, height: 310, boxSizing: 'border-box', padding: 26, borderRadius: 13, background: S.canvas, color: S.ink, fontFamily: UI, display: 'flex', flexDirection: 'column'}}>
    <Icono n={icon} s={62} c="#1d7a55" w={1.4} />
    <div style={{marginTop: 24, display: 'flex', flexDirection: 'column', gap: 11}}>{[100, 82, 58].map((w) => <i key={w} style={{height: 8, width: `${w}%`, borderRadius: 4, background: '#e6eae8'}} />)}</div>
    <div style={{marginTop: 'auto', fontFamily: MONO, fontSize: 21, lineHeight: '28px', fontWeight: 600, letterSpacing: '-0.04em'}}>{name}<span style={{color: '#1d7a55'}}>{ext}</span></div>
  </div>
);
const FILES: [string, string, string, number, number][] = [['Ruta por el sur', '.ycanvas', 'canvas', -330, 16], ['Viaje', '.base', 'table', 330, 24], ['Viaje a Islandia', '.md', 'note', 0, 0]];
const K = {title: 14, folder: 104, fall: 134, shut: 178, wave: 266};
const F = {w: 760, h: 430, y: 190};

/** Escena 7: todo acaba siendo archivos en una carpeta. */
export const FilesScene: React.FC = () => {
  const f = useCurrentFrame();
  const rise = p(f, K.folder, 40, E.llega);
  const shut = p(f, K.shut, 26, E.salta);
  const wave = p(f, K.wave, 46, Easing.bezier(0.6, 0, 0.5, 1));
  const bump = Math.sin(p(f, K.shut + 4, 22) * Math.PI);
  const folder = (front: boolean): React.CSSProperties => ({position: 'absolute', left: '50%', top: '50%', width: F.w, height: F.h, opacity: p(f, K.folder, 12), transform: `translate(-50%, -50%) translateY(${F.y + (1 - rise) * 520 + bump * 10}px)` + (front ? ` perspective(1500px) rotateX(${mix(-34, 0, shut)}deg)` : ''), transformOrigin: '50% 100%'});
  return (
    <AbsoluteFill>
      <AbsoluteFill style={{transform: `scale(${1 + f * 0.00016})`}}>
        <div style={folder(false)}>
          <div style={{position: 'absolute', left: 0, top: -44, width: 270, height: 90, borderRadius: '24px 30px 0 0', background: '#b97a1e'}} />
          <div style={{position: 'absolute', inset: 0, borderRadius: '0 26px 26px 26px', background: 'linear-gradient(180deg, #c98828, #a86c17)'}} />
        </div>
        {FILES.map(([name, ext, icon, x, start], i) => {
          const side = x ? p(f, start, 42, E.llega) : 1;
          const at = K.fall + i * 9, up = Math.sin(p(f, at - 14, 26) * Math.PI), down = p(f, at, 30, Easing.bezier(0.55, 0, 0.7, 1));
          const gone = p(f, K.shut + 24, 1);
          return (
            <div key={name} style={{position: 'absolute', left: '50%', top: '50%', width: 250, height: 310, opacity: (x ? p(f, start, 16) : 1) * (1 - gone), transform: `translate(-50%, -50%) translate(${mix(x * 2.4 - (x * 1.4) * side, x * 0.55, down)}px, ${Math.sin(f / 34 + i * 2) * 6 * (1 - down) * (f / (f + 20)) - up * 46 + down * 215}px) rotate(${(x / 330) * mix(9 * (1 - side) + 3, 5, down)}deg) scale(${1 - down * 0.12})`}}>
              <Rim turn={f + 680 + i * 90} o={0.25 * (1 - down)} /><Paper name={name} ext={ext} icon={icon} />
            </div>
          );
        })}
        <div style={folder(true)}>
          <div style={{position: 'absolute', left: 0, right: 0, bottom: 0, height: 350, borderRadius: 26, background: 'linear-gradient(180deg, #f0b554, #dd9630)', boxShadow: 'inset 0 2px 0 rgba(255,255,255,.5), 0 -10px 40px rgba(0,0,0,.25)', color: S.onAmber, fontFamily: UI, display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', gap: 8}}>
            <div style={{fontSize: 60, lineHeight: '70px', fontWeight: 700, letterSpacing: '-0.035em'}}>Bitácora</div><div style={{fontSize: 27, lineHeight: '36px', opacity: 0.8}}>En tu disco · 3 archivos</div>
          </div>
        </div>
      </AbsoluteFill>
      <Sweep text={COPY.files} start={K.title} size={96} y={-356} end={K.wave + 14} />
      {/* La onda que lleva al blanco del cierre. */}
      {wave > 0 && <div style={{position: 'absolute', left: '50%', top: '50%', width: 2700, height: 2700, borderRadius: '50%', background: '#fbfdfc', boxShadow: `0 0 90px 30px ${S.mint}`, transform: `translate(-50%, -50%) translateY(${F.y * (1 - wave)}px) scale(${wave})`}} />}
    </AbsoluteFill>
  );
};
