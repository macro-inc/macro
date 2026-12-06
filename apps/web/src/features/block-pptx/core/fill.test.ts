import { describe, expect, it } from 'vitest';
import { mergeFill, transparencyOf } from './fill';

describe('mergeFill', () => {
  it('keeps a translucent fill translucent when its color changes', () => {
    expect(
      mergeFill(
        { kind: 'solid', color: '#00FF00' },
        { kind: 'solid', color: '#FF0000', alpha: 0.4 }
      )
    ).toEqual({ kind: 'solid', color: '#00FF00', alpha: 0.4 });
  });

  it('changes only the transparency, keeping each fill its own color', () => {
    expect(
      mergeFill(
        { kind: 'solid', alpha: 0.5 },
        { kind: 'solid', color: '#FF0000' }
      )
    ).toEqual({ kind: 'solid', color: '#FF0000', alpha: 0.5 });
    expect(
      mergeFill(
        { kind: 'solid', alpha: 0.5 },
        { kind: 'solid', color: '#0000FF' }
      )
    ).toEqual({ kind: 'solid', color: '#0000FF', alpha: 0.5 });
  });

  it('makes a fill opaque at zero transparency', () => {
    expect(
      mergeFill(
        { kind: 'solid', alpha: null },
        { kind: 'solid', color: '#FF0000', alpha: 0.4 }
      )
    ).toEqual({ kind: 'solid', color: '#FF0000' });
  });

  it('keeps a gradient’s other stops and angle when one setting changes', () => {
    const current = {
      kind: 'gradient' as const,
      color: '#FF0000',
      gradient: { colors: ['#FF0000', '#00FF00', '#0000FF'], angle: 45 },
    };
    expect(mergeFill({ kind: 'gradient', angle: 120 }, current)).toEqual({
      kind: 'gradient',
      colors: ['#FF0000', '#00FF00', '#0000FF'],
      angle: 120,
    });
    expect(
      mergeFill(
        { kind: 'gradient', stop: { at: 'end', color: '#FFFFFF' } },
        current
      )
    ).toEqual({
      kind: 'gradient',
      colors: ['#FF0000', '#00FF00', '#FFFFFF'],
      angle: 45,
    });
  });

  it('starts a new gradient from the solid color', () => {
    expect(
      mergeFill({ kind: 'gradient' }, { kind: 'solid', color: '#FF0000' })
    ).toEqual({ kind: 'gradient', colors: ['#FF0000', 'bg1'], angle: 90 });
  });
});

describe('transparencyOf', () => {
  it('reads opacity as percent transparency', () => {
    expect(transparencyOf(undefined)).toBe(0);
    expect(transparencyOf(0.4)).toBe(60);
  });
});
