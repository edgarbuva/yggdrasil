import React from 'react';
import {useCurrentFrame} from 'remotion';
import {Casilla, E, Icono, UI, mix, p, pulsa, teclea} from '../kit';
import {COPY, S, SHEET as K} from './config';

export const WIN = {w: 1280, h: 800, side: 232, list: 308, head: 48};
const EDITOR = WIN.side + WIN.list;
/** «+ Nueva ▾» en la cabecera de la lista, como en la vista avanzada de la app. */
export const BUTTON = {x: EDITOR - 14 - 100, y: 10, w: 100, h: 28};

const Section: React.FC<{icon: string; name: string; count: string; rows?: [string, string, string, string][]}> = ({icon, name, count, rows}) => (
  <div style={{borderRadius: 10, background: 'rgba(29,33,31,.045)', padding: 4}}>
    <div style={{display: 'flex', alignItems: 'center', gap: 8, height: 30, padding: '0 8px', fontWeight: 600}}>
      <Icono n={icon} s={15} /><span style={{flex: 1}}>{name}</span><span style={{fontSize: 12, fontWeight: 400, color: S.faint}}>{count}</span><Icono n={rows ? 'chevron-down' : 'chevron-right'} s={13} c={S.faint} />
    </div>
    {rows?.map(([ic, color, text, n]) => (
      <div key={text} style={{display: 'flex', alignItems: 'center', gap: 8, height: 28, padding: '0 8px 0 12px'}}><Icono n={ic} s={14} c={color} /><span style={{flex: 1}}>{text}</span><span style={{fontSize: 12, color: S.faint}}>{n}</span></div>
    ))}
  </div>
);
const Sidebar: React.FC = () => (
  <div style={{position: 'absolute', left: 0, top: 0, width: WIN.side, height: WIN.h, boxSizing: 'border-box', background: S.side, borderRight: `1px solid ${S.line}`, padding: '0 8px', display: 'flex', flexDirection: 'column', gap: 8, fontSize: 13}}>
    <div style={{display: 'flex', alignItems: 'center', gap: 8, height: 44, padding: '0 8px', fontSize: 14, fontWeight: 700}}><Icono n="vault" s={18} c="#875000" />Bitácora</div>
    <div style={{display: 'flex', alignItems: 'center', gap: 8, height: 32, padding: '0 8px', borderRadius: 7, background: 'rgba(29,33,31,.06)', color: S.muted}}><Icono n="search" s={15} /><span style={{flex: 1}}>Buscar</span><span style={{fontSize: 12}}>Ctrl+K</span></div>
    <Section icon="vault" name="Ramas" count="3" rows={[['folder-open', S.muted, 'Bitácora', '24'], ['folder', S.muted, 'Trabajo', '61'], ['folder', S.muted, 'Personal', '18']]} />
    <Section icon="status-active" name="Estados" count="3" rows={[['status-active', '#875000', 'Activa', '4'], ['status-waiting', S.muted, 'En espera', '2'], ['status-done', '#1d7a55', 'Completada', '9']]} />
    <Section icon="hash" name="Etiquetas" count="3" rows={[['hash', S.muted, 'ruta', '5'], ['hash', S.muted, 'transporte', '3'], ['hash', S.muted, 'papeles', '2']]} />
    <Section icon="canvas" name="Canvas" count="2" />
    <Section icon="spark" name="Agentes" count="1" />
    <div style={{position: 'absolute', left: 16, bottom: 14, display: 'flex', gap: 14}}><Icono n="trash" s={16} /><Icono n="settings" s={16} /></div>
  </div>
);

/** `hot` de 1 a 0: del botón encendido del primer plano al contorno que tiene en la app. */
const NewButton: React.FC<{hot: number}> = ({hot}) => {
  const f = useCurrentFrame();
  const press = pulsa(f, K.click) * 1.6;
  const light = mix(-60, 130, p(f, K.strip + 20, 44));
  const layer = (on: boolean): React.ReactNode => (
    <div style={{position: 'absolute', inset: 0, display: 'flex', alignItems: 'center', opacity: on ? hot : 1 - hot, color: on ? S.onAmber : S.ink, fontSize: 13, fontWeight: 500}}>
      <span style={{flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 5}}><Icono n="plus" s={13} c={on ? S.onAmber : S.ink} w={2} />Nueva</span>
      <span style={{width: 24, height: '100%', boxSizing: 'border-box', borderLeft: `1px solid ${on ? 'rgba(35,23,3,.22)' : S.lineStrong}`, display: 'flex', alignItems: 'center', justifyContent: 'center'}}><Icono n="chevron-down" s={13} c={on ? S.onAmber : S.muted} /></span>
    </div>
  );
  return (
    <div style={{position: 'absolute', left: BUTTON.x, top: BUTTON.y, width: BUTTON.w, height: BUTTON.h, transform: `scale(${1 - press})`}}>
      <div style={{position: 'absolute', inset: -3, borderRadius: 12, background: S.amber, filter: 'blur(5px)', opacity: hot * (0.42 + 0.1 * Math.sin(f / 9))}} />
      <div style={{position: 'absolute', inset: 0, borderRadius: 7, overflow: 'hidden', background: S.canvas, boxShadow: `inset 0 0 0 1px ${S.lineStrong}`}}>
        <div style={{position: 'absolute', inset: 0, opacity: hot, background: 'linear-gradient(180deg, #f3bd63, #e09a30)', boxShadow: 'inset 0 .8px 0 rgba(255,255,255,.55)', borderRadius: 7}} />
        <div style={{position: 'absolute', top: 0, bottom: 0, left: light, width: 46, opacity: hot, transform: 'skewX(-18deg)', background: 'linear-gradient(90deg, transparent, rgba(255,255,255,.75), transparent)'}} />
        {layer(false)}{layer(true)}
      </div>
    </div>
  );
};

const List: React.FC<{hot: number}> = ({hot}) => {
  const f = useCurrentFrame();
  const grow = p(f, K.typing - 14, 24, E.llega);
  const row = (title: React.ReactNode, text: string, ago: string, on: boolean) => (
    <div style={{position: 'relative', height: 62, boxSizing: 'border-box', padding: '10px 14px', display: 'flex', gap: 10, borderBottom: `1px solid ${S.line}`, background: on ? S.amberSoft : undefined}}>
      {on && <div style={{position: 'absolute', left: 0, top: 0, bottom: 0, width: 3, background: S.amber}} />}
      <Icono n="note" s={17} /><div style={{flex: 1, minWidth: 0}}>
        <div style={{display: 'flex', fontSize: 14, lineHeight: '20px', fontWeight: 600}}><span style={{flex: 1}}>{title}</span><span style={{fontSize: 12, fontWeight: 400, color: S.faint}}>{ago}</span></div>
        <div style={{fontSize: 12.5, lineHeight: '19px', color: S.muted, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis'}}>{text}</div>
      </div>
    </div>
  );
  return (
    <div style={{position: 'absolute', left: WIN.side, top: 0, width: WIN.list, height: WIN.h, boxSizing: 'border-box', background: S.canvas, borderRight: `1px solid ${S.line}`, overflow: 'hidden'}}>
      <div style={{height: WIN.head, boxSizing: 'border-box', padding: '0 14px', display: 'flex', alignItems: 'center', fontSize: 14, fontWeight: 600, borderBottom: `1px solid ${S.line}`}}>Todas las hojas</div>
      <div style={{height: 62 * grow, overflow: 'hidden', opacity: grow}}>{row(f < K.typing ? 'Nombre de la hoja' : teclea(COPY.title, f, K.typing, 2.5), f < K.body ? '' : COPY.intro, 'ahora', true)}</div>
      {COPY.sheets.map(([a, b, c]) => <React.Fragment key={a}>{row(a, b, c, false)}</React.Fragment>)}
      <div style={{position: 'absolute', left: -WIN.side, top: 0}}><NewButton hot={hot} /></div>
    </div>
  );
};

const Editor: React.FC = () => {
  const f = useCurrentFrame();
  const born = p(f, K.typing - 16, 18, E.llega);
  const cover = p(f, K.cover, 34, E.llega);
  const typed = f < K.typing ? '' : teclea(COPY.title, f, K.typing, 2.5);
  const enter = (at: number): React.CSSProperties => {const a = p(f, at, 28, E.llega); return {opacity: p(f, at, 14), transform: `translateY(${(1 - a) * 22}px)`};};
  const caret = <span style={{display: 'inline-block', width: 3, height: 38, marginLeft: 3, verticalAlign: -6, background: S.amber, opacity: f > K.cover + 24 ? 0 : 1}} />;
  return (
    <div style={{position: 'absolute', left: EDITOR, top: 0, right: 0, height: WIN.h, background: S.canvas, overflow: 'hidden'}}>
      <div style={{height: 44, display: 'flex', alignItems: 'center', gap: 8, padding: '0 8px', background: S.side, borderBottom: `1px solid ${S.line}`, fontSize: 13}}>
        <div style={{opacity: born, height: 30, padding: '0 10px', borderRadius: 7, background: S.canvas, boxShadow: `0 0 0 1px ${S.line}`, display: 'flex', alignItems: 'center', gap: 7, fontWeight: 600}}><Icono n="note" s={14} />{typed || 'Hoja nueva'}<Icono n="close" s={13} /></div>
        <div style={{marginLeft: 'auto', display: 'flex', gap: 20, paddingRight: 10}}>{['split-right', 'minimize', 'maximize', 'close'].map((n) => <Icono key={n} n={n} s={15} />)}</div>
      </div>
      <div style={{opacity: born}}>
        <div style={{height: 172 * cover, background: 'linear-gradient(100deg, #3f818e, #5d7aa3 45%, #9072b4)'}} />
        <div style={{padding: `${mix(74, 30, cover)}px 0 0 92px`}}>
          <div style={{fontSize: 40, lineHeight: '50px', fontWeight: 700, letterSpacing: '-0.02em', whiteSpace: 'nowrap', color: typed ? S.ink : '#b3bab6'}}>{typed ? <>{typed}{caret}</> : <>{caret} Nombre de la hoja</>}</div>
          <div style={{...enter(K.body), marginTop: 12, fontSize: 17, lineHeight: '26px'}}>{COPY.intro}</div>
          <div style={{...enter(K.body + 7), marginTop: 22, fontSize: 24, lineHeight: '32px', fontWeight: 600}}>{COPY.heading}</div>
          <div style={{marginTop: 12, display: 'flex', flexDirection: 'column', gap: 13}}>
            {COPY.tasks.map((t, i) => {
              const on = i < 2 ? p(f, K.check + i * 16, 14, E.salta) : 0;
              return <div key={t} style={{...enter(K.body + 14 + i * 5), display: 'flex', alignItems: 'center', gap: 11, fontSize: 17, lineHeight: '24px', color: on > 0.5 ? S.faint : S.ink}}><Casilla on={on} s={18} />{t}</div>;
            })}
          </div>
        </div>
      </div>
    </div>
  );
};

/** La ventana entera. `hot` enciende el botón; `tilt`, de −1 a 1, oscurece el lado que se aleja. */
export const AppWindow: React.FC<{hot: number; tilt: number}> = ({hot, tilt}) => (
  <div style={{position: 'absolute', inset: 0, borderRadius: 13, overflow: 'hidden', background: S.canvas, color: S.ink, fontFamily: UI}}>
    <Sidebar /><Editor /><List hot={hot} />
    <div style={{position: 'absolute', inset: 0, opacity: Math.abs(tilt), background: `linear-gradient(${tilt < 0 ? 277 : 97}deg, transparent 56%, rgba(8,14,11,.2) 78%, rgba(8,14,11,.66))`}} />
  </div>
);
