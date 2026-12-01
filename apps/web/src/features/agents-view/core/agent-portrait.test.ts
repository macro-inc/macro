import { describe, expect, it } from 'vitest';
import {
  agentPortrait,
  PORTRAIT_EYE_TILTS,
  PORTRAIT_PALETTES,
} from './agent-portrait';

describe('agentPortrait', () => {
  it('gives one agent the same portrait every time', () => {
    const id = '6b0f3c1e-8a55-4c0e-9d3b-2f1f6f0f9a11';
    expect(agentPortrait(id)).toEqual(agentPortrait(id));
  });

  it('spreads many agents over every palette and eye tilt', () => {
    const portraits = Array.from({ length: 200 }, (_, index) =>
      agentPortrait(`agent-${index}`)
    );

    const palettes = new Set(portraits.map((item) => item.palette.name));
    const tilts = new Set(portraits.map((item) => item.eyeTilt));
    expect(palettes.size).toBe(PORTRAIT_PALETTES.length);
    expect(tilts.size).toBe(PORTRAIT_EYE_TILTS.length);
  });

  it('varies the eye tilt within one palette', () => {
    const blue = Array.from({ length: 200 }, (_, index) =>
      agentPortrait(`agent-${index}`)
    ).filter((item) => item.palette.name === 'blue');

    expect(new Set(blue.map((item) => item.eyeTilt)).size).toBe(3);
  });
});
