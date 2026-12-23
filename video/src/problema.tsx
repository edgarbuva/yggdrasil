import React from 'react';
import {interpolateColors, useCurrentFrame} from 'remotion';
import {C, T} from './config';
import {Camara, E, Entra, Grupo, Icono, MONO, NOTA, Tarea, Titular, caja, deriva, enCaja, mix, p, useAlto, useF} from './kit';

const SOMBRA = '0 24px 50px rgba(0,0,0,.35)';
const S: React.FC<{children: React.ReactNode; c?: string}> = ({children, c = C.ambarTexto}) => <span style={{color: c, fontWeight: 600}}>{children}</span>;

export const DentroIzq: React.FC = () => (
  <>
    <div style={{height: 72, background: C.bosque}} />
    <div style={{padding: '20px 0 0 22px', display: 'flex', flexDirection: 'column', gap: 14}}>
      <div style={{fontSize: 22, lineHeight: '28px', fontWeight: 700, whiteSpace: 'nowrap'}}>Viaje a Islandia</div>
      <div style={{fontSize: 16, lineHeight: '20px', fontWeight: 600, whiteSpace: 'nowrap'}}>Antes de salir</div>
      <Tarea t="Reservar el coche" on={1} /><Tarea t="Descargar mapas" on={1} /><Tarea t="Comprar gas" />
    </div>
  </>
);
export const DentroDer: React.FC = () => (
  <div style={{padding: '24px 16px 0 18px', display: 'flex', flexDirection: 'column', gap: 13, fontFamily: MONO, fontSize: 13, lineHeight: '19px', whiteSpace: 'nowrap'}}>
    <div style={{color: C.suave}}>---<br />cover: color-bosque<br />---</div>
    <div><S>#</S> Viaje a Islandia</div>
    <div><S>##</S> Antes de salir</div>
    <div><S>- [x]</S> Reservar…<br /><S>- [x]</S> Descargar…<br /><S>- [ ]</S> Comprar…</div>
    <div><S>**</S>Þingvellir<S>**</S></div>
  </div>
);
export const Mitad: React.FC<{lado: 'I' | 'D'; x: number; y?: number; r?: number; s?: number; o?: number; sombra?: boolean}> = ({lado, x, y = 158, r = 0, s = 1, o = 1, sombra = true}) => (
  <div style={{position: 'absolute', left: x, top: y, width: 200, height: 310, overflow: 'hidden', background: lado === 'I' ? '#fff' : '#f7f8f7', color: C.tinta, opacity: o,
    borderRadius: lado === 'I' ? '14px 0 0 14px' : '0 14px 14px 0', boxShadow: sombra ? SOMBRA : 'none', transformOrigin: lado === 'I' ? '100% 100%' : '0% 100%', transform: `rotate(${r}deg) scale(${s})`}}>
    {lado === 'I' ? <DentroIzq /> : <DentroDer />}
  </div>
);

export const Gancho: React.FC = () => {
  const f = useF();
  const alto = useAlto();
  const rot = (l: number, x: number): React.CSSProperties => ({position: 'absolute', left: alto ? x : l, top: alto ? 532 : 288, width: alto ? 260 : 190, fontSize: alto ? 48 : 36, lineHeight: alto ? '58px' : '44px', fontWeight: 600});
  const vivo = useCurrentFrame();
  const a = p(f, 0, 26, E.salta);
  const rasga = p(f, 30, 24, E.salta);
  const tira = rasga * (1 + 0.12 * Math.sin((vivo - 54) / 7) * p(f, 54, 20) * (1 - p(f, 100, 18)));
  const fuera = p(f, 104, 16, E.sale);
  return (
    <>
      <Camara k={[[0, 1, 480, 300], [120, 1.05, 480, 300]]}>
        <Entra en={38} x={alto ? 0 : 40} y={alto ? -40 : 0} sale={104} dur={24} style={{...rot(32, 188), textAlign: alto ? 'center' : 'right'}}>{T.izquierda}</Entra>
        <Entra en={44} x={alto ? 0 : -40} y={alto ? -40 : 0} sale={102} dur={24} style={{...rot(738, 512), textAlign: alto ? 'center' : 'left'}}>{T.derecha}</Entra>
        <Grupo s={alto ? NOTA : 1}><div style={{position: 'absolute', inset: 0, opacity: p(f, 0, 8), transform: `translateY(${(1 - a) * 70 + deriva(1.5)}px)`}}>
          <Mitad lado="D" x={480 + tira * 24 + fuera * 560} r={tira * 4 + fuera * 10} />
          <Mitad lado="I" x={280 - tira * 24} r={-tira * 4 * (1 - fuera)} sombra={f > 30} />
        </div></Grupo>
      </Camara>
      <Titular t={T.gancho} c={C.texto} en={4} sale={108} />
    </>
  );
};

const BLOQUES = ['Viaje a Islandia', 'Diez días por la carretera de circunvalación', 'Reservar el coche con tracción', 'Descargar los mapas sin conexión', 'Comprar gas para el hornillo'];
const ANCHOS = [230, 380, 300, 420, 240];
export const Nube: React.FC = () => {
  const f = useF();
  const alto = useAlto();
  const t = p(f, 0, 26, E.suave);
  const q = p(f, 106, 14, E.sale);
  const za = alto ? 1.3 : 1;
  const vivo = useCurrentFrame();
  const cae = (i: number) => p(f, 44 + i * 3, 10);
  const r = caja({x: 256, y: 158, w: 200, h: 310}, alto ? {x: 170, y: 78, w: 620, h: 470} : {x: 210, y: 150, w: 540, h: 336}, t);
  const dentro = p(f, 10, 14);
  return (
    <>
      <Camara k={[[0, 1.05, 480, 300], [26, 1.01, 480, 300], [44, 1.01, 480, 400], [104, 1.06, 480, 400]]}>
        <Grupo s={alto ? mix(NOTA, 1, t) : 1}><div style={{...enCaja({...r, x: r.x - q * 760}), borderRadius: 14, overflow: 'hidden', background: '#fff', color: C.tinta, boxShadow: '0 24px 60px rgba(0,0,0,.45)', transform: `rotate(${-q * 6}deg)`}}>
          <div style={{position: 'absolute', inset: 0, opacity: 1 - p(f, 4, 10)}}><DentroIzq /></div>
          <div style={{position: 'absolute', inset: 0, opacity: dentro}}><div style={{zoom: alto ? 1.35 : 1}}>
            <div style={{height: 42, padding: '0 18px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', background: '#f1f1f1', fontSize: 14, color: C.suave}}><span>Viaje a Islandia</span><span>Compartir</span></div>
            <div style={{height: 58, background: interpolateColors(cae(0), [0, 1], [C.bosque, '#c9cfcc'])}} />
            <div style={{padding: '20px 40px', display: 'flex', flexDirection: 'column', gap: 12}}>
              {BLOQUES.map((b, i) => (
                <div key={i} style={{position: 'relative', height: i ? 24 : 34, whiteSpace: 'nowrap'}}>
                  <div style={{opacity: 1 - cae(i), fontSize: i ? 17 : 28, lineHeight: i ? '24px' : '34px', fontWeight: i ? 400 : 700}}>{i > 1 ? <Tarea t={b} on={i < 4 ? 1 : 0} size={17} /> : b}</div>
                  <div style={{position: 'absolute', left: 0, top: i ? 6 : 8, width: ANCHOS[i], maxWidth: '100%', height: i ? 12 : 18, borderRadius: 9, background: '#e0e4e1', opacity: cae(i) * (0.8 + 0.2 * Math.sin(vivo / 9 - i))}} />
                </div>
              ))}
            </div>
          </div></div>
        </div></Grupo>
        <Entra en={56} s={0.8} y={24} sale={104} style={{position: 'absolute', zoom: za, left: alto ? 285 / za : 330, top: alto ? 384 / za : 356, width: 300, height: 92, boxSizing: 'border-box', padding: '0 22px', borderRadius: 14, background: '#262a28', display: 'flex', alignItems: 'center', gap: 16, boxShadow: '0 16px 40px rgba(0,0,0,.4)'}}>
          <Icono n="sin-nube" s={34} c="#f29a8c" />
          <div><div style={{fontSize: 19, lineHeight: '25px', fontWeight: 600}}>{T.aviso}</div><div style={{fontSize: 15, lineHeight: '20px', color: '#abb2ad'}}>{T.avisoDetalle}</div></div>
        </Entra>
      </Camara>
      <Titular t={T.nube} c={C.texto} en={4} sale={108} />
    </>
  );
};

const SIM = '#ebb258';
const LINEAS: string[] = ['[# ]Viaje a Islandia', '[## ]Antes de salir', '[- [x\\] ]Reservar el coche', '[- [ \\] ]Comprar gas', '', '[| Día | Ruta | Km |]', '[| --- | :--- | ---: |]', '[| ]1[ | ]Þingvellir[ | ]47[ |]', '[| ]2[ | ]Reynisfjara[ | ]187[ |]', '[![\\](]img/foto.png[)]'];
/** Los corchetes sin escapar marcan los símbolos de Markdown. */
const trozos = (l: string) => {
  const out: {t: string; s: boolean}[] = [];
  let s = false, b = '';
  for (let i = 0; i < l.length; i++) {
    const c = l[i];
    if (c === '\\') { b += l[++i]; continue; }
    if (c === '[' && !s) { if (b) out.push({t: b, s}); b = ''; s = true; continue; }
    if (c === ']' && s) { out.push({t: b, s}); b = ''; s = false; continue; }
    b += c;
  }
  if (b) out.push({t: b, s});
  return out;
};
export const AMano: React.FC = () => {
  const f = useF();
  const alto = useAlto();
  const t = p(f, 0, 26, E.suave);
  const q = p(f, 104, 15, E.sale);
  const zc = alto ? 1.22 : 1;
  const r = caja({x: 1000, y: 158, w: 200, h: 310}, alto ? {x: 170, y: 43, w: 590, h: 480} : {x: 210, y: 150, w: 400, h: 336}, t);
  return (
    <>
      <Camara k={[[0, 1.03, 420, 310], [30, 1.03, 420, 310], [100, 1.03, 620, 310]]}>
        <div style={{...enCaja({...r, y: r.y + q * (alto ? 860 : 420)}), padding: '24px 26px', borderRadius: 14, overflow: 'hidden', background: interpolateColors(p(f, 6, 16), [0, 1], ['#f7f8f7', '#212523']), fontFamily: MONO, fontSize: 15, lineHeight: '25px', whiteSpace: 'pre', color: C.texto, boxShadow: '0 24px 60px rgba(0,0,0,.45)', transform: `rotate(${(1 - t) * 5 + q * 5}deg)`}}><div style={{zoom: alto ? 1.25 : 1, fontSize: 15, lineHeight: '25px'}}>
          {LINEAS.map((l, i) => (
            <div key={i} style={{height: 25, opacity: p(f, 14 + i * 3, 8), transform: `translateX(${(1 - p(f, 14 + i * 3, 16, E.llega)) * 18}px)`}}>
              {trozos(l).map((k, j) => <span key={j} style={k.s ? {color: interpolateColors(p(f, 34 + i * 3, 10), [0, 1], [C.texto, SIM]), fontWeight: 600} : undefined}>{k.t}</span>)}
            </div>
          ))}
        </div></div>
        <Entra en={40} x={40} y={0} sale={102} style={{position: 'absolute', zoom: zc, left: alto ? 510 / zc : 520, top: alto ? 268 / zc : 196, width: 230, boxSizing: 'border-box', padding: 16, borderRadius: 14, background: '#1c1f1d', boxShadow: '0 0 0 1px #454c48, 0 20px 44px rgba(0,0,0,.5)', display: 'flex', flexDirection: 'column', gap: 8}}>
          <div style={{padding: '0 2px 4px', fontSize: 15, lineHeight: '20px', fontWeight: 600}}>Complementos</div>
          {['Tablas', 'Diario', 'Exportar', 'Fórmulas'].map((n, i) => (
            <Entra key={n} en={48 + i * 6} y={-46} s={1} dur={22} style={{display: 'flex', alignItems: 'center', justifyContent: 'space-between', height: 44, padding: '0 10px 0 16px', borderRadius: 10, background: '#2f3431', fontSize: 15}}>
              <span>{n}</span><span style={{padding: '4px 10px', borderRadius: 7, background: '#454c48', fontSize: 13, lineHeight: '18px', fontWeight: 600}}>Instalar</span>
            </Entra>
          ))}
        </Entra>
      </Camara>
      <Titular t={T.aMano} c={C.texto} en={4} sale={108} />
    </>
  );
};
export {mix};
