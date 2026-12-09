import { describe, expect, it } from 'bun:test';
import {
  PORTRAIT_COLOURS,
  PORTRAIT_PALETTES,
  portraitOf,
  portraitSvg,
} from './index';

describe('agent portraits', () => {
  it('has a palette for every colour', () => {
    expect(PORTRAIT_PALETTES.map((palette) => palette.name)).toEqual([
      ...PORTRAIT_COLOURS,
    ]);
  });

  it('draws a look with upright eyes', () => {
    const portrait = portraitOf({ colour: 'teal', background: 'dunes' });
    expect(portrait.palette.name).toBe('teal');
    expect(portrait.background).toBe('dunes');
    expect(portrait.eyeTilt).toBe(0);
  });

  // The picture every agent's face is stored as, drawn by the web app and by
  // an agent changing its own face. Changing it changes every new face.
  it('draws a look as a standalone picture', () => {
    expect(portraitSvg({ colour: 'teal', background: 'dunes' })).toBe(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" width="256" height="256">' +
        '<defs>' +
        '<clipPath id="portrait-clip">' +
        '<circle cx="20" cy="20" r="20"/>' +
        '</clipPath>' +
        '<linearGradient id="portrait-fill" x1="0" y1="1" x2="1" y2="0">' +
        '<stop offset="0" stop-color="#0D565E"/>' +
        '<stop offset="0.5" stop-color="#3FA598"/>' +
        '<stop offset="1" stop-color="#C4E9DD"/>' +
        '</linearGradient>' +
        '<radialGradient id="portrait-rim" cx="0.5" cy="0.5" r="0.5">' +
        '<stop offset="0.7" stop-color="#000" stop-opacity="0"/>' +
        '<stop offset="1" stop-color="#000" stop-opacity="0.2"/>' +
        '</radialGradient>' +
        '<filter id="portrait-glow" x="-50%" y="-100%" width="200%" height="300%">' +
        '<feGaussianBlur stdDeviation="3.2"/>' +
        '</filter>' +
        '</defs>' +
        '<g clip-path="url(#portrait-clip)">' +
        '<rect width="40" height="40" fill="url(#portrait-fill)"/>' +
        '<path d="M-2 10c10-6 18 4 26 0s10-4 18-2V-2H-2z" fill="#E9F8F2" opacity="0.35"/>' +
        '<path d="M-2 23c8-5 14 3 22-1s14-6 22-2V44H-2z" fill="#093F4B" opacity="0.45"/>' +
        '<path d="M-2 31c9-4 15 4 23 0s13-5 21-1V44H-2z" fill="#093F4B" opacity="0.6"/>' +
        '<ellipse cx="19" cy="8" rx="12" ry="6" fill="#fff" opacity="0.2" filter="url(#portrait-glow)"/>' +
        '<rect width="40" height="40" fill="url(#portrait-rim)"/>' +
        '<rect x="13" y="15.5" width="4" height="7" rx="2" fill="#0E1116" transform="rotate(0 15 19)"/>' +
        '<rect x="23" y="15.5" width="4" height="7" rx="2" fill="#0E1116" transform="rotate(0 25 19)"/>' +
        '</g>' +
        '</svg>'
    );
  });
});
