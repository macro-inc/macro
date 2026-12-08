import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  releaseClickedElements,
  releaseClickedElementsAfterClicks,
} from './dataLayerElements';

function gtag(..._args: unknown[]) {
  // gtag queues its `arguments` object, not an array.
  // biome-ignore lint/complexity/noArguments: gtag's queue format
  return arguments;
}

function clickEvents() {
  const button = document.createElement('button');
  const link = document.createElement('a');
  const eventCallback = () => {};
  return {
    button,
    link,
    eventCallback,
    entries: [
      { event: 'gtm.click-v2', 'gtm.element': button, 'gtm.elementId': 'b' },
      {
        event: 'gtm.linkClick',
        'gtm.element': link,
        'gtm.elementUrl': 'https://example.com/',
        eventCallback,
        eventTimeout: 2000,
      },
    ],
  };
}

afterEach(() => {
  vi.useRealTimers();
});

describe('releaseClickedElements', () => {
  it("drops elements and callbacks from the tag's own events and keeps the rest", () => {
    const { entries } = clickEvents();

    releaseClickedElements(entries);

    expect(entries).toEqual([
      { event: 'gtm.click-v2', 'gtm.elementId': 'b' },
      {
        event: 'gtm.linkClick',
        'gtm.elementUrl': 'https://example.com/',
        eventTimeout: 2000,
      },
    ]);
  });

  it('leaves commands and events the app queued, which the tag may not have handled yet', () => {
    const callback = () => {};
    const command = gtag('get', 'G-TEST', 'client_id', callback);
    const appEvent = { event: 'signup', eventCallback: callback };
    const dataLayer = [command, appEvent];

    releaseClickedElements(dataLayer);

    expect(command[3]).toBe(callback);
    expect(appEvent.eventCallback).toBe(callback);
  });
});

describe('releaseClickedElementsAfterClicks', () => {
  it('releases each click a settle period after it, even while clicks continue', () => {
    vi.useFakeTimers();
    const target = new EventTarget();
    const dataLayer: unknown[] = [];
    releaseClickedElementsAfterClicks(dataLayer, target);

    // The tag pushes a click's events after the app's capture listener runs.
    const click = () => {
      target.dispatchEvent(new Event('click'));
      const events = clickEvents();
      dataLayer.push(...events.entries);
      return events;
    };

    const first = click();
    vi.advanceTimersByTime(1000);
    const second = click();
    vi.advanceTimersByTime(1000);
    const third = click();
    vi.advanceTimersByTime(1000);
    // 3 s: the timer fires, but no click is a full settle period old yet.
    expect(first.entries[0]['gtm.element']).toBe(first.button);

    for (let elapsed = 3; elapsed < 6; elapsed++) {
      click();
      vi.advanceTimersByTime(1000);
    }
    // 6 s: clicks kept coming every second, and the first three are released.
    for (const { entries } of [first, second, third]) {
      expect(entries[0]).not.toHaveProperty('gtm.element');
      expect(entries[1]).not.toHaveProperty('gtm.element');
      expect(entries[1]).not.toHaveProperty('eventCallback');
    }
  });

  it('stops ticking once everything is released', () => {
    vi.useFakeTimers();
    const target = new EventTarget();
    const dataLayer: unknown[] = [];
    releaseClickedElementsAfterClicks(dataLayer, target);

    target.dispatchEvent(new Event('click'));
    const { entries } = clickEvents();
    dataLayer.push(...entries);
    vi.advanceTimersByTime(6000);

    expect(entries[0]).not.toHaveProperty('gtm.element');
    expect(vi.getTimerCount()).toBe(0);
  });
});
