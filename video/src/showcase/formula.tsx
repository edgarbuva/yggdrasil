import React from 'react';
import {continueRender, delayRender} from 'remotion';
// La misma letra con la que la app compone las fórmulas.
import file from '../../../assets/fonts/NewCMMath-Regular.otf';

const FAMILY = 'NewCMMath';
if (typeof document !== 'undefined') {
  const wait = delayRender('Letra de las fórmulas');
  new FontFace(FAMILY, `url(${file})`).load().then((font) => {(document.fonts as unknown as Set<FontFace>).add(font); continueRender(wait);});
}
export const LATEX = '\\int_{-\\infty}^{\\infty} e^{-x^2}\\,dx = \\sqrt{\\pi}';
const MARKUP = '<math display="block"><msubsup><mo>∫</mo><mrow><mo>−</mo><mi mathvariant="normal">∞</mi></mrow><mi mathvariant="normal">∞</mi></msubsup><msup><mi>e</mi><mrow><mo>−</mo><msup><mi>x</mi><mn>2</mn></msup></mrow></msup><mspace width="0.17em"></mspace><mi>d</mi><mi>x</mi><mo>=</mo><msqrt><mi>π</mi></msqrt></math>';
export const Formula: React.FC<{size: number}> = ({size}) => <div style={{fontSize: size, lineHeight: 1.2}}><style>{`math{font-family:${FAMILY}}`}</style><div dangerouslySetInnerHTML={{__html: MARKUP}} /></div>;
