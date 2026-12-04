import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createGlobalSearchOpener } from './open-search';

const mocks = vi.hoisted(() => ({
  navigate: vi.fn(),
  override: vi.fn(),
  activate: vi.fn(),
  active: false,
  mounted: true,
  room: true,
  replace: vi.fn(),
  openedSplitIds: [] as string[],
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit: mocks.navigate }),
}));
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => ({
    canAppendSplit: () => mocks.room,
    activeSplit: () =>
      mocks.active
        ? {
            id: 'active',
            content: () => ({ type: 'component', id: 'search' }),
            activate: mocks.activate,
          }
        : undefined,
  }),
}));
vi.mock('./soup-view/search-controllers', () => ({
  getSearchSplit: (splitId: string) => {
    mocks.openedSplitIds.push(splitId);
    return mocks.mounted ? { applyOverrides: mocks.override } : undefined;
  },
}));
const search = {
  query: 'budget',
  filters: { include: { channelSenderId: ['macro|julia@macro.com'] } },
  clientFilters: { and: ['search-supported'], or: ['channels'] },
};
beforeEach(() => {
  vi.clearAllMocks();
  mocks.navigate.mockReturnValue({ status: 'opened', split: { id: 'new' } });
  mocks.active = false;
  mocks.mounted = true;
  mocks.room = true;
  mocks.openedSplitIds = [];
});
describe('global Search navigation', () => {
  it('applies new query and filters directly when Search is already active', () => {
    mocks.active = true;
    createGlobalSearchOpener('kommand-menu')(search);
    expect(mocks.override).toHaveBeenCalledWith(search);
    expect(mocks.activate).toHaveBeenCalledOnce();
    expect(mocks.navigate).not.toHaveBeenCalled();
  });
  it('carries the complete filter state to a new entry, including an unmounted Search view', () => {
    mocks.active = true;
    mocks.mounted = false;
    createGlobalSearchOpener('kommand-menu')(search);
    expect(mocks.navigate).toHaveBeenCalledWith(
      expect.objectContaining({
        params: {
          initialQuery: search.query,
          initialFilters: search.filters,
          initialClientFilters: search.clientFilters,
        },
      }),
      expect.objectContaining({ allowDuplicate: true })
    );
  });
  it('applies the search to Search already open in another split', () => {
    mocks.navigate.mockReturnValue({
      status: 'reused',
      owner: 'other',
      split: { id: 'other', replace: mocks.replace },
    });
    createGlobalSearchOpener('kommand-menu')(search);
    expect(mocks.navigate).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'search' }),
      expect.objectContaining({ allowDuplicate: false, preferNewSplit: false })
    );
    expect(mocks.openedSplitIds).toEqual(['other']);
    expect(mocks.override).toHaveBeenCalledWith(search);
    expect(mocks.replace).not.toHaveBeenCalled();
  });
  it('gives Search open in another split a new entry before its view registers', () => {
    mocks.mounted = false;
    mocks.navigate.mockReturnValue({
      status: 'reused',
      owner: 'other',
      split: { id: 'other', replace: mocks.replace },
    });
    createGlobalSearchOpener('kommand-menu')(search);
    expect(mocks.replace).toHaveBeenCalledWith({
      next: expect.objectContaining({
        id: 'search',
        params: expect.objectContaining({ initialQuery: search.query }),
      }),
      referredFrom: 'kommand-menu',
    });
  });
  it('takes Search open in another split when a new split would not fit', () => {
    mocks.room = false;
    createGlobalSearchOpener('kommand-menu')(search, true);
    expect(mocks.navigate).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'search' }),
      expect.objectContaining({ allowDuplicate: false, preferNewSplit: true })
    );
  });
  it('opens a second Search only when asked for a new split', () => {
    createGlobalSearchOpener('kommand-menu')(search, true);
    expect(mocks.navigate).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'search' }),
      expect.objectContaining({ allowDuplicate: true, preferNewSplit: true })
    );
    expect(mocks.override).not.toHaveBeenCalled();
  });
  it('leaves Search to open in the active split when no split shows it', () => {
    createGlobalSearchOpener('kommand-menu')(search);
    expect(mocks.navigate).toHaveBeenCalledOnce();
    expect(mocks.navigate).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'search' }),
      expect.objectContaining({ allowDuplicate: false, preferNewSplit: false })
    );
    expect(mocks.override).not.toHaveBeenCalled();
    expect(mocks.replace).not.toHaveBeenCalled();
  });
});
