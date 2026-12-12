import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useDockBadge } from './useDockBadge';

const mocks = vi.hoisted(() => ({
  isMac: true,
  count: undefined as unknown as () => number | undefined,
  has: (() => false) as () => boolean,
  setBadgeLabel: vi.fn(async (_label?: string) => {}),
  reportError: vi.fn(),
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
vi.mock('@macro-inc/observability', () => ({
  Telemetry: { error: mocks.reportError },
}));
vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({ setBadgeLabel: mocks.setBadgeLabel }),
}));

let dispose: VoidFunction;
afterEach(() => {
  dispose?.();
  mocks.isMac = true;
  mocks.has = () => false;
  mocks.setBadgeLabel.mockReset();
  mocks.setBadgeLabel.mockImplementation(async () => {});
  mocks.reportError.mockClear();
});

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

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

  it('stops asking a native build without the badge capability, quietly', async () => {
    vi.resetModules();
    const { useDockBadge: freshUseDockBadge } = await import('./useDockBadge');
    mocks.setBadgeLabel.mockRejectedValueOnce(
      'Command plugin:window|set_badge_label not allowed by ACL'
    );
    const [count, setCount] = createSignal<number | undefined>(3);
    mocks.count = count;
    createRoot((d) => {
      dispose = d;
      freshUseDockBadge();
    });
    await flush();
    expect(mocks.setBadgeLabel).toHaveBeenCalledTimes(1);

    setCount(4);
    await flush();
    dispose();
    await flush();
    expect(mocks.setBadgeLabel).toHaveBeenCalledTimes(1);
    expect(mocks.reportError).not.toHaveBeenCalled();
  });

  it('still reports other badge failures', async () => {
    vi.resetModules();
    const { useDockBadge: freshUseDockBadge } = await import('./useDockBadge');
    mocks.setBadgeLabel.mockRejectedValueOnce(new Error('window closed'));
    const [count, setCount] = createSignal<number | undefined>(3);
    mocks.count = count;
    createRoot((d) => {
      dispose = d;
      freshUseDockBadge();
    });
    await flush();
    expect(mocks.reportError).toHaveBeenCalledTimes(1);

    setCount(4);
    await flush();
    expect(mocks.setBadgeLabel).toHaveBeenLastCalledWith('4');
  });
});
