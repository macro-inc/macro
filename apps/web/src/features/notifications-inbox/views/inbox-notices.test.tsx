import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { toaster } from '@kobalte/core/toast';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { INBOX_ANNOUNCEMENTS } from './inbox-notices';

const mobile = vi.hoisted(() => ({ value: false }));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => mobile.value }));
vi.mock('@core/component/UploadProgress/UploadProgressIndicator', () => ({
  UploadProgressIndicator: () => null,
}));

beforeEach(() => {
  mobile.value = false;
  vi.useFakeTimers();
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});
afterEach(() => {
  toaster.clear();
  cleanup();
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const openNotices = () =>
  [...document.querySelectorAll('[data-macro-toast]')].filter(
    (notice) => !notice.hasAttribute('data-closed')
  );

it('announces a run of dones in one notice whose Undo is the latest', () => {
  render(() => <ToastRegion />);
  const undos = [vi.fn(async () => {}), vi.fn(async () => {})];
  const [takeBackFirst] = undos.map((undo) =>
    INBOX_ANNOUNCEMENTS.announceDone(1, undo)
  );

  expect(openNotices()).toHaveLength(1);
  takeBackFirst();
  expect(openNotices()).toHaveLength(1);
  fireEvent.click(screen.getByRole('button', { name: 'Undo' }));
  expect(undos[1]).toHaveBeenCalledOnce();
  expect(undos[0]).not.toHaveBeenCalled();
});

it('announces nothing on phones', () => {
  mobile.value = true;
  render(() => <ToastRegion />);
  INBOX_ANNOUNCEMENTS.announceDone(1, async () => {})();

  expect(openNotices()).toHaveLength(0);
});
