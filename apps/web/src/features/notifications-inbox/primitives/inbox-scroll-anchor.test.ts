import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import {
  createInboxScrollAnchor,
  type FrameScheduler,
} from './inbox-scroll-anchor';

const VIEWPORT_TOP = 100;
const CARD_HEIGHT = 100;

function rect(top: number, height: number): DOMRect {
  return {
    x: 0,
    y: top,
    width: 300,
    height,
    top,
    right: 300,
    bottom: top + height,
    left: 0,
    toJSON: () => ({}),
  };
}

/**
 * A Notifications list laid out as a browser would: cards stacked under a
 * viewport at `VIEWPORT_TOP`, moved up by its scroll and down by cards that
 * arrive above them.
 */
function laidOutList(ids: readonly string[], scrolled: number) {
  const container = document.createElement('div');
  let scrollTop = scrolled;
  let arrivedAbove = 0;
  Object.defineProperty(container, 'scrollTop', {
    get: () => scrollTop,
    set: (value: number) => {
      scrollTop = value;
    },
  });
  container.getBoundingClientRect = () => rect(VIEWPORT_TOP, 800);
  ids.forEach((id, index) => {
    const card = document.createElement('div');
    card.id = id;
    card.setAttribute('data-notification-row', '');
    card.getBoundingClientRect = () =>
      rect(
        VIEWPORT_TOP + arrivedAbove + index * CARD_HEIGHT - scrollTop,
        CARD_HEIGHT
      );
    container.append(card);
  });
  document.body.append(container);
  return {
    container,
    scrollTop: () => scrollTop,
    arriveAbove: (height: number) => {
      arrivedAbove += height;
    },
  };
}

function manualFrames() {
  let queued: (() => void)[] = [];
  const scheduler: FrameScheduler = {
    request: (callback) => queued.push(callback),
    cancel: () => {
      queued = [];
    },
  };
  const runAll = () => {
    while (queued.length > 0) {
      const due = queued;
      queued = [];
      for (const callback of due) callback();
    }
  };
  return { scheduler, runAll };
}

afterEach(() => {
  document.body.replaceChildren();
});

describe('createInboxScrollAnchor', () => {
  it('holds the first visible card of its own list when another split lists the same cards', () => {
    const ids = ['channel:a#top_level', 'channel:b#top_level', 'email:c#email'];
    // Another split's list, earlier in the document, under the same card ids.
    laidOutList(ids, 0);
    const list = laidOutList(ids, 150);
    const frames = manualFrames();

    const [items, setItems] = createSignal(0);
    const dispose = createRoot((dispose) => {
      createInboxScrollAnchor(items, () => list.container, frames.scheduler);
      return dispose;
    });

    setItems(1);
    list.arriveAbove(40);
    frames.runAll();
    dispose();

    expect(list.scrollTop()).toBe(190);
  });
});
