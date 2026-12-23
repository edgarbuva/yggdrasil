import React from 'react';
import {AbsoluteFill, Audio, Freeze, Sequence, staticFile} from 'remotion';
import {UI} from '../kit';
import {AgentScene} from './agent';
import {LENGTH, SCENES} from './config';
import {FeaturesScene} from './features';
import {FilesScene} from './files';
import {BrandScene, ClosingScene, ScatteredScene} from './intro';
import {BoardScene, KanbanScene} from './projects';
import {SheetScene} from './sheet';
import {Backdrop} from './stage';

const PLAN: [keyof typeof SCENES, React.FC][] = [['scattered', ScatteredScene], ['brand', BrandScene], ['sheet', SheetScene], ['kanban', KanbanScene], ['board', BoardScene], ['agent', AgentScene], ['features', FeaturesScene], ['files', FilesScene], ['closing', ClosingScene]];
/** El vídeo entero (guion-showcase.md). El fondo es uno solo, así que los cortes no se notan en él. */
export const Showcase: React.FC<{sound?: boolean}> = ({sound = true}) => (
  <AbsoluteFill style={{fontFamily: UI, overflow: 'hidden'}}>
    <Backdrop />
    {sound && <Audio src={staticFile('showcase.wav')} />}
    {PLAN.map(([name, Scene]) => <Sequence key={name} name={name} from={SCENES[name][0]} durationInFrames={SCENES[name][1]}><Scene /></Sequence>)}
  </AbsoluteFill>
);
/** Hoja de contacto: 20 fotogramas desde `from`, uno de cada `step`. */
export const ContactSheet: React.FC<{from: number; step: number}> = ({from, step}) => (
  <AbsoluteFill style={{background: '#888', display: 'grid', gridTemplateColumns: 'repeat(4, 480px)', gridAutoRows: 270, gap: 4}}>
    {Array.from({length: 20}, (_, i) => Math.min(LENGTH - 1, from + i * step)).map((n, i) => (
      <div key={i} style={{position: 'relative', overflow: 'hidden'}}>
        <div style={{position: 'absolute', width: 1920, height: 1080, transform: 'scale(.25)', transformOrigin: '0 0'}}><Freeze frame={n}><Showcase sound={false} /></Freeze></div>
        <span style={{position: 'absolute', left: 4, bottom: 2, font: '600 15px monospace', color: '#ff4fb0'}}>{n}</span>
      </div>
    ))}
  </AbsoluteFill>
);
