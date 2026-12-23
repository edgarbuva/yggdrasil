import React from 'react';
import {AbsoluteFill, Easing, Freeze, interpolateColors, useCurrentFrame} from 'remotion';
import {Casilla, Cursor, E, Icono, MONO, UI, mix, p, pulsa, teclea} from '../kit';
import {COPY, S, SHEET, VIEWS} from './config';
import {Paper} from './files';
import {Formula, LATEX} from './formula';
import {FLY, Plane, Rim, Sweep, Whip, look, pose} from './stage';
import {AppWindow, WIN} from './window';

const PINE = '#1d7a55', BROWN = '#875000';
const W = 1720, H = 800;
const TITLE = {size: 84, y: -442};

/** Una vista del bloque: entra y sale de lado, y el plano gira despacio mientras se lee. */
const View: React.FC<{from: number; to: number; tilt: number; first?: boolean; children: React.ReactNode}> = ({from, to, tilt, first, children}) => {
  const f = useCurrentFrame();
  if (f < from - 8 || f >= to + 4) return null;
  const x = (g: number) => (first ? 0 : 2100 * (1 - p(g, from - 8, 34, E.llega))) - 2200 * p(g, to - 14, 18, E.sale);
  const t = (f - from) / (to - from);
  return <Whip x={x}><Plane pose={{x: 0, y: 92, s: 0.985 + t * 0.03, rx: 4, ry: mix(tilt, tilt * 0.35, t), rz: tilt * -0.05}} anchor={[W / 2, H / 2]} w={W} h={H} detail={2}>{children}</Plane></Whip>;
};
/** Una ventana del bloque. `center`: nace del centro del cuadro en vez de subir. */
const Panel: React.FC<{x: number; y: number; w: number; h: number; icon: string; name: string; at: number; center?: boolean; children: React.ReactNode}> = ({x, y, w, h, icon, name, at, center, children}) => {
  const f = useCurrentFrame();
  const a = p(f, at, 34, E.llega);
  const dx = center ? (W / 2 - x - w / 2) * (1 - a) : 0, dy = center ? (H / 2 - 92 - y - h / 2) * (1 - a) : (1 - a) * 90;
  return (
    <div style={{position: 'absolute', left: x, top: y, width: w, height: h, opacity: p(f, at, 10), transform: `translate(${dx}px, ${dy}px) scale(${center ? mix(0.3, 1, a) : mix(0.92, 1, a)})`}}>
      <Rim turn={f + x * 0.2} o={0.75} radius={17} />
      <div style={{position: 'absolute', inset: 0, borderRadius: 15, overflow: 'hidden', background: S.canvas, color: S.ink, fontFamily: UI}}>
        <div style={{height: 50, boxSizing: 'border-box', display: 'flex', alignItems: 'center', gap: 10, padding: '0 20px', background: S.side, borderBottom: `1px solid ${S.line}`, fontSize: 21, fontWeight: 600}}><Icono n={icon} s={22} c={PINE} />{name}</div>
        <div style={{position: 'absolute', left: 0, right: 0, top: 50, bottom: 0}}>{children}</div>
      </div>
    </div>
  );
};

// Vista 1: la misma hoja, por bloques y en Markdown.
const B = {slash: 72, pick: 104, type: 112};
const ZOOM = 1.22;
const NEW_TASK = 'Avisar al banco';
const MENU: [string, string][] = [['task', 'Tareas'], ['table', 'Tabla']];
const Blocks: React.FC = () => {
  const f = useCurrentFrame();
  const typed = f < B.type ? '' : teclea(NEW_TASK, f, B.type, 2.4);
  const caret = (on: boolean) => <i style={{display: 'inline-block', width: 3, height: 30, marginLeft: 3, verticalAlign: -6, background: S.amber, opacity: on ? 1 : 0}} />;
  const line = (i: number): React.CSSProperties => {const a = p(f, 16 + i * 5, 26, E.llega); return {opacity: a, transform: `translateY(${(1 - a) * 18}px)`};};
  const picked = f >= B.pick;
  const menu = p(f, B.slash + 6, 14, E.salta) * (1 - p(f, B.pick + 3, 8));
  const row = (i: number, child: React.ReactNode, active = false) => <div key={i} style={{...line(i), position: 'relative', display: 'flex', alignItems: 'center', minHeight: 50, padding: '0 14px 0 52px', margin: '0 24px', borderRadius: 10, background: active ? S.amberSoft : undefined, fontSize: 27, whiteSpace: 'nowrap'}}>{active && <span style={{position: 'absolute', left: 14}}><Icono n="grip" s={24} c={S.faint} /></span>}{child}</div>;
  const task = (text: React.ReactNode, on: number) => <span style={{display: 'flex', alignItems: 'center', gap: 15, color: on ? S.faint : S.ink}}><Casilla on={on} s={26} />{text}</span>;
  const code = (i: number, mark: string, text: React.ReactNode, color = S.ink) => <div key={i} style={{...line(i), display: 'flex', gap: 22, height: 51, lineHeight: '51px', whiteSpace: 'pre'}}><span style={{width: 34, textAlign: 'right', color: '#a6aeaa'}}>{i + 1}</span><span><b style={{color: BROWN, fontWeight: 600}}>{mark}</b><span style={{color}}>{text}</span></span></div>;
  return (
    <>
      <Panel x={0} y={0} w={845} h={690} icon="note" name="Viaje a Islandia" at={4} center>
        <div style={{zoom: ZOOM, paddingTop: 28, display: 'flex', flexDirection: 'column', gap: 11}}>
          {row(0, <span style={{fontSize: 48, lineHeight: '62px', fontWeight: 700, letterSpacing: '-0.02em'}}>Viaje a Islandia</span>)}
          {row(1, <span>Diez días <b>sin prisa</b></span>)}
          {row(2, <span style={{fontSize: 35, fontWeight: 600}}>Antes de salir</span>)}
          {row(3, task('Reservar el coche', 1))}
          {row(4, task('Comprar gas', 0))}
          {row(5, f < B.slash ? <span style={{color: '#a6aeaa'}}>Escribe, o «/» para insertar</span> : picked ? task(<span>{typed}{caret(f < 168)}</span>, 0) : <span>{teclea('/ta', f, B.slash, 7)}{caret(true)}</span>, true)}
        </div>
        <div style={{position: 'absolute', zoom: ZOOM, left: 76, top: 398, width: 300, padding: 8, borderRadius: 14, background: S.canvas, boxShadow: `0 0 0 1px ${S.line}, 0 18px 50px rgba(29,33,31,.28)`, opacity: Math.min(1, menu), transform: `scale(${mix(0.9, 1, menu)})`, transformOrigin: '10% 0'}}>
          {MENU.map(([icon, name], i) => <div key={name} style={{display: 'flex', alignItems: 'center', gap: 14, height: 52, padding: '0 16px', borderRadius: 9, background: i ? undefined : S.amberSoft, fontSize: 25, fontWeight: i ? 400 : 600}}><Icono n={icon} s={26} />{name}</div>)}
        </div>
      </Panel>
      <Panel x={875} y={0} w={845} h={690} icon="code" name="Viaje a Islandia.md" at={8} center>
        <div style={{zoom: ZOOM, padding: '30px 30px 0 10px', fontFamily: MONO, fontSize: 25, letterSpacing: '-0.02em'}}>
          {code(0, '# ', 'Viaje a Islandia')}{code(1, '', '')}
          {code(2, '', <>Diez días <b style={{color: BROWN}}>**</b><b style={{fontWeight: 600}}>sin prisa</b><b style={{color: BROWN}}>**</b></>)}{code(3, '', '')}
          {code(4, '## ', 'Antes de salir')}
          {code(5, '- [x] ', 'Reservar el coche', S.muted)}{code(6, '- [ ] ', 'Comprar gas')}
          {f >= B.slash && code(7, picked ? '- [ ] ' : '', <>{picked ? typed : teclea('/ta', f, B.slash, 7)}{caret(f < 168)}</>)}
        </div>
      </Panel>
    </>
  );
};

// Vista 2: tabla, gráfico, diagrama y fórmula.
const COSTS: [string, number, string][] = [['Vuelos', 420, S.amber], ['Coche', 640, '#3a94cf'], ['Tienda', 85, S.sprout], ['Comida', 310, '#a06bbd']];
const Data: React.FC = () => {
  const f = useCurrentFrame() - VIEWS.data;
  const draw = (at: number, dur = 20) => ({pathLength: 1, strokeDasharray: 1, strokeDashoffset: 1 - p(f, at, dur)});
  const pop = (at: number, x: number, y: number) => {const a = p(f, at, 20, E.salta); return {opacity: p(f, at, 6), transform: `translate(${x}px, ${y}px) scale(${mix(0.6, 1, a)})`};};
  const node = (at: number, x: number, y: number, text: string, color: string, diamond = false) => (
    <g style={pop(at, x, y)}>{diamond ? <path d="M0 -52 88 0 0 52 -88 0z" fill={color} stroke={S.ink} strokeWidth={2} strokeLinejoin="round" /> : <rect x={-74} y={-31} width={148} height={62} rx={11} fill={color} stroke={S.ink} strokeWidth={2} />}<text textAnchor="middle" y={8} fontSize={23} fontWeight={600} fill={S.ink}>{text}</text></g>
  );
  const cell: React.CSSProperties = {flex: 1, padding: '0 24px', display: 'flex', alignItems: 'center'};
  const CODE: [string, string][] = [['flowchart LR', ''], ['  Salida --> ', '¿Nieva?'], ['  ¿Nieva? -->|Sí| ', 'Cadenas'], ['  ¿Nieva? -->|No| ', 'Ruta 1']];
  const w = 845, h = 380, at = VIEWS.data;
  return (
    <>
      <Panel x={0} y={-20} w={w} h={h} icon="table" name="Tabla" at={at}>
        <div style={{margin: '22px 28px', borderRadius: 11, boxShadow: `0 0 0 1.5px ${S.lineStrong}`, overflow: 'hidden', fontSize: 26}}>
          {[['Concepto', 'Coste'] as [string, string], ...COSTS.map(([n, v]) => [n, `${v} €`] as [string, string])].map(([a, b], i) => <div key={a} style={{display: 'flex', height: 56, background: i ? undefined : S.side, fontWeight: i ? 400 : 600, borderTop: i ? `1px solid ${S.line}` : undefined, opacity: p(f, 12 + i * 7, 16)}}><span style={{...cell, borderRight: `1px solid ${S.line}`}}>{a}</span><span style={{...cell, justifyContent: 'flex-end', fontVariantNumeric: 'tabular-nums'}}>{b}</span></div>)}
        </div>
      </Panel>
      <Panel x={875} y={-20} w={w} h={h} icon="chart" name="Gráfico de barras" at={at + 7}>
        <div style={{position: 'absolute', left: 50, right: 50, top: 20, bottom: 20, display: 'flex', alignItems: 'flex-end', gap: 44}}>
          {COSTS.map(([n, v, color], i) => {const a = p(f, 26 + i * 7, 40, E.llega); return <div key={n} style={{flex: 1, textAlign: 'center', fontSize: 23}}><div style={{fontWeight: 600, marginBottom: 6, opacity: a, fontVariantNumeric: 'tabular-nums'}}>{Math.round(v * a)}</div><div style={{height: 196 * (v / 640) * a, borderRadius: '9px 9px 0 0', background: color}} /><div style={{paddingTop: 8, borderTop: `2px solid ${S.lineStrong}`, color: S.muted}}>{n}</div></div>;})}
        </div>
      </Panel>
      <Panel x={0} y={390} w={w} h={h} icon="code" name="Diagrama Mermaid" at={at + 14}>
        <div style={{position: 'absolute', left: 24, top: 64, fontFamily: MONO, fontSize: 18, lineHeight: '46px', letterSpacing: '-0.05em', whiteSpace: 'pre'}}>{CODE.map(([a, b], i) => <div key={i} style={{opacity: p(f, 24 + i * 6, 14), color: i ? S.ink : BROWN}}>{a}<span style={{color: PINE}}>{b}</span></div>)}</div>
        <svg width={560} height={330} viewBox="0 0 560 330" style={{position: 'absolute', right: 0, top: 0, fontFamily: UI}}>
          <defs><marker id="tip" viewBox="0 0 10 10" refX={8} refY={5} markerWidth={7} markerHeight={7} orient="auto"><path d="M1 1 9 5 1 9" fill="none" stroke={S.ink} strokeWidth={1.8} /></marker></defs>
          {[['M154 165H190', 52], ['M282 118C296 70 330 70 372 70', 66], ['M282 212C296 260 330 260 372 260', 72]].map(([d, k]) => <path key={d} d={d as string} fill="none" stroke={S.ink} strokeWidth={2.4} markerEnd={p(f, k as number, 20) > 0.95 ? 'url(#tip)' : undefined} {...draw(k as number)} />)}
          {node(44, 80, 165, 'Salida', '#e6eae8')}{node(56, 284, 165, '¿Nieva?', '#f7dfae', true)}{node(80, 454, 70, 'Cadenas', '#cfe3f1')}{node(86, 454, 260, 'Ruta 1', '#cfe6d9')}
          {[['Sí', 326, 58, 78], ['No', 326, 290, 84]].map(([t, x, y, k]) => <text key={t} x={x} y={y} fontSize={21} fill={S.muted} textAnchor="middle" opacity={p(f, k as number, 12)}>{t}</text>)}
        </svg>
      </Panel>
      <Panel x={875} y={390} w={w} h={h} icon="sigma" name="Fórmula en LaTeX" at={at + 21}>
        <div style={{position: 'absolute', left: 0, right: 0, top: 24, textAlign: 'center', fontFamily: MONO, fontSize: 24, letterSpacing: '-0.03em', color: S.muted, whiteSpace: 'pre'}}>{f < 34 ? ' ' : teclea(LATEX, f, 34, 1)}</div>
        <div style={{position: 'absolute', left: 0, right: 0, top: 76, bottom: 0, display: 'flex', alignItems: 'center', justifyContent: 'center', clipPath: `inset(0 ${100 - 100 * p(f, 84, 34)}% 0 0)`}}><Formula size={84} /></div>
      </Panel>
    </>
  );
};

// Vista 3: el mapa de hojas y el diagrama de los archivos SQL.
const NODES: [string, number, number, number, string][] = [
  ['Viaje a Islandia', 280, 310, 25, S.amber], ['Ruta por el sur', 440, 180, 17, S.sprout], ['Seguro de viaje', 130, 180, 14, '#3a94cf'], ['Billetes', 105, 420, 14, '#3a94cf'], ['Presupuesto', 415, 470, 17, '#a06bbd'], ['Ideas', 265, 585, 13, S.sprout],
  ['', 340, 80, 9, S.sprout], ['', 505, 95, 8, S.sprout], ['', 500, 300, 9, S.amber], ['', 55, 290, 8, '#3a94cf'], ['', 215, 100, 8, '#3a94cf'], ['', 490, 590, 9, '#a06bbd'], ['', 120, 575, 8, S.sprout],
];
const EDGES = [[0, 1], [0, 2], [0, 3], [0, 4], [0, 5], [1, 6], [1, 7], [1, 8], [2, 9], [2, 10], [4, 11], [4, 5], [5, 12], [3, 9], [6, 10], [0, 8]];
const TABLES: {name: string; file: string; color: string; x: number; y: number; rows: [string, string, string][]}[] = [
  {name: 'viajeros', file: 'viajeros.sql', color: '#ee9f2a', x: 14, y: 90, rows: [['key', 'id', 'int'], ['', 'nombre', 'text'], ['', 'correo', 'text']]},
  {name: 'reservas', file: 'reservas.sql', color: '#3a94dd', x: 316, y: 356, rows: [['key', 'id', 'int'], ['link', 'viajero_id', 'int'], ['', 'vuelo', 'text'], ['', 'salida', 'date']]},
  {name: 'pagos', file: 'pagos.sql', color: '#3fa669', x: 618, y: 90, rows: [['key', 'id', 'int'], ['link', 'reserva_id', 'int'], ['', 'importe', 'numeric']]},
];
const CARD = {w: 256, head: 50, row: 44}, TREE = 226;
const Links: React.FC = () => {
  const f = useCurrentFrame() - VIEWS.links;
  const at = VIEWS.links;
  const place = (i: number): [number, number] => [NODES[i][1] + Math.sin(f / 40 + i * 1.9) * 5, NODES[i][2] + Math.cos(f / 46 + i * 2.3) * 5];
  const rowY = (t: number, r: number) => TABLES[t].y + CARD.head + CARD.row * (r + 0.5);
  const lines = [`M${316} ${rowY(1, 1)}C280 ${rowY(1, 1)} 306 ${rowY(0, 0)} 270 ${rowY(0, 0)}`, `M618 ${rowY(2, 1)}C582 ${rowY(2, 1)} 608 ${rowY(1, 0)} 572 ${rowY(1, 0)}`];
  return (
    <>
      <Panel x={0} y={0} w={570} h={740} icon="graph" name="Mapa de hojas" at={at}>
        <svg width={570} height={690} style={{position: 'absolute', left: 0, top: 0, fontFamily: UI}}>
          {EDGES.map(([a, b], i) => {const [x1, y1] = place(a), [x2, y2] = place(b), t = p(f, 22 + i * 3, 22); return <line key={i} x1={x1} y1={y1} x2={mix(x1, x2, t)} y2={mix(y1, y2, t)} stroke={a === 0 ? S.amber : 'rgba(29,33,31,.28)'} strokeWidth={a === 0 ? 3 : 2} opacity={t ? 1 : 0} />;})}
          {NODES.map(([name, , , r, color], i) => {const [x, y] = place(i), a = p(f, 14 + i * 4, 24, E.salta); return <g key={i} transform={`translate(${x} ${y})`}>{i === 0 && <circle r={(r + 7) * a} fill={S.amber} opacity={0.3} />}<circle r={r * a} fill={color} />{name && <text y={r + 28} textAnchor="middle" fontSize={i ? 21 : 24} fontWeight={i ? 500 : 700} fill={S.ink} stroke="#fff" strokeWidth={5} paintOrder="stroke" opacity={p(f, 26 + i * 4, 14)}>{name}</text>}</g>;})}
        </svg>
      </Panel>
      <Panel x={600} y={0} w={1120} h={740} icon="table" name="Diagrama SQL" at={at + 8}>
        <div style={{position: 'absolute', left: 0, top: 0, bottom: 0, width: TREE, boxSizing: 'border-box', padding: '20px 12px', background: S.side, borderRight: `1px solid ${S.line}`, fontSize: 21}}>
          <div style={{display: 'flex', alignItems: 'center', gap: 10, height: 44, fontWeight: 600}}><Icono n="folder-open" s={24} />datos</div>
          {TABLES.map(({file, color}, i) => <div key={file} style={{display: 'flex', alignItems: 'center', gap: 10, height: 46, paddingLeft: 18, borderRadius: 9, background: `rgba(229,163,61,${0.24 * Math.sin(p(f, 22 + i * 10, 34) * Math.PI)})`}}><Icono n="lang-sql" s={23} c={color} />{file}</div>)}
        </div>
        <div style={{position: 'absolute', left: TREE, top: 0, right: 0, bottom: 0, backgroundImage: 'radial-gradient(circle, rgba(29,33,31,.17) 1.6px, transparent 2px)', backgroundSize: '30px 30px'}}>
          <svg width={894} height={690} style={{position: 'absolute', left: 0, top: 0}}>
            {lines.map((d, i) => {const t = p(f, 84 + i * 16, 26); return <g key={i} opacity={t ? 1 : 0}><path d={d} fill="none" stroke={PINE} strokeWidth={4} pathLength={1} strokeDasharray={1} strokeDashoffset={1 - t} />{t > 0 && t < 1 && <path d={d} fill="none" stroke={S.mint} strokeWidth={9} strokeLinecap="round" pathLength={1} strokeDasharray="0.08 2" strokeDashoffset={-t * 0.92} />}</g>;})}
          </svg>
          {TABLES.map(({name, file, color, x, y, rows}, i) => {
            // La tarjeta sale de la fila de su archivo.
            const a = p(f, 24 + i * 10, 40, E.llega), dx = -TREE + 20 - x, dy = 66 + i * 46 - y;
            const lit = (r: number) => (i === 1 && r === 1) || (i === 0 && r === 0) ? p(f, 106, 14) : (i === 2 && r === 1) || (i === 1 && r === 0) ? p(f, 122, 14) : 0;
            return (
              <div key={name} style={{position: 'absolute', left: x, top: y, width: CARD.w, opacity: p(f, 24 + i * 10, 10), transform: `translate(${dx * (1 - a)}px, ${dy * (1 - a)}px) scale(${mix(0.35, 1, a)})`, transformOrigin: '0 0', borderRadius: 12, overflow: 'hidden', background: S.canvas, boxShadow: `0 0 0 1px ${S.line}, 0 8px 24px rgba(29,33,31,.14)`, borderTop: `5px solid ${color}`, boxSizing: 'border-box', fontSize: 20}}>
                <div style={{height: CARD.head - 5, display: 'flex', alignItems: 'center', gap: 9, padding: '0 14px', borderBottom: `1px solid ${S.line}`, boxSizing: 'border-box'}}><Icono n="lang-sql" s={21} c={color} /><b style={{flex: 1, fontSize: 21, fontWeight: 600}}>{name}</b><span style={{fontSize: 15, color: S.faint}}>{file}</span></div>
                {rows.map(([icon, n, type], r) => <div key={n} style={{height: CARD.row, display: 'flex', alignItems: 'center', gap: 9, padding: '0 14px', background: `rgba(47,174,131,${0.2 * lit(r)})`}}><span style={{width: 20}}>{icon && <Icono n={icon} s={20} c={icon === 'key' ? BROWN : S.muted} />}</span><span style={{flex: 1}}>{n}</span><span style={{fontFamily: MONO, fontSize: 17, color: S.faint}}>{type}</span></div>)}
              </div>
            );
          })}
        </div>
      </Panel>
    </>
  );
};

// Vista 4: la misma ventana en vista simple y en avanzada, y el filtro por estado.
const L = {cursor: 22, click: 54, morph: 57, zoom: 92, second: 116, filter: 150};
const SIMPLE = 264, SPLIT = WIN.side + WIN.list, MID: [number, number] = [WIN.w / 2, WIN.h / 2];
const TREE_ROWS: [string, string, number][] = [['folder-open', 'Lecturas', 0], ['note', 'Pendientes', 1], ['folder-open', 'Recetas', 0], ['note', 'Pan de centeno', 1], ['note', 'Sopa de miso', 1], ['note', 'Huerto', 0], ['note', 'Ideas', 0], ['note', 'Viaje a Islandia', 0]];
const WAITING: [string, string, string][] = [['Seguro de viaje', 'Comparar coberturas para la nieve', '5 h'], ['Huerto', 'Sembrar los tomates en febrero', '4 d']];
const Layout: React.FC = () => {
  const f = useCurrentFrame() - VIEWS.layout;
  const t = p(f, L.morph, 34, Easing.bezier(0.5, 0, 0.15, 1));
  const left = mix(SIMPLE, SPLIT, t);
  const only = p(f, L.filter + 3, 18);
  const camera = pose(f, look(MID, [640, 0], 1.22, [5, 12, -0.6], [0, -352]), [
    {at: 0, dur: 96, to: look(MID, [640, 0], 1.25, [5, 4, -0.2], [0, -352]), ease: Easing.out(Easing.sin)},
    {at: L.zoom, dur: 52, to: look(MID, [330, 0], 1.95, [5, -9, 0.5], [0, -348]), ease: FLY},
    {at: L.zoom + 40, dur: 110, to: look(MID, [330, 0], 2, [4, -5, 0.3], [0, -348]), ease: Easing.inOut(Easing.sin)},
  ]);
  const app = <Freeze frame={SHEET.total - 1}><AppWindow hot={0} tilt={0} /></Freeze>;
  const choice = p(f, 6, 30, E.salta) * (1 - p(f, L.zoom - 4, 16));
  const card = (name: string, about: string, columns: number[], on: number) => (
    <div style={{width: 300, padding: 16, borderRadius: 20, background: S.canvas, color: S.ink, boxShadow: `inset 0 0 0 ${2 + on * 2}px ${interpolateColors(on, [0, 1], ['#ccd2cf', S.amber])}, 0 24px 60px rgba(0,0,0,.45)`}}>
      <div style={{display: 'flex', gap: 6, height: 92, padding: 8, boxSizing: 'border-box', borderRadius: 12, background: '#eceeed'}}>{columns.map((w, i) => <i key={i} style={{width: w || undefined, flex: w ? undefined : 1, borderRadius: 6, background: w ? '#d5dad7' : S.canvas}} />)}</div>
      <div style={{marginTop: 12, fontSize: 25, lineHeight: '32px', fontWeight: 600}}>{name}</div><div style={{fontSize: 20, lineHeight: '26px', color: S.muted}}>{about}</div>
    </div>
  );
  const on = p(f, L.click + 2, 8);
  return (
    <>
      <Plane pose={camera} anchor={MID} w={WIN.w} h={WIN.h}>
        <Rim turn={f + 500} o={1} />
        <div style={{position: 'absolute', inset: 0, borderRadius: 13, overflow: 'hidden', background: S.canvas, color: S.ink, fontFamily: UI}}>
          <div style={{position: 'absolute', left, right: 0, top: 0, bottom: 0, overflow: 'hidden'}}><div style={{position: 'absolute', left: -SPLIT, top: 0, width: SPLIT + WIN.w - left, height: WIN.h}}>{app}</div></div>
          <div style={{position: 'absolute', left: 0, width: left, top: 0, bottom: 0, overflow: 'hidden'}}>
            <div style={{position: 'absolute', left: 0, top: 0, width: WIN.w, height: WIN.h, opacity: p(f, L.morph, 14)}}>{app}</div>
            <div style={{position: 'absolute', left: 0, top: 0, width: SIMPLE, height: WIN.h, boxSizing: 'border-box', padding: '0 8px', background: S.side, borderRight: `1px solid ${S.line}`, opacity: 1 - p(f, L.morph + 2, 16), fontSize: 14}}>
              <div style={{display: 'flex', alignItems: 'center', gap: 8, height: 44, padding: '0 8px', fontWeight: 700}}><Icono n="vault" s={18} c={BROWN} />Bitácora</div>
              <div style={{display: 'flex', alignItems: 'center', gap: 8, height: 32, padding: '0 8px', margin: '6px 0 12px', borderRadius: 7, background: 'rgba(29,33,31,.06)', color: S.muted}}><Icono n="search" s={15} />Buscar</div>
              {TREE_ROWS.map(([icon, name, deep], i) => <div key={name} style={{display: 'flex', alignItems: 'center', gap: 9, height: 32, padding: `0 8px 0 ${8 + deep * 22}px`, borderRadius: 7, background: i === 7 ? 'rgba(229,163,61,.26)' : undefined, fontWeight: i === 7 ? 600 : 400}}><Icono n={icon} s={16} />{name}</div>)}
            </div>
            {/* El filtro: solo quedan las hojas en espera. */}
            <div style={{position: 'absolute', left: 13, top: 281, width: WIN.side - 26, height: 27, borderRadius: 6, background: S.amberSoft, opacity: only}} />
            <div style={{position: 'absolute', left: WIN.side, top: 0, width: WIN.list - 1, height: WIN.h, background: S.canvas, opacity: only}}>
              <div style={{height: WIN.head, boxSizing: 'border-box', padding: '0 14px', display: 'flex', alignItems: 'center', gap: 8, fontSize: 14, fontWeight: 600, borderBottom: `1px solid ${S.line}`}}><Icono n="status-waiting" s={15} c={S.muted} />En espera</div>
              {WAITING.map(([a, b, c], i) => {const u = p(f, L.filter + 5 + i * 6, 24, E.llega); return <div key={a} style={{height: 62, boxSizing: 'border-box', padding: '10px 14px', display: 'flex', gap: 10, borderBottom: `1px solid ${S.line}`, opacity: u, transform: `translateY(${(1 - u) * 26}px)`}}><Icono n="note" s={17} /><div style={{flex: 1, minWidth: 0}}><div style={{display: 'flex', fontSize: 14, lineHeight: '20px', fontWeight: 600}}><span style={{flex: 1}}>{a}</span><span style={{fontSize: 12, fontWeight: 400, color: S.faint}}>{c}</span></div><div style={{fontSize: 12.5, lineHeight: '19px', color: S.muted, whiteSpace: 'nowrap'}}>{b}</div></div></div>;})}
            </div>
          </div>
          {f >= L.second && <Cursor de={[430, 380]} a={[92, 291]} en={VIEWS.layout + L.second} dur={28} clic={VIEWS.layout + L.filter} sale={VIEWS.layout + L.filter + 40} />}
        </div>
      </Plane>
      <div style={{position: 'absolute', left: '50%', top: '50%', width: 0, height: 0, fontFamily: UI}}>
        <div style={{position: 'absolute', left: 60, top: 150, display: 'flex', gap: 20, opacity: Math.min(1, Math.max(0, choice)), transform: `translateY(${(1 - choice) * 60}px)`}}>
          {card('Vista simple', 'El árbol de la rama y la hoja.', [70, 0], 1 - on)}
          <div style={{transform: `scale(${1 - pulsa(f, L.click)})`}}>{card('Vista avanzada', 'Todas las ramas y una lista de hojas.', [48, 70, 0], on)}</div>
        </div>
        <div style={{position: 'absolute', left: 0, top: 0, transform: 'scale(1.7)', transformOrigin: '0 0'}}><Cursor de={[60, 20]} a={[330, 165]} en={VIEWS.layout + L.cursor} dur={30} clic={VIEWS.layout + L.click} sale={VIEWS.layout + L.click + 26} /></div>
      </div>
    </>
  );
};

// Vista 5: el resto de funciones, y lo que ocupa en memoria.
const MORE: [string, string][][] = [
  [['monitor', 'Diapositivas'], ['undo-time', 'Historial'], ['calendar', 'Diario'], ['comment', 'Comentarios'], ['bookmark', 'Marcadores'], ['focus', 'Modo foco'], ['link', 'Menciones']],
  [['export', 'PDF, Word y HTML'], ['pencil', 'Dibujo a mano'], ['mic', 'Grabar audio'], ['copy', 'Plantillas'], ['spark', 'Plugins'], ['hash', 'Etiquetas'], ['eye', 'Vista previa']],
  [['key', 'Bloqueo con contraseña'], ['moon', 'Temas propios'], ['plus', 'Captura rápida'], ['footnote', 'Notas al pie'], ['outline', 'Esquema'], ['table', 'Bases'], ['clock', 'Diario continuo']],
  [['search', 'Memorias'], ['split-right', 'Espacios de trabajo'], ['quote', 'Referencias de bloque'], ['shuffle', 'Hoja al azar'], ['list', 'Propiedades'], ['graph', 'Hojas parecidas'], ['note', 'Tipos']],
];
const ROWS = [-404, -276, 276, 404];
const More: React.FC = () => {
  const f = useCurrentFrame() - VIEWS.more;
  const gone = p(f, VIEWS.ram - VIEWS.more - 8, 24, E.sale);
  return (
    <AbsoluteFill style={{transform: `scale(${1 + f * 0.0002 + gone * 0.25})`, opacity: p(f, 3, 9) * (1 - gone)}}>
      {MORE.map((row, r) => (
        <div key={r} style={{position: 'absolute', left: '50%', top: '50%', display: 'flex', gap: 22, whiteSpace: 'nowrap', transform: `translate(-50%, -50%) translate(${(r % 2 ? 1 : -1) * (90 - f * 1.5 - 900 * (1 - p(f, r * 3 + 2, 44, E.llega)))}px, ${ROWS[r]}px)`}}>
          {row.map(([icon, name]) => <div key={name} style={{display: 'flex', alignItems: 'center', gap: 16, height: 92, padding: '0 30px 0 26px', borderRadius: 20, background: '#141a18', boxShadow: 'inset 0 0 0 1.5px rgba(143,240,203,.2)', color: S.text, fontFamily: UI, fontSize: 31, fontWeight: 500}}><Icono n={icon} s={36} c={S.mint} w={1.6} />{name}</div>)}
        </div>
      ))}
    </AbsoluteFill>
  );
};
const Ram: React.FC = () => {
  const f = useCurrentFrame() - VIEWS.ram;
  const a = p(f, 0, 34, E.llega), out = p(f, 146, 14, E.sale);
  return (
    <AbsoluteFill style={{alignItems: 'center', justifyContent: 'center', fontFamily: UI, color: S.text, textAlign: 'center', opacity: p(f, 0, 10) * (1 - p(f, 148, 11)), transform: `scale(${mix(0.8, 1, a) * (1 + f * 0.0003) * (1 - out * 0.8)})`}}>
      <div style={{fontSize: 62, lineHeight: '76px', fontWeight: 500, letterSpacing: '-0.03em'}}>Así de ligero</div>
      <div style={{fontSize: 290, lineHeight: '300px', fontWeight: 700, letterSpacing: '-0.055em', fontVariantNumeric: 'tabular-nums', background: `linear-gradient(100deg, ${S.sprout}, ${S.mint} 45%, ${S.amber})`, WebkitBackgroundClip: 'text', color: 'transparent', padding: '0 30px'}}>{Math.round(COPY.ram * p(f, 2, 40, E.llega))} MB</div>
      <div style={{fontSize: 62, lineHeight: '76px', fontWeight: 500, letterSpacing: '-0.03em'}}>de RAM</div>
      <div style={{marginTop: 44, fontSize: 26, lineHeight: '34px', color: '#a9b5b0', opacity: p(f, 22, 20)}}>{COPY.ramNote}</div>
    </AbsoluteFill>
  );
};

/** Bloque de funciones: el archivo de la escena anterior se abre en ventanas, y al final todo vuelve a él. */
export const FeaturesScene: React.FC = () => {
  const f = useCurrentFrame();
  const opened = p(f, 3, 16), back = p(f, VIEWS.end - 23, 21, E.salta);
  const paper = f < 30 ? 1 - opened : back;
  const slide = (g: number) => 2100 * (1 - p(g, VIEWS.layout - 8, 34, E.llega)) - 3400 * p(g, VIEWS.more - 16, 20, E.sale); // Más recorrido: esta ventana está ampliada.
  const title = (text: string, from: number, to: number, start = 8) => f >= from && f < to + 4 && <Sweep text={text} start={from + start} step={1.1} size={TITLE.size} y={TITLE.y} end={to - 14} />;
  return (
    <AbsoluteFill>
      <View from={VIEWS.blocks} to={VIEWS.data} tilt={7} first><Blocks /></View>
      <View from={VIEWS.data} to={VIEWS.links} tilt={-7}><Data /></View>
      <View from={VIEWS.links} to={VIEWS.layout} tilt={7}><Links /></View>
      {f >= VIEWS.layout - 8 && f < VIEWS.more + 4 && <Whip x={slide}><Layout /></Whip>}
      {f >= VIEWS.more - 6 && f < VIEWS.ram + 18 && <><More /><Sweep text={COPY.more} start={VIEWS.more + 6} size={170} end={VIEWS.ram - 12} /></>}
      {f >= VIEWS.ram && <Ram />}
      {title(COPY.blocks, VIEWS.blocks, VIEWS.data)}{title(COPY.data, VIEWS.data, VIEWS.links)}{title(COPY.links, VIEWS.links, VIEWS.layout)}{title(COPY.layout, VIEWS.layout, VIEWS.more)}
      {paper > 0 && <div style={{position: 'absolute', left: '50%', top: '50%', width: 250, height: 310, opacity: Math.min(1, paper * 1.5), transform: `translate(-50%, -50%) scale(${f < 30 ? 1 + opened * 0.8 : mix(0.4, 1, back)})`}}><Rim turn={860 + (f < 30 ? f : f - VIEWS.end)} o={0.25} /><Paper name="Viaje a Islandia" ext=".md" icon="note" /></div>}
    </AbsoluteFill>
  );
};
