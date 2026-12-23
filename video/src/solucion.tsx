import React from 'react';
import {Easing, interpolateColors, useCurrentFrame} from 'remotion';
import {C, T} from './config';
import {Barra, Camara, Casilla, Cursor, E, Entra, Grupo, Icono, MONO, NOTA, Tarea, Titular, UI, V, VALTA, Ventana, caja, deriva, mix, p, pulsa, teclea, useAlto} from './kit';
import {DentroIzq, Mitad} from './problema';

const GOLPE = 30;
const RAYOS = [[480, 146, 480, 118], [456, 148, 440, 126], [504, 148, 520, 126], [480, 480, 480, 508], [456, 478, 440, 500], [504, 478, 520, 500]];
export const Union: React.FC = () => {
  const f = useCurrentFrame();
  const alto = useAlto();
  const ir = p(f, 0, GOLPE, Easing.bezier(0.45, 0, 0.85, 0.55));
  const choque = f < GOLPE ? 0 : Math.exp(-(f - GOLPE) / 7) * Math.cos((f - GOLPE) / 2.6);
  const claro = p(f, GOLPE, 22, E.llega);
  const rayo = p(f, GOLPE, 14, E.llega);
  const apaga = p(f, GOLPE + 12, 12);
  const borra = p(f, 52, 22);
  return (
    <>
      <div style={{position: 'absolute', left: 0, width: 960, top: -400, height: 1340, background: C.lado, clipPath: `circle(${claro * (alto ? 760 : 620)}px at 480px 713px)`}} />
      <Camara k={[[0, 1.08, 480, 313], [GOLPE, 1.08, 480, 313], [GOLPE + 26, 1, 480, 313]]}><Grupo s={alto ? NOTA : 1}>
        <div style={{position: 'absolute', inset: 0, transform: `scale(${1 - choque * 0.03}, ${1 + choque * 0.03})`, transformOrigin: '480px 313px'}}>
          <div style={{position: 'absolute', left: 280, top: 158, width: 400, height: 310, borderRadius: 14, opacity: p(f, 60, 24), boxShadow: `0 0 0 1px ${C.linea}, 0 24px 60px rgba(29,33,31,.18)`}} />
          <Mitad lado="I" x={mix(alto ? -10 : -230, 280, ir) - Math.abs(choque) * 5} r={(1 - ir) * -14} sombra={f < GOLPE} />
          <Mitad lado="D" x={mix(alto ? 770 : 990, 480, ir) + Math.abs(choque) * 5} r={(1 - ir) * 14} sombra={f < GOLPE} />
          {/* Los símbolos se borran y la nota queda entera, por bloques. */}
          <div style={{position: 'absolute', left: 280, top: 158, width: 400, height: 310, borderRadius: 14, overflow: 'hidden', background: '#fff', color: C.tinta, clipPath: `inset(0 ${(1 - borra) * 200}px 0 0)`, opacity: f >= 52 ? 1 : 0}}><DentroIzq /></div>
        </div>
        <div style={{position: 'absolute', left: mix(478, 678, borra), top: 158, width: 4, height: 310, background: C.brote, opacity: f < GOLPE ? 0 : 1 - p(f, 68, 8)}} />
        <svg width={960} height={540} fill="none" stroke={C.brote} strokeWidth={5} strokeLinecap="round" style={{position: 'absolute', left: 0, top: 0, opacity: f < GOLPE ? 0 : 1 - apaga}}>
          {RAYOS.map(([x, y, u, v], i) => <path key={i} d={`M${mix(x, u, apaga)} ${mix(y, v, apaga)}L${mix(x, u, rayo)} ${mix(y, v, rayo)}`} />)}
        </svg>
      </Grupo></Camara>
      <Titular t={T.union} top={40} en={0} sale={80} c={interpolateColors(p(f, GOLPE + (alto ? 2 : 0), 2), [0, 1], [C.texto, C.tinta])} />
    </>
  );
};

const Fila: React.FC<{i: string; n: string; on?: number}> = ({i, n, on = 0}) => (
  <div style={{display: 'flex', alignItems: 'center', gap: 8, height: 30, padding: '0 8px', borderRadius: 7, fontSize: 13, whiteSpace: 'nowrap', fontWeight: on > 0.5 ? 600 : 400, background: `rgba(229,163,61,${on * 0.3})`}}><Icono n={i} s={15} /><span>{n}</span></div>
);
export const Bloques: React.FC = () => {
  const f = useCurrentFrame();
  const alto = useAlto();
  const t = p(f, 0, 24, E.suave);
  const r = caja({x: 280, y: 158, w: 400, h: 310}, alto ? VALTA : V, t);
  const zm = alto ? 1.2 : 1, zd = alto ? 1.15 : 1;
  const q = p(f, 108, 11, E.sale);
  const CLIC = 70, NUEVA = 80, GUARDA = 98;
  const nueva = 'Avisar al banco';
  const late = Math.max(0, 1 - Math.abs(f - GUARDA - 5) / 9);
  return (
    <>
      <Camara k={[[0, 1, 480, 300], [28, 1, 480, 300], [58, 1.1, 360, 320], [74, 1.1, 360, 320], [100, 1, 480, 300]]}>
        <Grupo s={alto ? mix(NOTA, 1, t) : 1}><Ventana c={r}><div style={{zoom: alto ? mix(1, 1.3, t) : 1}}>
          <div style={{height: 40 * t, overflow: 'hidden', opacity: t}}><Barra l="Viaje a Islandia" r={f > NUEVA && f < GUARDA ? 'Guardando…' : 'Guardado'} o={1 - q} /></div>
          <div style={{height: mix(72, 56, t), background: C.bosque, opacity: 1 - q, transform: `translateY(${-q * 8}px)`}} />
          <div style={{padding: `${mix(20, 16, t)}px 0 0 ${mix(22, 34, t)}px`, display: 'flex', flexDirection: 'column', gap: mix(14, 10, t), opacity: 1 - q}}>
            <div style={{fontSize: mix(22, 28, t), lineHeight: `${mix(28, 34, t)}px`, fontWeight: 700}}>Viaje a Islandia</div>
            <div style={{fontSize: mix(16, 18, t), lineHeight: '22px', fontWeight: 600}}>Antes de salir</div>
            <Tarea t="Reservar el coche" on={1} size={16} /><Tarea t="Descargar los mapas" on={1} size={16} /><Tarea t="Comprar gas" size={16} />
            {f < NUEVA
              ? <div style={{fontSize: 18, lineHeight: '24px', color: C.suave, opacity: p(f, 24, 4)}}>{f < 32 ? '' : teclea('/ta', f, 32, 5)}<Punto f={f} /></div>
              : <div style={{display: 'flex', alignItems: 'center', gap: 9, fontSize: 16, lineHeight: '20px', whiteSpace: 'nowrap'}}><Casilla on={0} /><span>{teclea(nueva, f, NUEVA + 2, 1)}<Punto f={f} /></span></div>}
          </div>
        </div></Ventana></Grupo>
        <Entra en={46} dur={20} sale={CLIC + 2} y={-10} style={{position: 'absolute', zoom: zm, left: alto ? 214 / zm : 250, top: alto ? 444 / zm : 424, width: 170, padding: 6, borderRadius: 11, background: '#fff', boxShadow: `0 0 0 1px ${C.linea}, 0 14px 34px rgba(29,33,31,.2)`}}>
          {[['list', 'Tareas'], ['table', 'Tabla']].map(([i, n], j) => (
            <div key={n} style={{display: 'flex', alignItems: 'center', gap: 10, height: 32, padding: '0 10px', borderRadius: 7, fontSize: 15, fontWeight: j ? 400 : 600, background: j ? 'transparent' : '#f9ead2', transform: `scale(${j ? 1 : 1 - pulsa(f, CLIC)})`}}><Icono n={i} s={17} /><span>{n}</span></div>
          ))}
        </Entra>
        <Entra en={20} dur={26} sale={106} x={120} y={0} style={{position: 'absolute', zoom: zd, left: alto ? 446 / zd : 466, top: alto ? 392 / zd : 262, width: 284, borderRadius: 13, overflow: 'hidden', background: '#fff', boxShadow: '0 0 0 1px #c5cac7, 0 20px 46px rgba(29,33,31,.26)'}}>
          <div style={{height: 40, padding: '0 14px', display: 'flex', alignItems: 'center', gap: 9, background: '#e6e9e7', fontSize: 14, fontWeight: 600}}><Icono n="folder-open" s={17} /><span>Tu disco › Bitácora</span></div>
          <div style={{padding: 8, display: 'flex', flexDirection: 'column', gap: 2, fontFamily: MONO}}>
            <Fila i="note" n="Huerto.md" /><Fila i="note" n="Ideas.md" />
            <div style={{transform: `scale(${1 + late * 0.05})`}}><Fila i="note" n="Viaje a Islandia.md" on={0.75 + late * 0.8} /></div>
          </div>
        </Entra>
        <Cursor de={alto ? [600, 680] : [620, 520]} a={alto ? [320, 470] : [338, 446]} en={44} dur={24} clic={CLIC} sale={82} />
      </Camara>
      <Titular t={T.bloques} en={4} sale={110} />
    </>
  );
};
const Punto: React.FC<{f: number}> = ({f}) => <span style={{display: 'inline-block', width: 2, height: 19, marginLeft: 1, verticalAlign: -4, background: C.ambar, opacity: Math.floor(f / 16) % 2 && f < 30 ? 0 : 1}} />;

const COLS: [string, string, string][] = [['status-active', C.ambarTexto, 'Activa'], ['status-waiting', C.suave, 'En espera'], ['status-done', C.verde, 'Completada']];
const colX = (i: number) => V.x + 16 + i * 199.33;
const Tarjeta: React.FC<{t: string; e: string; x: number; y: number; h?: number; r?: number; s?: number; o?: number; alza?: number}> = ({t, e, x, y, h = 66, r = 0, s = 1, o = 1, alza = 0}) => (
  <div style={{position: 'absolute', left: x, top: y, width: 169, height: h, boxSizing: 'border-box', padding: `${(h - 44) / 2}px 12px`, borderRadius: 9, background: '#fff', boxShadow: `0 0 0 1px ${C.linea}, 0 ${alza * 18}px ${alza * 36}px rgba(29,33,31,${alza * 0.26})`, display: 'flex', flexDirection: 'column', gap: 6, opacity: o, transform: `rotate(${r}deg) scale(${s})`, transformOrigin: '50% 10%', zIndex: alza > 0.01 ? 5 : 1}}>
    <div style={{fontSize: 15, lineHeight: '19px', fontWeight: 600, whiteSpace: 'nowrap'}}>{t}</div><div style={{fontSize: 13, lineHeight: '17px', color: C.suave}}>{e}</div>
  </div>
);
const TARJ: [string, string, number, number][] = [['Reservar el coche', '#transporte', 0, 0], ['Seguro de viaje', '#papeles', 1, 0], ['Billetes de avión', '#transporte', 2, 0], ['Ruta por el sur', '#ruta', 1, 1], ['Mapas sin conexión', '#ruta', 2, 1]];
const F1 = 268;
export const Bases: React.FC = () => {
  const f = useCurrentFrame();
  const q = p(f, 108, 11, E.sale);
  const alto = useAlto();
  const ALTA = alto ? 84 : 66, F2 = alto ? 362 : 343;
  // En vertical el tablero se agranda y la tercera columna asoma, como al desplazarlo.
  const lienzo: React.CSSProperties = alto ? {transformOrigin: '186px 188px', transform: 'translateY(-78px) scale(1.38)'} : {};
  const recorte: React.CSSProperties = alto ? {clipPath: `inset(${VALTA.y}px ${960 - VALTA.x - VALTA.w}px ${540 - VALTA.y - VALTA.h}px ${VALTA.x}px round 14px)`} : {};
  const COGE = 56, SUELTA = 86;
  const arr = (g: number) => p(g, COGE + 4, SUELTA - COGE - 4, E.suave);
  const pos = (g: number) => {const a = arr(g); return [mix(colX(1) + 10, colX(0) + 10, a), F2 - Math.sin(a * Math.PI) * 34];};
  const [mx, my] = pos(f);
  // Cuelga del cursor: se inclina con la velocidad y se balancea al soltar.
  const vel = pos(f)[0] - pos(f - 3)[0];
  const bal = f < SUELTA ? -vel * 0.3 : Math.exp(-(f - SUELTA) / 8) * Math.sin((f - SUELTA) / 3.2) * 4;
  const alza = p(f, COGE, 6) * (1 - p(f, SUELTA, 8));
  const hecho = f >= SUELTA;
  return (
    <>
      <Camara k={[[0, 1, 480, 300], [34, 1.05, 440, 330], [84, 1.05, 400, 330], [112, 1, 480, 300]]}>
        <Ventana><div style={{zoom: alto ? 1.3 : 1}}><Barra l="Viaje a Islandia.base" r="5 hojas" o={p(f, 0, 10) * (1 - q)} /></div></Ventana>
        <div style={{position: 'absolute', inset: 0, opacity: 1 - q, ...recorte}}><div style={{position: 'absolute', inset: 0, ...lienzo}}>
          <div style={{position: 'absolute', left: 186, top: 188, display: 'flex', gap: 4, fontSize: 14, lineHeight: '18px'}}>
            {['Tabla', 'Kanban', 'Tarjetas', 'Calendario'].map((v, i) => <Entra key={v} en={2 + i * 3} dur={20} y={8} style={{padding: '5px 12px', borderRadius: 7, background: i === 1 ? '#eee0c9' : 'transparent', fontWeight: i === 1 ? 600 : 400, color: i === 1 ? C.tinta : C.suave}}>{v}</Entra>)}
          </div>
          {COLS.map(([ic, c, n], i) => (
            <Entra key={n} en={6 + i * 4} y={30} style={{position: 'absolute', left: colX(i), top: 228, width: 189.33, height: alto ? 290 : 252, boxSizing: 'border-box', padding: 10, borderRadius: 11, background: C.lado}}>
              <div style={{display: 'flex', alignItems: 'center', gap: 7, fontSize: 14, lineHeight: '20px', fontWeight: 600}}><Icono n={ic} c={c} /><span>{n}</span><span style={{marginLeft: 'auto', fontWeight: 500, color: C.suave}}>{[hecho ? 2 : 1, hecho ? 1 : 2, 2][i]}</span></div>
            </Entra>
          ))}
          <div style={{position: 'absolute', left: colX(0) + 10, top: F2, width: 169, height: ALTA, boxSizing: 'border-box', borderRadius: 9, border: '2px dashed #b9c0bc', opacity: p(f, COGE + 4, 8) * (1 - p(f, SUELTA, 4))}} />
          {TARJ.map(([t, e, c, k], i) => {
            // Salen de la lista de tareas de la nota y vuelan a su columna.
            const a = p(f, 14 + i * 3, 26, E.llega);
            const o = p(f, 14 + i * 3, 8);
            const x = mix(204, colX(c) + 10, a), y = mix(250 + i * 26, k ? F2 : F1, a);
            return i === 3 && f >= COGE
              ? <Tarjeta key={t} t={t} e={e} x={mx} y={my} h={ALTA} r={bal} s={1 + alza * 0.04} alza={Math.max(alza, 0.001)} />
              : <Tarjeta key={t} t={t} e={e} x={x} y={y} h={ALTA} o={o} s={mix(0.7, 1, a)} />;
          })}
        </div></div>
        <div style={{position: 'absolute', inset: 0, ...lienzo}}><Cursor de={[700, 500]} a={[470, F2 + 29]} en={34} dur={22} clic={COGE} sale={98} x={f >= COGE ? mx + 470 - colX(1) - 10 : undefined} y={f >= COGE ? my + 372 - 343 : undefined} /></div>
      </Camara>
      <Titular t={T.bases} en={4} sale={110} />
    </>
  );
};

const Nota: React.FC<{en: number; x: number; y: number; w: number; h: number; bg: string; t: string; r: number}> = ({en, x, y, w, h, bg, t, r}) => (
  <Entra en={en} s={0.6} y={0} r={r} dur={24} style={{position: 'absolute', left: x, top: y, width: w, height: h, borderRadius: 6, background: bg, fontSize: useAlto() ? 24 : 15, lineHeight: useAlto() ? '30px' : '20px', fontWeight: 600, display: 'flex', alignItems: 'center', justifyContent: 'center'}}>{t}</Entra>
);
const Ficha: React.FC<{en: number; x: number; y: number; w: number; i: string; t: string; k: string; c: string; z?: number}> = ({en, x, y, w, i, t, k, c, z = 1}) => (
  <Entra en={en} y={24} dur={24} style={{position: 'absolute', zoom: z, left: x / z, top: y / z, width: w / z, height: 62, boxSizing: 'border-box', padding: '0 14px', borderRadius: 10, background: '#fff', border: `1.5px solid ${c}`, display: 'flex', alignItems: 'center', gap: 11}}>
    <Icono n={i} s={24} c={c} /><div><div style={{fontSize: 15, lineHeight: '19px', fontWeight: 600, whiteSpace: 'nowrap'}}>{t}</div><div style={{fontSize: 13, lineHeight: '17px', color: C.suave}}>{k}</div></div>
  </Entra>
);
const Trazo: React.FC<{d: string; en: number; dur: number; c?: string; w?: number}> = ({d, en, dur, c = C.tinta, w = 2.5}) => {
  const f = useCurrentFrame();
  return f < en ? null : <path d={d} pathLength={1} stroke={c} strokeWidth={w} strokeDasharray="1 1" strokeDashoffset={1 - p(f, en, dur)} />;
};
const FLECHAS: [string, string, number][] = [
  ['M340 254C372 236 392 236 420 250', 'M411 240L421 251L407 255', 18], ['M556 254C588 240 600 242 620 254', 'M611 244L621 255L607 258', 34],
  ['M480 300C474 330 440 346 400 366', 'M412 351L399 367L419 366', 48], ['M676 304C672 330 660 346 650 364', 'M650 348L649 366L663 355', 52]];
const FLECHAS_ALTO: [string, string, number][] = [
  ['M410 160C450 136 492 138 530 164', 'M520 150L531 165L513 169', 18], ['M646 240C654 262 652 276 644 296', 'M637 280L643 297L658 285', 34],
  ['M566 238C548 276 490 276 420 304', 'M434 288L419 304L440 309', 48], ['M612 426C608 446 598 456 586 474', 'M584 456L585 475L602 466', 52]];
export const Tableros: React.FC = () => {
  const f = useCurrentFrame();
  const alto = useAlto();
  const c = (a: [number, number, number, number], b: [number, number, number, number]) => {const [x, y, w, h] = alto ? b : a; return {x, y, w, h};};
  const z = alto ? 1.3 : 1;
  const q = p(f, 108, 11, E.sale);
  return (
    <>
      <Camara k={[[0, 1, 480, 300], [24, 1.06, 300, 300], [76, 1.06, 660, 300], [112, 1, 480, 300]]}>
        <Ventana><div style={{zoom: z}}><Barra l="Ruta por Islandia" r="Guardado" o={p(f, 0, 10) * (1 - q)} /></div></Ventana>
        <div style={{position: 'absolute', inset: 0, opacity: 1 - q, transform: alto ? 'translateY(8px)' : undefined}}>
          <Nota en={8} {...c([212, 214, 126, 80], [206, 108, 198, 112])} bg="#f7d999" t="Reikiavik" r={-2 + deriva(f, 0.4)} />
          <Nota en={24} {...c([424, 212, 130, 86], [540, 114, 206, 118])} bg="#cfe3d8" t="Þingvellir" r={1 + deriva(f, 0.4, 130, 1)} />
          <Nota en={40} {...c([626, 220, 106, 74], [550, 310, 176, 104])} bg="#f3cdc6" t="Playa negra" r={deriva(f, 0.4, 140, 2)} />
          <Ficha en={56} {...c([212, 372, 212, 0], [200, 310, 262, 0])} z={z} i="note" t="Viaje a Islandia" k="Hoja" c={C.ambarTexto} />
          <Ficha en={60} {...c([560, 368, 190, 0], [478, 480, 236, 0])} z={z} i="export" t="Billetes.pdf" k="PDF" c={C.suave} />
          <svg width={960} height={540} fill="none" strokeLinecap="round" strokeLinejoin="round" style={{position: 'absolute', left: 0, top: 0}}>
            {(alto ? FLECHAS_ALTO : FLECHAS).map(([a, b, en]) => <React.Fragment key={en}><Trazo d={a} en={en} dur={12} /><Trazo d={b} en={en + 10} dur={6} /></React.Fragment>)}
            <g transform={alto ? 'translate(638 362) scale(1.45) translate(-679 -254)' : undefined}><Trazo d="M612 218C640 196 740 198 752 246C760 296 700 312 650 308C600 304 592 246 640 212" en={66} dur={22} c="#a83222" w={alto ? 2.4 : 3} /></g>
          </svg>
          <Entra en={82} dur={18} y={8} r={-5} style={{position: 'absolute', left: alto ? 262 : 448, top: alto ? 436 : 392, fontSize: alto ? 28 : 17, lineHeight: alto ? '36px' : '22px', fontWeight: 600, color: '#a83222', whiteSpace: 'nowrap'}}>¡Marea alta!</Entra>
        </div>
      </Camara>
      <Titular t={T.tableros} en={4} sale={110} />
    </>
  );
};

const Linea: React.FC<{sg: string; t: string; en: number; mas: boolean; vuelve: number}> = ({sg, t, en, mas, vuelve}) => {
  const f = useCurrentFrame();
  const a = p(f, en, 22, E.salta);
  return (
    <div style={{height: mas ? 34 * (1 - vuelve) : 34, marginBottom: mas ? 9 * (1 - vuelve) : 9, opacity: p(f, en, 8) * (mas ? Math.max(0, 1 - vuelve * 3) : 1), transform: `translateX(${(1 - a) * 26}px)`}}>
      <div style={{display: 'flex', gap: 10, padding: '7px 12px', borderRadius: 7, fontSize: 15, lineHeight: '20px', whiteSpace: 'nowrap', background: mas ? '#dcefe5' : interpolateColors(vuelve, [0, 1], ['#f8dfda', '#f2f4f2']), color: mas ? '#17573f' : interpolateColors(vuelve, [0, 1], ['#8f2a1c', C.tinta])}}>
        <span style={{fontFamily: MONO, opacity: mas ? 1 : 1 - vuelve}}>{sg}</span><span>{t}</span>
      </div>
    </div>
  );
};
export const IA: React.FC = () => {
  const f = useCurrentFrame();
  const alto = useAlto();
  const z = alto ? 1.25 : 1;
  const CLIC = 88;
  const vuelve = p(f, CLIC + 4, 14);
  const q = p(f, 112, 8, E.sale);
  const s = 1 - q * 0.12;
  return (
    <>
      <Camara k={[[0, 1, 480, 300], [30, 1, 480, 300], [84, 1.08, 520, 380], [112, 1.02, 480, 300]]}>
        <div style={{position: 'absolute', inset: 0, transform: `scale(${s})`, transformOrigin: '480px 316px', opacity: 1 - q}}>
          <Ventana><div style={{zoom: z}}>
            <div style={{position: 'absolute', left: 0, top: 0, boxSizing: 'border-box', padding: 18, background: C.lado, ...(alto
              ? {width: 496, height: 162, display: 'grid', gridTemplateColumns: '1fr 1fr', columnGap: 32, borderBottom: `1px solid ${C.linea}`, transform: `translateY(${(p(f, 0, 18, E.llega) - 1) * 162}px)`}
              : {width: 218, height: 360, borderRight: `1px solid ${C.linea}`, transform: `translateX(${(p(f, 0, 18, E.llega) - 1) * 218}px)`})}}>
              <div>
              <div style={{display: 'flex', alignItems: 'center', gap: 8, fontSize: 15, lineHeight: '20px', fontWeight: 600}}><Icono n="spark" s={18} /><span>Agentes</span></div>
              <Entra en={8} dur={22} style={{marginTop: 12, padding: '10px 12px', borderRadius: 9, background: '#fff', border: `1px solid ${C.linea}`, display: 'flex', alignItems: 'center', gap: 9, fontSize: 14, lineHeight: '18px'}}><span style={{width: 9, height: 9, borderRadius: 9, background: C.verde, boxShadow: `0 0 0 ${3 + 2 * Math.sin(f / 7)}px rgba(29,122,85,.2)`}} /><span>Tu asistente</span></Entra>
              </div>
              <div>
              <div style={{margin: alto ? '0 0 4px' : '22px 0 4px', fontSize: 15, lineHeight: '20px', fontWeight: 600}}>Ramas</div>
              {['Bitácora', 'Trabajo', 'Personal'].map((n, i) => (
                <Entra key={n} en={12 + i * 4} dur={20} style={{display: 'flex', alignItems: 'center', justifyContent: 'space-between', height: 34, fontSize: 15}}><span>{n}</span><span style={{fontSize: 13, fontWeight: 600, color: i ? C.suave : C.verde}}>{i ? 'Sin acceso' : 'Con acceso'}</span></Entra>
              ))}
              </div>
            </div>
            <div style={{position: 'absolute', left: alto ? 0 : 218, top: alto ? 162 : 0, width: alto ? 496 : 402, height: alto ? 270 : 360, boxSizing: 'border-box', padding: '18px 22px'}}>
              <Entra en={6} dur={22} style={{fontSize: 19, lineHeight: '26px', fontWeight: 700}}>Cambios de la IA</Entra>
              <Entra en={10} dur={22} style={{margin: '9px 0 13px', fontSize: 14, lineHeight: '19px', color: C.suave}}>Viaje a Islandia · ahora</Entra>
              <Linea sg="−" t="Comprar gas" en={20} mas={false} vuelve={vuelve} />
              <Linea sg="+" t="Comprar gas en Reikiavik" en={28} mas vuelve={vuelve} />
              <Linea sg="+" t="Avisar al banco" en={36} mas vuelve={vuelve} />
              <Linea sg="+" t="Cambiar coronas" en={44} mas vuelve={vuelve} />
            </div>
          </div></Ventana>
          <Entra en={50} dur={22} style={{position: 'absolute', zoom: z, left: alto ? 616 / z : 410, top: alto ? 268 / z : 424}}>
            <div style={{height: 46, padding: '0 24px', borderRadius: 10, background: C.ambar, color: C.sobreAmbar, fontFamily: UI, fontSize: 17, lineHeight: '46px', fontWeight: 600, transform: `scale(${1 - pulsa(f, CLIC)})`}}>Revertir</div>
          </Entra>
          <Cursor de={alto ? [560, 640] : [730, 250]} a={alto ? [698, 302] : [474, 450]} en={58} dur={26} clic={CLIC} sale={106} />
        </div>
      </Camara>
      <Titular t={T.ia} en={4} sale={110} />
    </>
  );
};
