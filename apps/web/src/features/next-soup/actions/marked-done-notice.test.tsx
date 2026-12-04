import { toast } from '@core/component/Toast/Toast';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { toaster } from '@kobalte/core/toast';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createMarkedDoneNotice } from './marked-done-notice';

const mobile = vi.hoisted(() => ({ value: false }));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => mobile.value }));
vi.mock('@core/component/UploadProgress/UploadProgressIndicator', () => ({
  UploadProgressIndicator: () => null,
}));

beforeEach(() => {
  mobile.value = false;
  vi.useFakeTimers();
  // jsdom has no pointer capture, which the toast reads as a press ends.
  Element.prototype.hasPointerCapture = () => false;
  Element.prototype.releasePointerCapture = () => undefined;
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

/** Marks `count` items done in a row; returns each done's Undo. */
function markDoneInARow(count: number) {
  return Array.from({ length: count }, () => {
    const undo = vi.fn();
    const notice = createMarkedDoneNotice(undo);
    notice.show('Marked as done');
    return { undo, notice };
  });
}

it('keeps one notice through a run of dones, with the latest done’s Undo', () => {
  render(() => <ToastRegion />);
  const dones = markDoneInARow(5);

  expect(openNotices()).toHaveLength(1);
  fireEvent.click(screen.getByRole('button', { name: 'Undo' }));
  expect(dones[4].undo).toHaveBeenCalledOnce();
  for (const done of dones.slice(0, 4))
    expect(done.undo).not.toHaveBeenCalled();
});

it('leaves the keyboard where it was when its Undo is clicked', async () => {
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(() => (
    <>
      <input aria-label="Task title" />
      <ToastRegion />
    </>
  ));
  const field = screen.getByRole('textbox', { name: 'Task title' });
  field.focus();
  const [done] = markDoneInARow(1);

  await user.click(screen.getByRole('button', { name: 'Undo' }));
  expect(done.undo).toHaveBeenCalledOnce();
  expect(document.activeElement).toBe(field);
});

it('leaves the latest done’s notice up when an earlier done is undone', () => {
  render(() => <ToastRegion />);
  const [first, second] = markDoneInARow(2);

  first.notice.dismiss();
  expect(openNotices()).toHaveLength(1);
  second.notice.dismiss();
  expect(openNotices()).toHaveLength(0);
});

it('closes for good on ×, and the next done opens a fresh notice', () => {
  render(() => <ToastRegion />);
  const [first] = markDoneInARow(1);

  fireEvent.click(screen.getByRole('button', { name: 'Close' }));
  expect(openNotices()).toHaveLength(0);
  const [next] = markDoneInARow(1);
  first.notice.dismiss();
  expect(openNotices()).toHaveLength(1);
  fireEvent.click(screen.getByRole('button', { name: 'Undo' }));
  expect(next.undo).toHaveBeenCalledOnce();
  expect(first.undo).not.toHaveBeenCalled();
});

it('leaves 3 seconds after the latest done', () => {
  render(() => <ToastRegion />);
  markDoneInARow(1);
  vi.advanceTimersByTime(2_000);
  markDoneInARow(1);
  vi.advanceTimersByTime(2_000);
  expect(openNotices()).toHaveLength(1);
  vi.advanceTimersByTime(1_100);
  expect(openNotices()).toHaveLength(0);
});

it('opens the next done in front of a toast that opened after the notice', () => {
  render(() => <ToastRegion />);
  markDoneInARow(1);
  toast.failure('Failed to mark as done', { stack: true });
  const [latest] = markDoneInARow(1);
  vi.advanceTimersByTime(200);

  const notices = openNotices();
  expect(notices).toHaveLength(2);
  expect(notices.at(-1)?.textContent).toContain('Marked as done');
  fireEvent.click(screen.getByRole('button', { name: 'Undo' }));
  expect(latest.undo).toHaveBeenCalledOnce();
});

it('shows a done that only partly applied as a notice of its own', () => {
  render(() => <ToastRegion />);
  markDoneInARow(1);
  const partial = createMarkedDoneNotice(vi.fn());
  partial.alert('Marked 1 of 2 items as done');
  markDoneInARow(1);

  expect(openNotices()).toHaveLength(2);
  expect(screen.getByText('Marked 1 of 2 items as done')).toBeTruthy();
  partial.dismiss();
  expect(openNotices()).toHaveLength(1);
});

it('shows nothing on phones', () => {
  mobile.value = true;
  render(() => <ToastRegion />);
  const [done] = markDoneInARow(3);
  createMarkedDoneNotice(vi.fn()).alert('Marked 1 of 2 items as done');

  expect(openNotices()).toHaveLength(0);
  done.notice.dismiss();
});
