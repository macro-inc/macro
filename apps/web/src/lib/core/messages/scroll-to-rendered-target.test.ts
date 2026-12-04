import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  jumpToLinkedElement,
  scrollToRenderedTarget,
} from './scroll-to-rendered-target';

const scrollIntoView = vi.fn();

let resizeCallbacks: Set<() => void>;

beforeEach(() => {
  vi.useFakeTimers();
  Element.prototype.scrollIntoView = scrollIntoView;
  resizeCallbacks = new Set();
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(private callback: () => void) {
        resizeCallbacks.add(callback);
      }
      observe() {}
      disconnect() {
        resizeCallbacks.delete(this.callback);
      }
    }
  );
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  scrollIntoView.mockReset();
  Reflect.deleteProperty(document, 'elementFromPoint');
  document.body.innerHTML = '';
});

const flushMutations = () => Promise.resolve();

const notifyResize = () => {
  for (const callback of [...resizeCallbacks]) callback();
};

function renderTarget(root: HTMLElement, id: string) {
  const target = document.createElement('div');
  target.dataset.messageId = id;
  root.append(target);
  return target;
}

/**
 * A 400px viewport over a long document whose linked message sits `offset`
 * pixels down. jsdom has no layout, so rects follow `scrollTop` by hand,
 * `scrollIntoView` centers the message as a browser would, and hit testing
 * finds the message wherever it is on screen, unless `cover` floats over it.
 */
function setupDocument(offset: number, viewportTop = 0) {
  const viewport = document.body.appendChild(document.createElement('div'));
  viewport.style.overflowY = 'auto';
  Object.defineProperty(viewport, 'scrollHeight', { value: 5000 });
  Object.defineProperty(viewport, 'clientHeight', { value: 400 });
  viewport.getBoundingClientRect = () => new DOMRect(0, viewportTop, 600, 400);
  const discussion = viewport.appendChild(document.createElement('div'));
  const layout = { offset, height: 100 };
  const top = () => viewportTop + layout.offset - viewport.scrollTop;
  const cover = { top: 0, bottom: 0, element: document.createElement('div') };
  let target: HTMLElement | undefined;
  scrollIntoView.mockImplementation((options?: ScrollIntoViewOptions) => {
    viewport.scrollTop =
      options?.block === 'start'
        ? layout.offset
        : layout.offset + layout.height / 2 - 200;
  });
  Object.defineProperty(document, 'elementFromPoint', {
    configurable: true,
    value: (_x: number, y: number) => {
      if (y >= cover.top && y < cover.bottom) return cover.element;
      if (y < viewportTop || y >= viewportTop + 400) return null;
      return target && y >= top() && y < top() + layout.height
        ? target
        : viewport;
    },
  });
  const render = (parent: HTMLElement = discussion) => {
    target = renderTarget(parent, 'm1');
    const rect = () => new DOMRect(0, top(), 600, layout.height);
    target.getBoundingClientRect = rect;
    Object.defineProperty(target, 'getClientRects', { value: () => [rect()] });
    return target;
  };
  return { viewport, discussion, layout, top, cover, render };
}

describe('scrollToRenderedTarget', () => {
  it('jumps to a target that is already rendered, without animating', () => {
    const onSettled = vi.fn();
    const { discussion, top, render } = setupDocument(3000);
    const target = render();

    const cancel = scrollToRenderedTarget(discussion, 'm1', { onSettled });

    expect(scrollIntoView.mock.contexts).toEqual([target]);
    expect(scrollIntoView).toHaveBeenCalledWith({ block: 'center' });
    expect(top()).toBe(150);
    expect(onSettled).toHaveBeenCalledOnce();
    cancel();
    expect(onSettled).toHaveBeenCalledOnce();
  });

  it('leaves a target that is already in view where it is', () => {
    const onSettled = vi.fn();
    const { viewport, discussion, render } = setupDocument(3000);
    render();
    viewport.scrollTop = 2800;

    scrollToRenderedTarget(discussion, 'm1', { onSettled });

    expect(scrollIntoView).not.toHaveBeenCalled();
    expect(viewport.scrollTop).toBe(2800);
    expect(onSettled).toHaveBeenCalledOnce();
  });

  it('jumps to a target that floating chrome covers', () => {
    const { viewport, discussion, cover, render } = setupDocument(3000);
    render();
    viewport.scrollTop = 2700;
    // A touch layout's composer floats over the bottom of the scroller.
    cover.top = 320;
    cover.bottom = 400;

    scrollToRenderedTarget(discussion, 'm1');

    expect(scrollIntoView).toHaveBeenCalledOnce();
  });

  it('jumps to a target inside a box that is styled to scroll but fits', () => {
    const { viewport, discussion, top, render } = setupDocument(3000);
    // A table cell or a code block scrolls its own overflow, if it has any.
    const cell = discussion.appendChild(document.createElement('div'));
    cell.style.overflow = 'auto';
    cell.getBoundingClientRect = () => new DOMRect(0, top() - 10, 600, 120);
    const target = render(cell);

    jumpToLinkedElement(target);

    expect(scrollIntoView.mock.contexts).toEqual([target]);
    expect(viewport.scrollTop).toBe(2850);
  });

  it('lands a target above a panel about to cover the window bottom', () => {
    // A phone's comment thread drawer opens over the bottom half.
    vi.stubGlobal('innerHeight', 400);
    const { top, render } = setupDocument(3000);
    const target = render();

    jumpToLinkedElement(target, 0.5);

    expect(top()).toBe(50);
  });

  it('moves a target in view that the panel will cover', () => {
    vi.stubGlobal('innerHeight', 400);
    const { viewport, top, render } = setupDocument(3000);
    const target = render();
    viewport.scrollTop = 2750;

    jumpToLinkedElement(target, 0.5);

    expect(top()).toBe(50);
  });

  it('leaves a target above where the panel will cover where it is', () => {
    vi.stubGlobal('innerHeight', 400);
    const { viewport, render } = setupDocument(3000);
    const target = render();
    viewport.scrollTop = 2950;

    jumpToLinkedElement(target, 0.5);

    expect(scrollIntoView).not.toHaveBeenCalled();
    expect(viewport.scrollTop).toBe(2950);
  });

  it('lands a target taller than a scroller at its start', () => {
    const onSettled = vi.fn();
    // A phone's half-height Discussion sheet, its thread ending 8px above the
    // window's bottom edge, and a comment taller than the sheet.
    const { discussion, layout, top, render } = setupDocument(3000, 360);
    layout.height = 500;
    render();

    scrollToRenderedTarget(discussion, 'm1', { onSettled });

    expect(scrollIntoView).toHaveBeenCalledWith({ block: 'start' });
    expect(top()).toBe(360);
    expect(onSettled).toHaveBeenCalledOnce();
    layout.offset += 300;
    notifyResize();
    expect(top()).toBe(360);
  });

  it('leaves a target that already fills the view where it is', () => {
    const { viewport, discussion, layout, render } = setupDocument(3000);
    layout.height = 1000;
    render();
    viewport.scrollTop = 3100;

    scrollToRenderedTarget(discussion, 'm1');

    expect(scrollIntoView).not.toHaveBeenCalled();
    expect(viewport.scrollTop).toBe(3100);
  });

  it('holds the target where it landed while the content above it grows', () => {
    const { discussion, layout, top, render } = setupDocument(3000);
    render();
    scrollToRenderedTarget(discussion, 'm1');
    expect(top()).toBe(150);

    // An image in the body above loads after the jump.
    layout.offset += 300;
    notifyResize();
    expect(top()).toBe(150);
    expect(scrollIntoView).toHaveBeenCalledOnce();
  });

  it('keeps a held target in view when it grows past the bottom of its view', () => {
    const { discussion, layout, top, render } = setupDocument(3000);
    render();
    scrollToRenderedTarget(discussion, 'm1');
    expect(top()).toBe(150);

    // A link in the comment fills in its title after the jump and wraps.
    layout.height = 300;
    notifyResize();
    expect(top()).toBe(100);
  });

  it('holds a target that grows within its view where it landed', () => {
    const { discussion, layout, top, render } = setupDocument(3000);
    render();
    scrollToRenderedTarget(discussion, 'm1');

    layout.height = 200;
    notifyResize();
    expect(top()).toBe(150);
  });

  it('holds a target that does not grow where it landed while its view shrinks', () => {
    const { viewport, discussion, top, render } = setupDocument(3000);
    render();
    scrollToRenderedTarget(discussion, 'm1');

    viewport.getBoundingClientRect = () => new DOMRect(0, 0, 600, 200);
    notifyResize();
    expect(top()).toBe(150);
  });

  it('holds a target that shrinks where it landed', () => {
    const { discussion, layout, top, render } = setupDocument(3000);
    render();
    scrollToRenderedTarget(discussion, 'm1');

    layout.height = 60;
    notifyResize();
    expect(top()).toBe(150);
  });

  it('raises a grown target by no more than it grew', () => {
    const { viewport, discussion, layout, top, render } = setupDocument(3000);
    render();
    scrollToRenderedTarget(discussion, 'm1');

    viewport.getBoundingClientRect = () => new DOMRect(0, 0, 600, 220);
    layout.height = 110;
    notifyResize();
    expect(top()).toBe(140);
  });

  it('holds a target that grows taller than its view where it landed', () => {
    const { discussion, layout, top, render } = setupDocument(3000);
    render();
    scrollToRenderedTarget(discussion, 'm1');

    layout.height = 500;
    notifyResize();
    expect(top()).toBe(150);
  });

  it('stops holding the target after a second', () => {
    const { discussion, layout, top, render } = setupDocument(3000);
    render();
    scrollToRenderedTarget(discussion, 'm1');

    vi.advanceTimersByTime(1000);
    layout.offset += 300;
    notifyResize();
    expect(top()).toBe(450);
  });

  it.each(['wheel', 'touchmove', 'pointerdown', 'keydown'])(
    'lets the reader take over the held target with %s, on the scroller or beside it',
    (type) => {
      const { discussion, layout, top, render } = setupDocument(3000);
      render();
      // A custom scrollbar or a header sits outside the scroller itself.
      const scrollbar = document.body.appendChild(
        document.createElement('div')
      );
      scrollToRenderedTarget(discussion, 'm1');

      scrollbar.dispatchEvent(new Event(type, { bubbles: true }));
      layout.offset += 300;
      notifyResize();
      expect(top()).toBe(450);
    }
  );

  it('waits for the target to render, then jumps once', async () => {
    const { discussion, render } = setupDocument(3000);
    scrollToRenderedTarget(discussion, 'm1');
    expect(scrollIntoView).not.toHaveBeenCalled();

    renderTarget(discussion, 'other');
    await flushMutations();
    expect(scrollIntoView).not.toHaveBeenCalled();

    render();
    await flushMutations();
    renderTarget(discussion, 'later');
    await flushMutations();
    expect(scrollIntoView).toHaveBeenCalledOnce();
  });

  it('never scrolls after the user starts scrolling', async () => {
    const onSettled = vi.fn();
    const { discussion, render } = setupDocument(3000);
    scrollToRenderedTarget(discussion, 'm1', { onSettled });

    window.dispatchEvent(new WheelEvent('wheel'));
    render();
    await flushMutations();

    expect(scrollIntoView).not.toHaveBeenCalled();
    expect(onSettled).toHaveBeenCalledOnce();
  });

  it('still jumps to a target that renders long after the timeout', async () => {
    const onSettled = vi.fn();
    const { discussion, render } = setupDocument(3000);
    scrollToRenderedTarget(discussion, 'm1', { timeoutMs: 100, onSettled });

    vi.advanceTimersByTime(30_000);
    expect(onSettled).not.toHaveBeenCalled();
    const target = render();
    await flushMutations();

    expect(scrollIntoView.mock.contexts).toEqual([target]);
    expect(onSettled).toHaveBeenCalledOnce();
  });

  it('lands once a target without a box yet is laid out', () => {
    const onSettled = vi.fn();
    const { discussion, layout, top, render } = setupDocument(3000);
    layout.height = 0;
    render();

    scrollToRenderedTarget(discussion, 'm1', { onSettled });
    expect(onSettled).not.toHaveBeenCalled();

    layout.height = 100;
    notifyResize();
    expect(top()).toBeGreaterThanOrEqual(0);
    expect(top() + layout.height).toBeLessThanOrEqual(400);
    expect(onSettled).toHaveBeenCalledOnce();
  });

  it('gives a rendered target the timeout to land, then leaves it', () => {
    const onSettled = vi.fn();
    const { discussion, layout, render } = setupDocument(3000);
    layout.height = 0;
    render();

    scrollToRenderedTarget(discussion, 'm1', { timeoutMs: 100, onSettled });
    vi.advanceTimersByTime(100);
    expect(onSettled).toHaveBeenCalledOnce();
    const calls = scrollIntoView.mock.calls.length;

    layout.height = 100;
    notifyResize();
    expect(scrollIntoView).toHaveBeenCalledTimes(calls);
  });

  it.each(['wheel', 'touchmove', 'keydown', 'pointerdown'])(
    'stops trying to land after %s',
    (type) => {
      const { discussion, layout, render } = setupDocument(3000);
      layout.height = 0;
      render();

      scrollToRenderedTarget(discussion, 'm1');
      const calls = scrollIntoView.mock.calls.length;
      window.dispatchEvent(new Event(type));
      layout.height = 100;
      notifyResize();
      expect(scrollIntoView).toHaveBeenCalledTimes(calls);
    }
  );

  it('matches an id with selector metacharacters literally', () => {
    const root = document.body.appendChild(document.createElement('div'));
    renderTarget(root, 'm1');
    const target = renderTarget(root, 'm1"], [data-message-id="m1');

    expect(() =>
      scrollToRenderedTarget(root, 'm1"], [data-message-id="m1')
    ).not.toThrow();
    expect(scrollIntoView.mock.contexts).toEqual([target]);
  });

  it('stops waiting when cancelled', async () => {
    const onSettled = vi.fn();
    const { discussion, render } = setupDocument(3000);
    const cancel = scrollToRenderedTarget(discussion, 'm1', { onSettled });

    cancel();
    render();
    await flushMutations();

    expect(scrollIntoView).not.toHaveBeenCalled();
    expect(onSettled).not.toHaveBeenCalled();
  });
});
