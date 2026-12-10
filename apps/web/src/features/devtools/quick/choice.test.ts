import { afterEach, describe, expect, it, vi } from 'vitest';
import { moved, shownControls, toggled } from './choice';
import type { OfferedControl } from './registry';

const STORAGE_KEY = 'macro:devtools:quick';

const control = (
  id: string,
  rest: Partial<OfferedControl> = {}
): OfferedControl => ({
  id,
  source: 'test',
  label: id,
  action: 'run',
  ...rest,
});

const ids = (controls: OfferedControl[]) => controls.map(({ id }) => id);

/** The module as a page load gets it: it restores when it is first imported. */
async function loadChoice() {
  vi.resetModules();
  return await import('./choice');
}

afterEach(() => localStorage.clear());

describe('the controls the row shows', () => {
  const offered = [
    control('dark', { default: true }),
    control('record', { default: true }),
    control('flag'),
  ];

  it('shows the defaults, as offered, until the user chooses', () => {
    expect(ids(shownControls(offered, undefined))).toEqual(['dark', 'record']);
  });

  it('shows the chosen controls in the chosen order, without one no longer offered', () => {
    const choice = ['flag', 'removed-flag', 'dark'];

    expect(ids(shownControls(offered, choice))).toEqual(['flag', 'dark']);
  });

  it('shows nothing when the user chose nothing', () => {
    expect(shownControls(offered, [])).toEqual([]);
  });

  it('adds a control that matters now after the chosen ones, once', () => {
    const now = [...offered, control('reload', { always: true })];

    expect(ids(shownControls(now, ['flag']))).toEqual(['flag', 'reload']);
    expect(ids(shownControls(now, ['reload', 'flag']))).toEqual([
      'reload',
      'flag',
    ]);
  });
});

describe('changing the choice', () => {
  it('adds a control at the end and removes one that is chosen', () => {
    expect(toggled(['a', 'b'], 'c')).toEqual(['a', 'b', 'c']);
    expect(toggled(['a', 'b'], 'a')).toEqual(['b']);
  });

  it('moves a control one place, and leaves it at either end', () => {
    expect(moved(['a', 'b', 'c'], 'c', -1)).toEqual(['a', 'c', 'b']);
    expect(moved(['a', 'b', 'c'], 'a', 1)).toEqual(['b', 'a', 'c']);
    expect(moved(['a', 'b', 'c'], 'a', -1)).toEqual(['a', 'b', 'c']);
    expect(moved(['a', 'b', 'c'], 'c', 1)).toEqual(['a', 'b', 'c']);
  });
});

describe('the saved choice', () => {
  it('survives a reload, in its order', async () => {
    const beforeReload = await loadChoice();
    beforeReload.setQuickChoice(['flags:enable-x', 'capture:recording']);

    const { quickChoice } = await loadChoice();

    expect(quickChoice()).toEqual(['flags:enable-x', 'capture:recording']);
  });

  it('goes back to the defaults when the user resets it', async () => {
    const beforeReload = await loadChoice();
    beforeReload.setQuickChoice(['capture:recording']);
    beforeReload.setQuickChoice(undefined);

    const { quickChoice } = await loadChoice();

    expect(quickChoice()).toBeUndefined();
  });

  it('starts from the defaults when storage holds something else', async () => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ ids: ['a'] }));

    const { quickChoice } = await loadChoice();

    expect(quickChoice()).toBeUndefined();
  });
});
