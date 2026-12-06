import { simulate, step } from '@macro-inc/machine';
import { describe, expect, it } from 'vitest';
import {
  assignKeyTips,
  type KeyTipEvent,
  type KeyTipState,
  keyTipsDef,
  matchKeyTip,
} from './keytips';

/** No KeyTip may start another, or typing it would stop short. */
function prefixFree(tips: string[]) {
  return tips.every((a, i) =>
    tips.every((b, j) => i === j || !b.startsWith(a))
  );
}

describe('assigning KeyTips', () => {
  it("keeps PowerPoint's letters for common commands", () => {
    const tips = assignKeyTips(['Paste', 'Bold', 'Italic', 'Font size']);
    expect(tips).toEqual(['V', '1', '2', 'FS']);
  });
  it('gives the rest their first letter, or two when it is shared', () => {
    const tips = assignKeyTips(['Paste', 'Gradient', 'Glow', 'Outline']);
    expect(tips[0]).toBe('V');
    expect(tips[3]).toBe('O');
    expect(tips[1]).toHaveLength(2);
    expect(tips[2]).toHaveLength(2);
    expect(tips[1][0]).toBe('G');
    expect(prefixFree(tips)).toBe(true);
  });
  it('never lets a letter start a two-letter KeyTip', () => {
    // "Font size" keeps FS, so the other F names cannot take F alone.
    const tips = assignKeyTips(['Font size', 'Fill', 'Format']);
    expect(tips[0]).toBe('FS');
    expect(tips.every(Boolean)).toBe(true);
    expect(prefixFree(tips)).toBe(true);
  });
  it('stays unique over a long row of look-alike names', () => {
    const labels = Array.from({ length: 60 }, (_, i) => `Shape ${i}`);
    const tips = assignKeyTips(labels, () => undefined);
    expect(new Set(tips).size).toBe(labels.length);
    expect(tips.every(Boolean)).toBe(true);
    expect(prefixFree(tips)).toBe(true);
  });
  it('matches typed letters to one KeyTip, a start of several, or none', () => {
    const tips = ['FS', 'FF', 'V'];
    expect(matchKeyTip(tips, 'V')).toEqual({ kind: 'exact', index: 2 });
    expect(matchKeyTip(tips, 'F')).toEqual({ kind: 'partial' });
    expect(matchKeyTip(tips, 'Q')).toEqual({ kind: 'none' });
  });
});

describe('KeyTip levels', () => {
  const levels = (events: KeyTipEvent[]) =>
    simulate(keyTipsDef, { t: 'off' }, events).steps.map((s) =>
      s.result === 'ignored' ? 'ignored' : s.result.state.t
    );
  it('Alt shows the tabs; a tab opens its commands, a command its menu', () => {
    expect(
      levels([
        { t: 'toggle' },
        { t: 'opened', level: 'commands' },
        { t: 'opened', level: 'menu' },
      ])
    ).toEqual(['tabs', 'commands', 'menu']);
  });
  it('a submenu is a new menu state, so its KeyTips are measured again', () => {
    const menu: KeyTipState = { t: 'menu', depth: 0 };
    expect(
      step(keyTipsDef, menu, { t: 'opened', level: 'menu' })?.state
    ).toEqual({ t: 'menu', depth: 1 });
  });
  it('Escape goes up a level at a time, to off', () => {
    expect(
      levels([
        { t: 'toggle' },
        { t: 'opened', level: 'commands' },
        { t: 'opened', level: 'menu' },
        { t: 'back' },
        { t: 'back' },
        { t: 'back' },
      ])
    ).toEqual(['tabs', 'commands', 'menu', 'commands', 'tabs', 'off']);
  });
  it('nothing but Alt or F10 starts them', () => {
    expect(
      step(keyTipsDef, { t: 'off' }, { t: 'opened', level: 'commands' })
    ).toBeUndefined();
    expect(step(keyTipsDef, { t: 'off' }, { t: 'back' })).toBeUndefined();
  });
});
