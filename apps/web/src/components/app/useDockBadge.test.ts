import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useDockBadge } from './useDockBadge';

const mocks = vi.hoisted(() => ({
  isMac: true,
  count: undefined as unknown as () => number | undefined,
  has: (() => false) as () => boolean,
  setBadgeLabel: vi.fn(async (_label?: string) => {}),
}));

vi.mock('@core/util/platform', () => ({
  isMacDesktopPlatform: () => mocks.isMac,
}));
vi.mock('@components/app/use-navigation-unread', () => ({
  useNavigationUnread: () => ({
    count: () => mocks.count(),
    has: () => mocks.has(),
  }),
}));
vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({ setBadgeLabel: mocks.setBadgeLabel }),
}));

let dispose: VoidFunction;
afterEach(() => {
  dispose?.();
  mocks.isMac = true;
  mocks.has = () => false;
  mocks.setBadgeLabel.mockClear();
});

describe('useDockBadge', () => {
  it('shows the unread count and clears it when everything is read', async () => {
    const [count, setCount] = createSignal<number | undefined>(3);
    mocks.count = count;
    createRoot((d) => {
      dispose = d;
      useDockBadge();
    });
    await Promise.resolve();
    expect(mocks.setBadgeLabel).toHaveBeenLastCalledWith('3');

    setCount(1);
    await Promise.resolve();
    expect(mocks.setBadgeLabel).toHaveBeenLastCalledWith('1');

    setCount(0);
    await Promise.resolve();
    expect(mocks.setBadgeLabel).toHaveBeenLastCalledWith(undefined);
  });

  it('shows a dot when something is unread but no number is known', async () => {
    mocks.count = () => undefined;
    mocks.has = () => true;
    createRoot((d) => {
      dispose = d;
      useDockBadge();
    });
    await Promise.resolve();
    expect(mocks.setBadgeLabel).toHaveBeenLastCalledWith('•');
  });

  it('clears the badge when the app unmounts', async () => {
    mocks.count = () => 2;
    createRoot((d) => {
      dispose = d;
      useDockBadge();
    });
    await Promise.resolve();
    dispose();
    expect(mocks.setBadgeLabel).toHaveBeenLastCalledWith(undefined);
  });

  it('does nothing outside the macOS desktop app', async () => {
    mocks.isMac = false;
    mocks.count = () => 5;
    createRoot((d) => {
      dispose = d;
      useDockBadge();
    });
    await Promise.resolve();
    expect(mocks.setBadgeLabel).not.toHaveBeenCalled();
  });
});
