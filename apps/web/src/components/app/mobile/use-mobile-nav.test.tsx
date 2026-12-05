import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useMobileNavNavigate } from './use-mobile-nav';

const mocks = vi.hoisted(() => ({
  shown: 'mail',
  returnToList: vi.fn((_splitId: string) => false),
  openWithSplit: vi.fn(),
}));

vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => ({
    activeSplit: () => ({
      id: 'split',
      content: () => ({ type: 'component', id: mocks.shown }),
    }),
    listReturns: { returnToList: mocks.returnToList },
  }),
}));
vi.mock('../split-layout/layout', () => ({
  useSplitLayout: () => ({
    openWithSplit: mocks.openWithSplit,
    replaceAllSplits: vi.fn(),
  }),
}));
vi.mock('@core/constant/SettingsState', () => ({
  useSettingsState: () => ({ toggleSettings: vi.fn() }),
}));
vi.mock(
  '@app/features/notifications-inbox/use-unified-notifications-flag',
  () => ({ useUnifiedNotificationsFlag: () => () => false })
);
vi.mock('@core/mobile/isNativeMobilePlatform', () => ({
  isNativeMobilePlatform: () => false,
}));

function tap(id: Parameters<ReturnType<typeof useMobileNavNavigate>>[0]) {
  createRoot((dispose) => {
    useMobileNavNavigate()(id);
    dispose();
  });
}

afterEach(() => {
  mocks.returnToList.mockReset();
  mocks.returnToList.mockImplementation(() => false);
  mocks.openWithSplit.mockReset();
});

describe('useMobileNavNavigate', () => {
  it('takes the shown view from its open item back to its list on a second tap', () => {
    mocks.returnToList.mockImplementation(() => true);
    tap('mail');
    expect(mocks.returnToList).toHaveBeenCalledExactlyOnceWith('split');
    expect(mocks.openWithSplit).not.toHaveBeenCalled();
  });

  it('opens the shown view as before when it is already at its list', () => {
    tap('mail');
    expect(mocks.returnToList).toHaveBeenCalledOnce();
    expect(mocks.openWithSplit).toHaveBeenCalledOnce();
  });

  it('takes an open project back to the Projects list from the Tasks button', () => {
    mocks.shown = 'tasks-projects';
    mocks.returnToList.mockImplementation(() => true);
    tap('tasks');
    mocks.shown = 'mail';
    expect(mocks.returnToList).toHaveBeenCalledExactlyOnceWith('split');
    expect(mocks.openWithSplit).not.toHaveBeenCalled();
  });

  it('opens another view without asking the shown one for its list', () => {
    mocks.returnToList.mockImplementation(() => true);
    tap('tasks');
    expect(mocks.returnToList).not.toHaveBeenCalled();
    expect(mocks.openWithSplit).toHaveBeenCalledOnce();
  });
});
