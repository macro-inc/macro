import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createLinkTakeover,
  createTargetNavigation,
  followMessageLink,
  type MessageLinkRequest,
} from './follow-message-link';

const scrollIntoView = vi.fn();
const disposers: (() => void)[] = [];

beforeEach(() => {
  vi.useFakeTimers();
  Element.prototype.scrollIntoView = scrollIntoView;
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  scrollIntoView.mockReset();
  document.body.innerHTML = '';
});

/** A discussion far below a 400px viewport; jsdom has no layout. */
function renderDiscussion() {
  const viewport = document.body.appendChild(document.createElement('div'));
  viewport.style.overflowY = 'auto';
  Object.defineProperty(viewport, 'scrollHeight', { value: 5000 });
  Object.defineProperty(viewport, 'clientHeight', { value: 400 });
  viewport.getBoundingClientRect = () => new DOMRect(0, 0, 600, 400);
  const discussion = viewport.appendChild(document.createElement('div'));
  const message = discussion.appendChild(document.createElement('div'));
  message.dataset.messageId = 'm1';
  message.getBoundingClientRect = () =>
    new DOMRect(0, 3000 - viewport.scrollTop, 600, 100);
  scrollIntoView.mockImplementation(() => {
    viewport.scrollTop = 2850;
  });
  return discussion;
}

function follow(options?: { enabled?: () => boolean }) {
  const discussion = renderDiscussion();
  const [link, setLink] = createSignal<string>();
  const [request, setRequest] = createSignal<MessageLinkRequest>();
  const [ready, setReady] = createSignal(false);
  createRoot((dispose) => {
    disposers.push(dispose);
    followMessageLink({
      container: () => discussion,
      link,
      request,
      ready,
      enabled: options?.enabled,
    });
  });
  const open = (navigation: string) => setLink(navigation);
  const resolve = (navigation: string) =>
    setRequest({ messageId: 'm1', key: navigation });
  return { open, resolve, setReady };
}

const scroll = () => window.dispatchEvent(new WheelEvent('wheel'));

describe('followMessageLink', () => {
  it('lands on the linked message once the host is ready', () => {
    const link = follow();
    link.open('1');
    link.resolve('1');
    expect(scrollIntoView).not.toHaveBeenCalled();

    link.setReady(true);
    expect(scrollIntoView).toHaveBeenCalledWith({ block: 'center' });
  });

  it('leaves a reader who scrolls after the link opens, before its message is known', () => {
    const link = follow();
    link.open('1');
    scroll();
    link.resolve('1');
    link.setReady(true);

    expect(scrollIntoView).not.toHaveBeenCalled();
  });

  it('leaves a reader who scrolls while the host lays out what is above', () => {
    const link = follow();
    link.open('1');
    link.resolve('1');
    window.dispatchEvent(new KeyboardEvent('keydown'));
    link.setReady(true);

    expect(scrollIntoView).not.toHaveBeenCalled();
  });

  it('does not count input from before the link opened', () => {
    const link = follow();
    scroll();
    link.open('1');
    link.resolve('1');
    link.setReady(true);

    expect(scrollIntoView).toHaveBeenCalledOnce();
  });

  it('follows the next link after the reader took over the previous one', () => {
    const link = follow();
    link.open('1');
    scroll();
    link.resolve('1');
    link.setReady(true);

    link.open('2');
    link.resolve('2');
    expect(scrollIntoView).toHaveBeenCalledOnce();
  });

  it('lands again when a host hands it a message it visited before', () => {
    const discussion = renderDiscussion();
    const [target, setTarget] = createSignal<{
      id: string | undefined;
      key: unknown;
    }>({ id: 'm1', key: undefined });
    createRoot((dispose) => {
      disposers.push(dispose);
      const link = createTargetNavigation(target);
      followMessageLink({
        container: () => discussion,
        link,
        request: () => {
          const key = link();
          const messageId = target().id;
          return key && messageId ? { messageId, key } : undefined;
        },
        ready: () => true,
      });
    });
    expect(scrollIntoView).toHaveBeenCalledOnce();

    // The reader opens the project's own notification, then the comment's.
    setTarget({ id: undefined, key: undefined });
    setTarget({ id: 'm1', key: undefined });
    expect(scrollIntoView).toHaveBeenCalledTimes(2);
  });

  it('leaves a link to a sheet that scrolls its own thread alone', () => {
    const link = follow({ enabled: () => false });
    link.open('1');
    link.resolve('1');
    link.setReady(true);

    expect(scrollIntoView).not.toHaveBeenCalled();
  });
});

describe('createLinkTakeover', () => {
  function watch() {
    const [navigation, setNavigation] = createSignal<string>();
    const takenOver = createRoot((dispose) => {
      disposers.push(dispose);
      return createLinkTakeover(navigation);
    });
    return { setNavigation, takenOver };
  }

  it('remembers input after a link opens, for that navigation only', () => {
    const { setNavigation, takenOver } = watch();
    setNavigation('1');
    expect(takenOver('1')).toBe(false);

    window.dispatchEvent(new Event('pointerdown'));
    expect(takenOver('1')).toBe(true);

    setNavigation('2');
    expect(takenOver('2')).toBe(false);
    window.dispatchEvent(new Event('touchmove'));
    expect(takenOver('2')).toBe(true);
  });

  it('does not count input from before the link opened', () => {
    const { setNavigation, takenOver } = watch();
    scroll();
    setNavigation('1');

    expect(takenOver('1')).toBe(false);
  });

  it('starts afresh when the reader follows a link back to the same place', () => {
    const { setNavigation, takenOver } = watch();
    setNavigation('A');
    // The click on the next notification lands while this link is watched.
    window.dispatchEvent(new Event('pointerdown'));
    setNavigation('B');
    setNavigation('A');

    expect(takenOver('A')).toBe(false);
  });
});

describe('createTargetNavigation', () => {
  it('names a new navigation for each change of target, even back to an earlier one', () => {
    const [target, setTarget] = createSignal<{
      id: string | undefined;
      key: unknown;
    }>({ id: 'A', key: undefined });
    const link = createRoot((dispose) => {
      disposers.push(dispose);
      return createTargetNavigation(target);
    });
    const first = link();
    expect(link()).toBe(first);

    setTarget({ id: 'B', key: undefined });
    const second = link();
    setTarget({ id: undefined, key: undefined });
    expect(link()).toBeUndefined();
    setTarget({ id: 'A', key: undefined });

    expect(new Set([first, second, link()]).size).toBe(3);
  });
});
