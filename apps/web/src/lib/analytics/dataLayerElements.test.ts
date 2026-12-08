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
  it('releases once clicks have settled, not while they continue', () => {
    vi.useFakeTimers();
    const target = new EventTarget();
    const first = clickEvents();
    const dataLayer: unknown[] = [...first.entries];
    releaseClickedElementsAfterClicks(dataLayer, target);

    target.dispatchEvent(new Event('click'));
    vi.advanceTimersByTime(2000);
    const second = clickEvents();
    dataLayer.push(...second.entries);
    target.dispatchEvent(new Event('click'));
    vi.advanceTimersByTime(2000);
    expect(first.entries[0]['gtm.element']).toBe(first.button);

    vi.advanceTimersByTime(1000);
    expect(first.entries[0]).not.toHaveProperty('gtm.element');
    expect(second.entries[1]).not.toHaveProperty('gtm.element');
    expect(second.entries[1]).not.toHaveProperty('eventCallback');
  });
});
