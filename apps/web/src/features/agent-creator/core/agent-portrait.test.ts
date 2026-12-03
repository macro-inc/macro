import { describe, expect, it } from 'vitest';
import {
  PORTRAIT_COLOURS,
  PORTRAIT_PALETTES,
  portraitOf,
  randomLook,
} from './agent-portrait';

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

  it('deals a colour over waves', () => {
    expect(randomLook(() => 0)).toEqual({
      colour: 'blue',
      background: 'waves',
    });
    expect(randomLook(() => 0.99)).toEqual({
      colour: 'slate',
      background: 'waves',
    });
  });
});
