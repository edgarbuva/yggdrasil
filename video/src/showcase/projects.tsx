import React from 'react';
import {AbsoluteFill, Easing, Freeze, useCurrentFrame} from 'remotion';
import {Cursor, E, Icono, UI, mix, p} from '../kit';
import {COPY, S, SCENES, SHEET} from './config';
import {ANCHOR, REST} from './sheet';
import {FLY, Plane, Rim, Sweep, look, pose} from './stage';
import {AppWindow, WIN} from './window';

const EDITOR = WIN.side + WIN.list;
const BOARD = '#f7f9f8';
const CARD = {w: 208, h: 78};
const SPOT = 4.4;
const column = (i: number) => EDITOR + 14 + i * 239;
const slot = (col: number, k: number): [number, number] => [column(col) + 13, 158 + k * 90];

/** Una hoja como tarjeta: la misma en el kanban y en el tablero. */
const Card: React.FC<{title: string; tag: string; x: number; y: number; w?: number; h?: number; lift?: number; r?: number; o?: number; z?: number}> = ({title, tag, x, y, w = CARD.w, h = CARD.h, lift = 0, r = 0, o = 1, z = 1}) => (
  <div style={{position: 'absolute', left: x, top: y, width: w, height: h, boxSizing: 'border-box', padding: '0 14px', borderRadius: 10, background: S.canvas, color: S.ink, opacity: o, zIndex: z, display: 'flex', flexDirection: 'column', justifyContent: 'center', gap: 5, boxShadow: `0 0 0 1px ${S.line}, 0 ${2 + lift * 18}px ${5 + lift * 34}px rgba(29,33,31,${0.07 + lift * 0.2})`, transform: `rotate(${r}deg) scale(${1 + lift * 0.05})`, transformOrigin: '50% 12%'}}>
    <div style={{display: 'flex', alignItems: 'center', gap: 7, fontSize: 15, lineHeight: '20px', fontWeight: 600, whiteSpace: 'nowrap'}}><Icono n="note" s={15} />{title}</div>
    <div style={{fontSize: 12.5, lineHeight: '16px', color: S.muted}}>#{tag}</div>
  </div>
);
/** Título, etiqueta, columna, hueco y fila de la lista de la que sale. */
const CARDS: [string, string, number, number, number][] = [['Reservar el coche', 'transporte', 0, 0, 2], ['Seguro de viaje', 'papeles', 1, 0, 1], ['Billetes de avión', 'transporte', 2, 0, 3], ['Ruta por el sur', 'ruta', 1, 1, 0]];
const COLUMNS: [string, string, string][] = [['status-active', '#875000', 'Activa'], ['status-waiting', S.muted, 'En espera'], ['status-done', '#1d7a55', 'Completada']];
const K = {tab: 34, fly: 52, title: 112, cursor: 176, grab: 214, drop: 262, spot: 352};
const TARGET = slot(0, 1);
const FOCUS: [number, number] = [TARGET[0] + CARD.w / 2, TARGET[1] + CARD.h / 2];

/** Escena 4: las hojas de la lista vuelan a las columnas de una Base. */
export const KanbanScene: React.FC = () => {
  const f = useCurrentFrame();
  const camera = pose(f, REST, [
    {at: 0, dur: 62, to: look(ANCHOR, [480, 250], 1.8, [6, 16, -1.5]), ease: FLY},
    {at: 54, dur: 76, to: look(ANCHOR, [905, 330], 1.55, [7, -17, 1.5], [0, 270])},
    {at: 150, dur: 190, to: look(ANCHOR, [885, 330], 1.6, [6, -11, 1], [0, 262]), ease: Easing.inOut(Easing.sin)},
    {at: K.spot, dur: 66, to: look(ANCHOR, FOCUS, SPOT), ease: FLY},
  ]);
  const shown = p(f, K.tab, 20);
  const drag = (g: number) => p(g, K.grab + 5, K.drop - K.grab - 5, Easing.bezier(0.5, 0, 0.25, 1));
  const from = slot(1, 1);
  const at = (g: number): [number, number] => {const t = drag(g); return [mix(from[0], TARGET[0], t), mix(from[1], TARGET[1], t) - Math.sin(t * Math.PI) * 26];};
  const [cx, cy] = at(f);
  // Cuelga del cursor: se inclina con la velocidad y se balancea al soltarla.
  const swing = f < K.drop ? -(at(f)[0] - at(f - 3)[0]) * 0.42 : Math.exp(-(f - K.drop) / 9) * Math.sin((f - K.drop) / 3.4) * 4.5;
  const lift = p(f, K.grab, 8) * (1 - p(f, K.drop, 10));
  const dropped = f >= K.drop;
  const alone = p(f, K.spot + 10, 42);
  return (
    <AbsoluteFill>
      <Plane pose={camera} anchor={ANCHOR} w={WIN.w} h={WIN.h}>
        <Rim turn={SCENES.sheet[1] + f} o={1 - alone} />
        <Freeze frame={SHEET.total - 1}><AppWindow hot={0} tilt={camera.ry / 24} /></Freeze>
        <div style={{position: 'absolute', left: EDITOR, top: 0, width: WIN.w - EDITOR, height: WIN.h, borderRadius: '0 13px 13px 0', overflow: 'hidden', background: S.canvas, color: S.ink, fontFamily: UI, opacity: shown}}>
          <div style={{height: 44, display: 'flex', alignItems: 'center', gap: 6, padding: '0 8px', background: S.side, borderBottom: `1px solid ${S.line}`, fontSize: 13}}>
            {['Viaje a Islandia', 'Viaje.base'].map((t, i) => <div key={t} style={{height: 30, padding: '0 10px', borderRadius: 7, background: i ? S.canvas : undefined, boxShadow: i ? `0 0 0 1px ${S.line}` : undefined, display: 'flex', alignItems: 'center', gap: 7, fontWeight: i ? 600 : 400}}><Icono n={i ? 'table' : 'note'} s={14} />{t}</div>)}
            <div style={{marginLeft: 'auto', display: 'flex', gap: 20, paddingRight: 10}}>{['split-right', 'minimize', 'maximize', 'close'].map((n) => <Icono key={n} n={n} s={15} />)}</div>
          </div>
          <div style={{display: 'flex', gap: 4, padding: '13px 14px', fontSize: 13.5}}>{['Tabla', 'Kanban', 'Tarjetas', 'Calendario'].map((v, i) => <span key={v} style={{padding: '4px 12px', borderRadius: 7, background: i === 1 ? S.amberSoft : undefined, fontWeight: i === 1 ? 600 : 400, color: i === 1 ? S.ink : S.muted}}>{v}</span>)}</div>
        </div>
        {COLUMNS.map(([icon, color, name], i) => {
          const a = p(f, K.tab + 6 + i * 6, 34, E.llega);
          return (
            <div key={name} style={{position: 'absolute', left: column(i), top: 108, width: 234, height: 660, boxSizing: 'border-box', padding: 13, borderRadius: 12, background: S.side, opacity: a, transform: `translateY(${(1 - a) * 46}px)`, display: 'flex', alignItems: 'flex-start', gap: 8, fontFamily: UI, fontSize: 14.5, lineHeight: '22px', fontWeight: 600, color: S.ink}}>
              <span style={{paddingTop: 2}}><Icono n={icon} s={18} c={color} /></span><span style={{flex: 1}}>{name}</span><span style={{fontWeight: 500, color: S.faint}}>{[dropped ? 2 : 1, dropped ? 1 : 2, 1][i]}</span>
            </div>
          );
        })}
        <div style={{position: 'absolute', left: TARGET[0], top: TARGET[1], width: CARD.w, height: CARD.h, boxSizing: 'border-box', borderRadius: 10, border: '2px dashed #aeb7b2', opacity: p(f, K.grab + 6, 10) * (1 - p(f, K.drop, 6))}} />
        {/* El resto se vuelve tablero y solo queda la tarjeta. */}
        <div style={{position: 'absolute', inset: -1400, background: BOARD, opacity: alone, zIndex: 3}} />
        {CARDS.map(([title, tag, col, k, row], i) => {
          const start = K.fly + i * 7, a = p(f, start, 44, Easing.bezier(0.5, 0, 0.15, 1)), arc = Math.sin(a * Math.PI);
          const moving = i === 3 && f >= K.grab;
          const [tx, ty] = slot(col, k), y0 = WIN.head + 62 * (row + 1);
          if (f < start - 8) return null;
          return moving
            ? <Card key={title} title={title} tag={tag} x={cx} y={cy} r={swing} lift={lift} z={5} />
            : <Card key={title} title={title} tag={tag} x={mix(WIN.side + 6, tx, a)} y={mix(y0, ty, a) - arc * 54} w={mix(WIN.list - 12, CARD.w, a)} h={mix(62, CARD.h, a)} r={arc * 5} lift={arc} o={p(f, start - 8, 8)} z={2 + (arc > 0.02 ? 1 : 0)} />;
        })}
        <div style={{position: 'absolute', zIndex: 6}}><Cursor de={[1130, 560]} a={[from[0] + 150, from[1] + 46]} en={K.cursor} dur={34} clic={K.grab} sale={K.drop + 26} x={f >= K.grab ? cx + 150 : undefined} y={f >= K.grab ? cy + 46 : undefined} /></div>
      </Plane>
      <Sweep text={COPY.saved} start={SHEET.saved - SHEET.total} size={84} y={-372} end={2} />
      <Sweep text={COPY.kanban} start={K.title} size={84} y={-436} end={K.spot - 6} />
    </AbsoluteFill>
  );
};

const B = {route: 62, rise: 206, title: 226, gather: 306};
/** Notas del tablero: texto, color, sitio, tamaño, giro y cuándo llega su flecha. */
const NOTES: [string, string, [number, number, number, number], number, number][] = [
  ['Reikiavik', '#f7d999', [330, -230, 210, 130], -2, 84], ['Þingvellir', '#cfe3d8', [690, 60, 220, 140], 1.5, 124], ['Playa negra', '#f3cdc6', [1060, -200, 230, 140], -1, 164]];
const ARROWS: [string, string, number][] = [
  ['M112 -20C190 -40 230 -160 312 -166', 'M292 -182L314 -166L294 -150', B.route], ['M556 -160C650 -150 730 -80 776 38', 'M754 26L777 42L784 14', 104], ['M924 130C1010 130 1090 60 1140 -38', 'M1116 -26L1142 -42L1146 -12', 144]];
const DOTS = `radial-gradient(circle, rgba(29,33,31,.2) 1.3px, transparent 1.6px)`;
/** Escena 5: la tarjeta ya está en un tablero, y las flechas trazan la ruta. */
export const BoardScene: React.FC = () => {
  const f = useCurrentFrame();
  const O: [number, number] = [0, 0];
  const camera = pose(f, look(O, O, SPOT), [
    {at: 6, dur: 74, to: look(O, [230, -60], 2, [34, 0, -9]), ease: FLY},
    {at: 72, dur: 66, to: look(O, [690, -50], 1.9, [38, 0, -3])},
    {at: 124, dur: 74, to: look(O, [1040, -60], 1.9, [36, 0, 6])},
    {at: B.rise, dur: 62, to: look(O, [600, -10], 1.12, [0, 0, 0], [0, 80]), ease: FLY},
    {at: B.rise + 60, dur: 60, to: look(O, [600, -10], 1.15, [0, 0, 0], [0, 80]), ease: Easing.inOut(Easing.sin)},
  ]);
  const gather = p(f, B.gather, 46, Easing.bezier(0.6, 0, 0.3, 1));
  const night = p(f, B.gather + 4, 38);
  const stroke = (d: string, at: number, dur: number, color: string, w: number) => f < at ? null : <path d={d} pathLength={1} stroke={color} strokeWidth={w} strokeDasharray="1 1" strokeDashoffset={1 - p(f, at, dur)} />;
  const note = (at: number) => {const a = p(f, at, 26, E.salta); return {opacity: p(f, at, 8), scale: mix(0.55, 1, a)};};
  return (
    <AbsoluteFill>
      <AbsoluteFill style={{opacity: 1 - night, background: BOARD}}>
        <Plane pose={camera} anchor={[2400, 1800]} w={5000} h={3600} detail={1.5}>
          <div style={{position: 'absolute', inset: 0, backgroundImage: DOTS, backgroundSize: '30px 30px', opacity: p(f, 0, 30)}} />
          <div style={{position: 'absolute', left: 2400, top: 1800, color: S.ink, fontFamily: UI}}>
            <svg width={1} height={1} fill="none" strokeLinecap="round" strokeLinejoin="round" style={{position: 'absolute', overflow: 'visible'}}>
              {ARROWS.map(([line, tip, at]) => <React.Fragment key={at}>{stroke(line, at, 24, S.ink, 3.6)}{stroke(tip, at + 21, 7, S.ink, 3.6)}</React.Fragment>)}
              {f < B.gather && stroke('M1050 -200C1100 -260 1300 -262 1322 -150C1340 -40 1200 -28 1130 -34C1030 -44 1010 -150 1078 -218', 186, 30, '#b3402f', 5)}
            </svg>
            <Card title="Ruta por el sur" tag="ruta" x={-CARD.w / 2} y={-CARD.h / 2} />
            {NOTES.map(([t, bg, [x, y, w, h], r, at]) => {const {opacity, scale} = note(at); return <div key={t} style={{position: 'absolute', left: x, top: y, width: w, height: h, borderRadius: 8, background: bg, boxShadow: '0 14px 30px rgba(29,33,31,.13)', display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 29, fontWeight: 600, letterSpacing: '-0.02em', opacity, transform: `rotate(${r}deg) scale(${scale})`}}>{t}</div>;})}
            {(() => {const {opacity, scale} = note(B.rise + 4); return <div style={{position: 'absolute', left: 250, top: 96, width: 250, height: 84, boxSizing: 'border-box', padding: '0 18px', borderRadius: 12, background: '#fff', boxShadow: `0 0 0 1px ${S.line}, 0 14px 30px rgba(29,33,31,.1)`, display: 'flex', alignItems: 'center', gap: 14, opacity, transform: `scale(${scale})`}}><Icono n="export" s={30} /><div><div style={{fontSize: 20, lineHeight: '26px', fontWeight: 600}}>Billetes.pdf</div><div style={{fontSize: 15, color: S.muted}}>PDF</div></div></div>;})()}
            <div style={{position: 'absolute', left: 1196, top: -6, color: '#b3402f', fontSize: 30, fontWeight: 600, whiteSpace: 'nowrap', opacity: p(f, 206, 12), transform: `rotate(-5deg) translateY(${(1 - p(f, 206, 20, E.salta)) * 14}px)`}}>¡Marea alta!</div>
          </div>
        </Plane>
        <Sweep text={COPY.board} start={B.title} size={92} y={-404} end={B.gather} light />
      </AbsoluteFill>
      {/* El trazo rojo se recoge en un punto de luz: la IA de la escena siguiente. */}
      {f >= B.gather && <Spark x={mix(664, 0, gather)} y={mix(-60, 0, gather) - Math.sin(gather * Math.PI) * 190} size={mix(300, 1, p(f, B.gather, 24, E.llega))} heat={gather} />}
    </AbsoluteFill>
  );
};
/** El punto de luz: un aro rojo que se cierra y se enciende en verde. */
export const Spark: React.FC<{x: number; y: number; size: number; heat: number; o?: number}> = ({x, y, size, heat, o = 1}) => {
  const f = useCurrentFrame();
  const beat = 1 + 0.12 * Math.sin(f / 5);
  return (
    <div style={{position: 'absolute', left: '50%', top: '50%', opacity: o, transform: `translate(${x}px, ${y}px)`}}>
      <div style={{position: 'absolute', left: -size / 2, top: -size * 0.34, width: size, height: size * 0.68, borderRadius: '50%', border: '6px solid #d2573f', boxSizing: 'border-box', opacity: 1 - heat}} />
      <div style={{position: 'absolute', left: -190, top: -190, width: 380, height: 380, borderRadius: '50%', opacity: heat, transform: `scale(${beat})`, background: 'radial-gradient(circle, rgba(143,240,203,.75), rgba(47,174,131,.3) 26%, transparent 66%)'}} />
      <svg width={92} height={92} viewBox="-12 -12 24 24" style={{position: 'absolute', left: -46, top: -46, opacity: heat, transform: `scale(${heat * beat}) rotate(${f * 1.5}deg)`}}><path d="M0-10C1-2.500 2.500-1 10 0C2.500 1 1 2.500 0 10C-1 2.500-2.500 1-10 0C-2.500-1-1-2.500 0-10Z" fill="#f3fff9" /></svg>
    </div>
  );
};
