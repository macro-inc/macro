import { toaster } from '@kobalte/core/toast';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  desktopPromptReach,
  EMPTY_DESKTOP_PROMPT_REACH,
  setDesktopPromptReach,
} from './desktop-prompt-reach';
import { toast } from './Toast';
import { ToastRegion } from './ToastRegion';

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
  setDesktopPromptReach(EMPTY_DESKTOP_PROMPT_REACH);
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it('keeps three desktop notices and queues the next until a slot opens', () => {
  render(() => <ToastRegion />);
  const first = toast.success('First saved', { stack: true });
  toast.success('Second saved', { stack: true });
  toast.success('Third saved', { stack: true });
  toast.success('Fourth saved', { stack: true });
  expect(screen.getByText('First saved')).toBeTruthy();
  expect(screen.getByText('Third saved')).toBeTruthy();
  expect(screen.queryByText('Fourth saved')).toBeNull();
  toast.dismiss(first!);
  expect(screen.queryByText('First saved')).toBeNull();
  expect(screen.getByText('Fourth saved')).toBeTruthy();
});

it('preserves an earlier failure action when the next failure opts out of deduplication', () => {
  render(() => <ToastRegion />);
  const retryFirst = vi.fn();
  const retrySecond = vi.fn();
  toast.failure('Folder creation failed', {
    actions: [{ label: 'Retry first', onClick: retryFirst }],
  });
  toast.failure('Folder creation failed', {
    stack: true,
    actions: [{ label: 'Retry second', onClick: retrySecond }],
  });
  fireEvent.click(screen.getByRole('button', { name: 'Retry first' }));
  fireEvent.click(screen.getByRole('button', { name: 'Retry second' }));
  expect(retryFirst).toHaveBeenCalledOnce();
  expect(retrySecond).toHaveBeenCalledOnce();
});

it('still replaces stacked failure notices on mobile', () => {
  mobile.value = true;
  render(() => <ToastRegion />);
  toast.failure('Earlier failure', { stack: true });
  toast.failure('Latest failure', { stack: true });
  expect(screen.queryByText('Earlier failure')).toBeNull();
  expect(screen.getByText('Latest failure')).toBeTruthy();
});

it('keeps persistent prompts separate from transient notices', () => {
  render(() => <ToastRegion />);
  toast.custom(
    { title: 'Reconnect account' },
    { persistent: true, region: 'prompt-region' }
  );
  toast.success('Saved', { stack: true });
  vi.advanceTimersByTime(5000);
  expect(
    screen
      .getByText('Saved')
      .closest('[data-macro-toast]')
      ?.hasAttribute('data-closed')
  ).toBe(true);
  expect(screen.getByText('Reconnect account')).toBeTruthy();
});

it('pauses the entire list while a user is reading it', () => {
  render(() => <ToastRegion />);
  toast.success('Reading this notice', { stack: true, duration: 1000 });
  const list = screen.getByText('Reading this notice').closest('ol')!;
  vi.advanceTimersByTime(300);
  fireEvent.pointerMove(list);
  vi.advanceTimersByTime(5000);
  expect(
    screen
      .getByText('Reading this notice')
      .closest('[data-macro-toast]')
      ?.hasAttribute('data-opened')
  ).toBe(true);
  fireEvent.pointerLeave(list);
  vi.advanceTimersByTime(800);
  expect(
    screen
      .getByText('Reading this notice')
      .closest('[data-macro-toast]')
      ?.hasAttribute('data-closed')
  ).toBe(true);
});

it('keeps keyboard-focused actions alive until focus leaves the list', () => {
  render(() => <ToastRegion />);
  toast.success('Keyboard notice', {
    stack: true,
    duration: 1000,
    actions: [{ label: 'Undo', onClick: vi.fn() }],
  });
  const action = screen.getByRole('button', { name: 'Undo' });
  fireEvent.focusIn(action);
  vi.advanceTimersByTime(5000);
  expect(
    screen
      .getByText('Keyboard notice')
      .closest('[data-macro-toast]')
      ?.hasAttribute('data-opened')
  ).toBe(true);
  fireEvent.focusOut(action, { relatedTarget: document.body });
  vi.advanceTimersByTime(1100);
  expect(
    screen
      .getByText('Keyboard notice')
      .closest('[data-macro-toast]')
      ?.hasAttribute('data-closed')
  ).toBe(true);
});

it('leaves the keyboard where it was when an action that keeps it is clicked', async () => {
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(() => (
    <>
      <input aria-label="Draft" />
      <ToastRegion />
    </>
  ));
  const field = screen.getByRole('textbox', { name: 'Draft' });
  field.focus();
  const undo = vi.fn();
  toast.success('Marked as done', {
    stack: true,
    actions: [{ label: 'Undo', onClick: undo, keepFocus: true }],
  });

  await user.click(screen.getByRole('button', { name: 'Undo' }));
  expect(undo).toHaveBeenCalledOnce();
  expect(document.activeElement).toBe(field);
});

it('leaves the keyboard where it was when a notice is closed with its ×', async () => {
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(() => (
    <>
      <input aria-label="Draft" />
      <ToastRegion />
    </>
  ));
  const field = screen.getByRole('textbox', { name: 'Draft' });
  field.focus();
  toast.success('Marked as done', {
    stack: true,
    dismissStyle: 'icon',
    actions: [{ label: 'Undo', onClick: vi.fn() }],
  });

  await user.click(screen.getByRole('button', { name: 'Close' }));
  expect(
    screen
      .getByText('Marked as done')
      .closest('[data-macro-toast]')
      ?.hasAttribute('data-closed')
  ).toBe(true);
  expect(document.activeElement).toBe(field);
});

it('leaves the keyboard where it was when a notice is dismissed', async () => {
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(() => (
    <>
      <input aria-label="Draft" />
      <ToastRegion />
    </>
  ));
  const field = screen.getByRole('textbox', { name: 'Draft' });
  field.focus();
  toast.custom(
    {
      title: 'Action required',
      content: () => 'Reconnect to continue syncing.',
      actions: [{ label: 'Reconnect', onClick: vi.fn() }],
    },
    { persistent: true }
  );

  await user.click(screen.getByRole('button', { name: 'Dismiss' }));
  expect(
    screen
      .getByText('Action required')
      .closest('[data-macro-toast]')
      ?.hasAttribute('data-closed')
  ).toBe(true);
  expect(document.activeElement).toBe(field);
});

it('leaves the keyboard where it was when a notice’s text is clicked, and the notice still times out', async () => {
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(() => (
    <>
      <input aria-label="Draft" />
      <ToastRegion />
    </>
  ));
  const field = screen.getByRole('textbox', { name: 'Draft' });
  field.focus();
  toast.success('Restore requested');
  const title = screen.getByText('Restore requested');
  const notice = title.closest('[data-macro-toast]');

  await user.click(title);
  expect(document.activeElement).toBe(field);

  await user.unhover(title);
  await vi.advanceTimersByTimeAsync(5000);
  expect(notice?.hasAttribute('data-closed')).toBe(true);
});

it('leaves the keyboard where it was after a right-click on a notice, or a press released off it', async () => {
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(() => (
    <>
      <input aria-label="Draft" />
      <ToastRegion />
    </>
  ));
  const field = screen.getByRole('textbox', { name: 'Draft' });
  field.focus();
  toast.success('Restore requested');
  const title = screen.getByText('Restore requested');

  await user.pointer({ keys: '[MouseRight]', target: title });
  expect(document.activeElement).toBe(field);

  await user.pointer([
    { keys: '[MouseLeft>]', target: title },
    { target: document.body },
    { keys: '[/MouseLeft]' },
  ]);
  expect(document.activeElement).toBe(field);
});

it('lets a press select a notice’s text where its content allows selection', async () => {
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(() => (
    <>
      <input aria-label="Draft" />
      <ToastRegion />
    </>
  ));
  screen.getByRole('textbox', { name: 'Draft' }).focus();
  toast.custom({
    title: 'Upload failed',
    content: () => (
      <p>
        <span style={{ 'user-select': 'text' }}>
          Error 4021: quota exceeded
        </span>
      </p>
    ),
  });
  const reason = screen.getByText('Error 4021: quota exceeded');

  await user.pointer([
    { keys: '[MouseLeft>]', target: reason, offset: 0 },
    { offset: 10 },
    { keys: '[/MouseLeft]' },
  ]);
  expect(getSelection()?.toString()).toBe('Error 4021');
});

it('keeps the keyboard on a notice reached from the keyboard when its text is clicked', async () => {
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(() => (
    <>
      <input aria-label="Draft" />
      <ToastRegion />
    </>
  ));
  toast.success('Restore requested');
  const title = screen.getByText('Restore requested');
  const notice = title.closest<HTMLElement>('[data-macro-toast]');
  notice?.focus();

  await user.click(title);
  expect(document.activeElement).toBe(notice);
});

it('preserves actions and only reports explicit dismissal as a user dismissal', () => {
  render(() => <ToastRegion />);
  const action = vi.fn();
  const onUserDismiss = vi.fn();
  toast.custom(
    {
      title: 'Action required',
      content: () => 'Reconnect to continue syncing.',
      actions: [{ label: 'Reconnect', onClick: action }],
    },
    { persistent: true, onUserDismiss }
  );
  fireEvent.click(screen.getByRole('button', { name: 'Reconnect' }));
  expect(action).toHaveBeenCalledOnce();
  expect(onUserDismiss).not.toHaveBeenCalled();
  expect(screen.queryByRole('button', { name: 'Close' })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
  expect(onUserDismiss).toHaveBeenCalledOnce();
  expect(
    screen
      .getByText('Action required')
      .closest('[data-macro-toast]')
      ?.hasAttribute('data-closed')
  ).toBe(true);
});

it('does not nest buttons inside the dismiss button', () => {
  render(() => <ToastRegion />);
  toast.success('Accessible notice', { stack: true });
  const close = screen.getByRole('button', { name: 'Close' });
  expect(close.querySelector('button')).toBeNull();
});

it('remembers an explicit dismissal when the toast region remounts', () => {
  const first = render(() => <ToastRegion />);
  toast.custom({ title: 'Dismissed prompt' }, { persistent: true });
  toast.custom({ title: 'Unanswered prompt' }, { persistent: true });

  const dismissed = screen
    .getByText('Dismissed prompt')
    .closest('[data-macro-toast]');
  expect(dismissed).not.toBeNull();
  fireEvent.click(dismissed!.querySelector('button')!);
  first.unmount();

  render(() => <ToastRegion />);
  expect(screen.queryByText('Dismissed prompt')).toBeNull();
  expect(screen.getByText('Unanswered prompt')).toBeTruthy();
});

it('keeps only the latest transient notice on mobile', () => {
  mobile.value = true;
  render(() => <ToastRegion />);
  toast.success('Older mobile notice', { stack: true });
  toast.success('Latest mobile notice', { stack: true });
  expect(screen.queryByText('Older mobile notice')).toBeNull();
  expect(screen.getByText('Latest mobile notice')).toBeTruthy();
});

it('keeps mobile prompt descriptions accessible', () => {
  mobile.value = true;
  render(() => <ToastRegion />);
  toast.custom(
    { title: 'Mobile prompt', content: () => 'Helpful details' },
    { persistent: true }
  );
  expect(screen.getByText('Helpful details')).toBeTruthy();
});

it('changes an open toast in place through each state of one process', () => {
  render(() => <ToastRegion />);
  const onDismiss = vi.fn();
  const id = toast.success('Sending…', {
    persistent: true,
    actions: [{ label: 'Undo', onClick: vi.fn() }],
    onDismiss,
  });
  vi.advanceTimersByTime(10_000);
  expect(screen.getByRole('button', { name: 'Undo' })).toBeTruthy();

  expect(toast.success('Sending…', { persistent: true, replace: id })).toBe(id);
  expect(screen.queryByRole('button', { name: 'Undo' })).toBeNull();
  vi.advanceTimersByTime(10_000);
  expect(toast.success('Email sent', { replace: id })).toBe(id);
  expect(screen.queryByText('Sending…')).toBeNull();
  const sent = screen.getByText('Email sent').closest('[data-macro-toast]');
  expect(sent?.hasAttribute('data-opened')).toBe(true);
  expect(sent?.hasAttribute('data-replaced')).toBe(true);
  expect(screen.getAllByRole('status', { hidden: true }).length).toBe(1);
  expect(onDismiss).not.toHaveBeenCalled();

  // The replacement keeps its own timing.
  vi.advanceTimersByTime(4600);
  expect(sent?.hasAttribute('data-closed')).toBe(true);
});

it('tells whether a toast is still the newest in its region', () => {
  render(() => <ToastRegion />);
  const first = toast.success('First saved', { stack: true })!;
  expect(toast.isNewest(first)).toBe(true);
  const second = toast.success('Second saved', { stack: true })!;
  expect(toast.isNewest(first)).toBe(false);
  toast.success('First saved again', { stack: true, replace: first });
  expect(toast.isNewest(first)).toBe(false);
  toast.dismiss(second);
  expect(toast.isNewest(first)).toBe(true);
  toast.dismiss(first);
  expect(toast.isNewest(first)).toBe(false);
});

it('counts loading and embedded toasts as newer than an open toast', async () => {
  render(() => <ToastRegion />);
  const saved = toast.success('Saved', { stack: true })!;
  const work = Promise.withResolvers<void>();
  const loading = toast.promise(work.promise, { loading: 'Deleting…' });
  expect(toast.isNewest(saved)).toBe(false);
  work.resolve();
  await loading;
  expect(toast.isNewest(saved)).toBe(true);

  const embedded = toast.embed(() => <span>Embedded</span>);
  expect(toast.isNewest(saved)).toBe(false);
  toast.dismiss(embedded);
  expect(toast.isNewest(saved)).toBe(true);
});

it('opens a new toast when the one it would replace has closed', () => {
  render(() => <ToastRegion />);
  const id = toast.success('Sending…', { persistent: true });
  toast.dismiss(id!);
  const next = toast.failure('Email failed to send', { replace: id });
  expect(next).not.toBe(id);
  expect(screen.getByText('Email failed to send')).toBeTruthy();
});

it('turns a timed toast persistent in place', () => {
  render(() => <ToastRegion />);
  const id = toast.success('Email queued to send');
  vi.advanceTimersByTime(3000);
  toast.failure('Email failed to send', { persistent: true, replace: id });
  vi.advanceTimersByTime(10_000);
  expect(
    screen
      .getByText('Email failed to send')
      .closest('[data-macro-toast]')
      ?.hasAttribute('data-opened')
  ).toBe(true);
});

it('lets the next mobile notice replace a persistent notice', () => {
  mobile.value = true;
  render(() => <ToastRegion />);
  toast.success('Sending…', { persistent: true });
  toast.success('Copied', { stack: true });
  expect(screen.queryByText('Sending…')).toBeNull();
  expect(screen.getByText('Copied')).toBeTruthy();
});

it('keeps a mobile notice in the slot when it changes in place', () => {
  mobile.value = true;
  render(() => <ToastRegion />);
  const id = toast.success('Sending…', { persistent: true });
  toast.success('Email sent', { replace: id });
  expect(screen.getByText('Email sent')).toBeTruthy();
  toast.success('Later notice', { stack: true });
  expect(screen.queryByText('Email sent')).toBeNull();
  expect(screen.getByText('Later notice')).toBeTruthy();
});

it('gives a timed toast its full time again when it changes in place', () => {
  render(() => <ToastRegion />);
  const id = toast.success('Email queued to send');
  vi.advanceTimersByTime(4000);
  toast.success('Email sent', { replace: id });
  vi.advanceTimersByTime(4000);
  expect(
    screen
      .getByText('Email sent')
      .closest('[data-macro-toast]')
      ?.hasAttribute('data-opened')
  ).toBe(true);
});

it('opens a new toast in place of one the mobile slot dismissed before it showed', () => {
  mobile.value = true;
  render(() => <ToastRegion />);
  toast.custom({ title: 'Email failed to send' }, { persistent: true });
  const queued = toast.success('Sending…');
  toast.success('Copied');
  const next = toast.success('Email sent', { replace: queued });
  expect(next).not.toBe(queued);
});

it('reports closing a toast that was dismissed before it showed', () => {
  render(() => <ToastRegion />);
  toast.success('First', { stack: true });
  toast.success('Second', { stack: true });
  toast.success('Third', { stack: true });
  const onDismiss = vi.fn();
  const queued = toast.success('Queued', { stack: true, onDismiss });
  toast.dismiss(queued!);
  toast.dismiss(queued!);
  expect(onDismiss).toHaveBeenCalledOnce();
});

it('publishes settled desktopPromptReach for persistent prompts and ignores transient notices alone', () => {
  const observers = new Map<Element, ResizeObserverCallback>();
  vi.stubGlobal(
    'ResizeObserver',
    class {
      private callback: ResizeObserverCallback;
      constructor(callback: ResizeObserverCallback) {
        this.callback = callback;
      }
      observe(target: Element) {
        observers.set(target, this.callback);
      }
      unobserve(target: Element) {
        observers.delete(target);
      }
      disconnect() {}
    }
  );

  const notifySize = (element: Element, width: number, height: number) => {
    element.getBoundingClientRect = () => new DOMRect(0, 0, width, height);
    const cb = observers.get(element);
    cb?.([{ target: element } as ResizeObserverEntry], {} as ResizeObserver);
  };

  render(() => <ToastRegion />);
  const promptId = toast.custom(
    { title: 'Enable notifications' },
    { persistent: true, region: 'prompt-region' }
  );
  const promptRegion = screen
    .getByText('Enable notifications')
    .closest('.macro-toast-region')!;
  const desktopStack = promptRegion.parentElement!;

  notifySize(promptRegion, 380, 128);
  notifySize(desktopStack, 380, 128);
  // Not published until the 150ms settle debounce completes.
  expect(desktopPromptReach()).toEqual(EMPTY_DESKTOP_PROMPT_REACH);

  vi.advanceTimersByTime(150);
  expect(desktopPromptReach()).toEqual({ bottom: 148, right: 400 });

  // Closing the prompt resets the reach back to zero even if a transient toast stays visible.
  toast.dismiss(promptId);
  notifySize(promptRegion, 0, 0);
  notifySize(desktopStack, 380, 56);
  vi.advanceTimersByTime(150);
  expect(desktopPromptReach()).toEqual(EMPTY_DESKTOP_PROMPT_REACH);
});
