import React from 'react';
import {AbsoluteFill, Audio, Composition, Freeze, Sequence, staticFile, useCurrentFrame} from 'remotion';
import {C, ESCENAS, FPS, TOTAL} from './config';
import {Alto, Escena, UI} from './kit';
import {AMano, Gancho, Nube} from './problema';
import {Bases, Bloques, IA, Tableros, Union} from './solucion';
import {Cierre, DeSerie} from './cierre';
import {ContactSheet, Showcase} from './showcase/video';
import {LENGTH} from './showcase/config';

const PLAN: [string, React.FC, string, string][] = [
  ['gancho', Gancho, C.noche, C.texto], ['nube', Nube, C.noche, C.texto], ['aMano', AMano, C.noche, C.texto], ['union', Union, C.noche, C.texto],
  ['bloques', Bloques, C.lado, C.tinta], ['bases', Bases, C.lado, C.tinta], ['tableros', Tableros, C.lado, C.tinta], ['ia', IA, C.lado, C.tinta],
  ['deSerie', DeSerie, C.lado, C.tinta], ['cierre', Cierre, C.lado, C.tinta],
];
/** Empuje de cámara muy leve que nunca se para; vuelve a cero en los cortes para que casen. */
const Lienzo: React.FC<{z: number; dur: number; children: React.ReactNode}> = ({z, dur, children}) => {
  const vaiven = Math.sin((Math.PI * useCurrentFrame()) / dur) ** 2 * 0.012;
  return <div style={{position: 'absolute', left: '50%', top: '50%', width: 960, height: 540, transform: `translate(-50%, -50%) scale(${z * (1 + vaiven)})`}}>{children}</div>;
};
/** Se dibuja en 960 × 540, centrado y al doble (1,6 en vertical, donde se ve más alto y menos ancho). */
const Video: React.FC<{alto?: boolean}> = ({alto = false}) => (
  <Alto.Provider value={alto}><AbsoluteFill style={{background: C.lado, fontFamily: UI}}>
    <Audio src={staticFile('sonido.wav')} />
    {PLAN.map(([n, Dibujo, bg, c]) => (
      <Sequence key={n} name={n} from={ESCENAS[n][0]} durationInFrames={ESCENAS[n][1] - ESCENAS[n][0]}>
        <AbsoluteFill style={{background: bg, color: c, overflow: 'hidden'}}>
          <Lienzo z={alto ? 1.6 : 2} dur={ESCENAS[n][1] - ESCENAS[n][0]}><Escena.Provider value={n}><Dibujo /></Escena.Provider></Lienzo>
        </AbsoluteFill>
      </Sequence>
    ))}
  </AbsoluteFill></Alto.Provider>
);
/** Hoja de contacto para revisar el movimiento sin renderizar el vídeo entero. */
const Hoja: React.FC<{desde: number; paso: number; alto?: boolean}> = ({desde, paso, alto = false}) => {
  const [w, h] = alto ? [270, 480] : [480, 270];
  return (
  <AbsoluteFill style={{background: '#888', display: 'grid', gridTemplateColumns: `repeat(${alto ? 7 : 4}, ${w}px)`, gridAutoRows: h, gap: 4}}>
    {Array.from({length: alto ? 21 : 20}, (_, i) => Math.min(TOTAL - 1, desde + i * paso)).map((n, i) => (
      <div key={i} style={{position: 'relative', width: w, height: h, overflow: 'hidden'}}>
        <div style={{position: 'absolute', width: w * 4, height: h * 4, transform: 'scale(.25)', transformOrigin: '0 0'}}><Freeze frame={n}><Video alto={alto} /></Freeze></div>
        <span style={{position: 'absolute', left: 4, bottom: 2, font: '600 13px monospace', color: '#e0218a'}}>{n}</span>
      </div>
    ))}
  </AbsoluteFill>
  );
};
export const Root: React.FC = () => (
  <>
    <Composition id="Drasil" component={Video} durationInFrames={TOTAL} fps={FPS} width={1920} height={1080} />
    <Composition id="DrasilVertical" component={Video} defaultProps={{alto: true}} durationInFrames={TOTAL} fps={FPS} width={1080} height={1920} />
    <Composition id="Showcase" component={Showcase} durationInFrames={LENGTH} fps={FPS} width={1920} height={1080} />
    <Composition id="ShowcaseSheet" component={ContactSheet} defaultProps={{from: 0, step: 24}} durationInFrames={LENGTH} fps={FPS} width={1932} height={1366} />
    <Composition id="Hoja" component={Hoja} defaultProps={{desde: 0, paso: 8}} durationInFrames={TOTAL} fps={FPS} width={1932} height={1366} />
    <Composition id="HojaVertical" component={Hoja} defaultProps={{desde: 0, paso: 8, alto: true}} durationInFrames={TOTAL} fps={FPS} width={1914} height={1448} />
  </>
);
