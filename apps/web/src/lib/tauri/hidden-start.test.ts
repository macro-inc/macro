import { expect, it, vi } from 'vitest';
import {
  type CallAnswer,
  type HiddenStartEnvironment,
  waitWhileStartedHidden,
} from './hidden-start';

function hiddenPage(options: { callKit?: boolean } = {}) {
  const page = Object.assign(new EventTarget(), {
    visibilityState: 'hidden' as DocumentVisibilityState,
  });
  const frame = new EventTarget();
  let clock = 100;
  let answer: ((answer: CallAnswer) => void) | undefined;
  const registered = Promise.withResolvers<void>();
  const unregister = vi.fn(async () => {});
  const onHold = vi.fn();
  const environment: HiddenStartEnvironment = {
    document: page,
    window: frame,
    now: () => clock,
    onHold,
    watchCallAnswered: options.callKit
      ? async (onAnswer) => {
          answer = onAnswer;
          registered.resolve();
          return unregister;
        }
      : undefined,
  };
  return {
    environment,
    unregister,
    onHold,
    registered: registered.promise,
    answer: (call: CallAnswer) => answer?.(call),
    show(state: DocumentVisibilityState) {
      page.visibilityState = state;
      page.dispatchEvent(new Event('visibilitychange'));
    },
    focus: () => frame.dispatchEvent(new Event('focus')),
    advance: (ms: number) => {
      clock += ms;
    },
  };
}

it('boots at once when the page starts visible or is not the iOS app', async () => {
  const page = hiddenPage();
  page.show('visible');
  expect(await waitWhileStartedHidden(page.environment)).toBeUndefined();
  expect(page.onHold).not.toHaveBeenCalled();
  // The default environment is the iOS app's; tests run as the web app.
  expect(await waitWhileStartedHidden()).toBeUndefined();
});

it('waits while the page stays hidden and boots when it is shown', async () => {
  const page = hiddenPage();
  let booted = false;
  const waiting = (async () => {
    const start = await waitWhileStartedHidden(page.environment);
    booted = true;
    return start;
  })();
  page.show('hidden');
  await Promise.resolve();
  expect(booted).toBe(false);
  expect(page.onHold).toHaveBeenCalledOnce();
  page.advance(5000);
  page.show('visible');
  expect(await waiting).toEqual({
    wake: 'shown',
    startedAt: 100,
    wokeAt: 5100,
  });
});

it('boots on focus in case WebKit misses the visibility change', async () => {
  const page = hiddenPage();
  const waiting = waitWhileStartedHidden(page.environment);
  page.focus();
  expect(await waiting).toMatchObject({ wake: 'shown' });
});

it('boots for a lock-screen answer the app has to join, and stops watching calls', async () => {
  const page = hiddenPage({ callKit: true });
  let booted = false;
  const waiting = (async () => {
    const start = await waitWhileStartedHidden(page.environment);
    booted = true;
    return start;
  })();
  await page.registered;
  // Swift joined this one itself; the app opens it when next shown.
  page.answer({ nativeMedia: true });
  await Promise.resolve();
  expect(booted).toBe(false);
  page.answer({ nativeMedia: false });
  expect(await waiting).toMatchObject({ wake: 'call-answered' });
  expect(page.unregister).toHaveBeenCalledOnce();
  page.show('visible');
  page.answer({});
  expect(page.unregister).toHaveBeenCalledOnce();
});

it('stops watching calls that finish registering after the page is shown', async () => {
  const page = hiddenPage({ callKit: true });
  const waiting = waitWhileStartedHidden(page.environment);
  page.show('visible');
  expect(await waiting).toMatchObject({ wake: 'shown' });
  await page.registered;
  await vi.waitFor(() => expect(page.unregister).toHaveBeenCalledOnce());
});
