import { describe, expect, it } from 'vitest';
import { resizeCursor } from './cursors';

describe('resizeCursor', () => {
  it('matches each handle of an unrotated box', () => {
    expect(resizeCursor('n', 0)).toBe('ns-resize');
    expect(resizeCursor('s', 0)).toBe('ns-resize');
    expect(resizeCursor('e', 0)).toBe('ew-resize');
    expect(resizeCursor('w', 0)).toBe('ew-resize');
    expect(resizeCursor('nw', 0)).toBe('nwse-resize');
    expect(resizeCursor('se', 0)).toBe('nwse-resize');
    expect(resizeCursor('ne', 0)).toBe('nesw-resize');
    expect(resizeCursor('sw', 0)).toBe('nesw-resize');
  });

  it('turns with the box', () => {
    expect(resizeCursor('e', 90)).toBe('ns-resize');
    expect(resizeCursor('n', 90)).toBe('ew-resize');
    expect(resizeCursor('e', 45)).toBe('nwse-resize');
    expect(resizeCursor('e', -45)).toBe('nesw-resize');
    expect(resizeCursor('se', 180)).toBe('nwse-resize');
  });

  it('picks the nearest arrow between the eight directions', () => {
    expect(resizeCursor('e', 20)).toBe('ew-resize');
    expect(resizeCursor('e', 25)).toBe('nwse-resize');
    expect(resizeCursor('n', 359)).toBe('ns-resize');
  });
});
