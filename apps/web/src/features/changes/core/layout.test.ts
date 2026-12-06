import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { createPaneViewState } from '../pane-view-state';
import {
  clampChangesShare,
  DEFAULT_CHANGES_SHARE,
  ensureChangesVisible,
  isChangesVisible,
  isHostVisible,
  toggleChanges,
  toggleSpotlight,
} from './layout';

const history = vi.hoisted(() => ({ owned: true, setSearch: vi.fn() }));
vi.mock('@app/lib/split-router', () => ({
  useOwnsSearchNamespace: () => () => history.owned,
  createSearchParams: () => [
    { pane: 'closed', style: 'unified' },
    history.setSearch,
  ],
}));

describe('layout moves', () => {
  it('toggles the pane from the session header', () => {
    expect(toggleChanges('closed')).toBe('split');
    expect(toggleChanges('split')).toBe('closed');
    expect(toggleChanges('full')).toBe('closed');
  });

  it('spotlights and comes back', () => {
    expect(toggleSpotlight('split')).toBe('full');
    expect(toggleSpotlight('full')).toBe('split');
    expect(toggleSpotlight('closed')).toBe('full');
  });

  it('only opens a closed pane', () => {
    expect(ensureChangesVisible('closed')).toBe('split');
    expect(ensureChangesVisible('full')).toBe('full');
    expect(ensureChangesVisible('split')).toBe('split');
  });

  it('knows which panes are on screen', () => {
    expect(isChangesVisible('closed')).toBe(false);
    expect(isHostVisible('full')).toBe(false);
    expect(isChangesVisible('split') && isHostVisible('split')).toBe(true);
  });
});

describe('clampChangesShare', () => {
  it('keeps the share inside the bounds and recovers from junk', () => {
    expect(clampChangesShare(10)).toBe(22);
    expect(clampChangesShare(90)).toBe(74);
    expect(clampChangesShare(50)).toBe(50);
    expect(clampChangesShare(Number.NaN)).toBe(DEFAULT_CHANGES_SHARE);
  });
});

describe('host-owned Changes history', () => {
  it.each([undefined, 'replace'] as const)(
    'preserves the %s layout-history policy',
    (policy) => {
      history.setSearch.mockClear();
      const view = createPaneViewState(policy);
      view.setLayout('split');
      view.setLayout('closed');
      view.setDiffStyle('split');
      expect(history.setSearch.mock.calls).toEqual([
        [{ pane: 'split' }, { history: policy ?? 'push' }],
        [{ pane: 'closed' }, { history: policy ?? 'push' }],
        [{ style: 'split' }, { history: 'replace' }],
      ]);
    }
  );
  it('keeps preview-local tabs out of route history', () => {
    history.owned = false;
    history.setSearch.mockClear();
    createRoot((dispose) => {
      const view = createPaneViewState('replace');
      view.setLayout('split');
      expect(view.layout()).toBe('split');
      view.setLayout('closed');
      expect(view.layout()).toBe('closed');
      expect(history.setSearch).not.toHaveBeenCalled();
      dispose();
    });
    history.owned = true;
  });
});
