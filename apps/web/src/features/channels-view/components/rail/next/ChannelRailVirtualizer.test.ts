import { fireAndForget } from '@core/util/fireAndForget';
import { simulate } from '@macro-inc/machine';
import { cleanup, render } from '@solidjs/testing-library';
import {
  createComponent,
  createEffect,
  createRenderEffect,
  createResource,
  createSignal,
  Suspense,
  startTransition,
} from 'solid-js';
import { insert } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ChannelRailVirtualizer,
  type ChannelRailVirtualizerHandle,
  scrollChannelRailTargetIntoView,
} from './ChannelRailVirtualizer';
import {
  createSectionRowsScroll,
  SECTION_ROWS_SCROLL_DEF,
} from './section-rows-scroll';

const observers = new Set<MeasuredResizeObserver>();
let viewportHeight = 200;

class MeasuredResizeObserver implements ResizeObserver {
  readonly targets = new Set<Element>();

  constructor(readonly callback: ResizeObserverCallback) {
    observers.add(this);
  }

  observe(target: Element) {
    this.targets.add(target);
  }

  unobserve(target: Element) {
    this.targets.delete(target);
  }

  disconnect() {
    this.targets.clear();
    observers.delete(this);
  }
}

function measure(height: number) {
  viewportHeight = height;
  for (const observer of [...observers]) {
    const entries = [...observer.targets].map((target) => {
      const blockSize = target.hasAttribute('data-viewport')
        ? height
        : Number(target.firstElementChild?.getAttribute('data-height') ?? 32);
      const size = [{ inlineSize: 300, blockSize }];
      return {
        target,
        contentRect: new DOMRect(0, 0, 300, blockSize),
        borderBoxSize: size,
        contentBoxSize: size,
        devicePixelContentBoxSize: size,
      };
    });
    if (entries.length) observer.callback(entries, observer);
  }
}

beforeEach(() => {
  viewportHeight = 200;
  vi.useFakeTimers();
  vi.stubGlobal('ResizeObserver', MeasuredResizeObserver);
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.hasAttribute('data-viewport') ? 200 : 32;
    }
  );
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(300);
});

afterEach(() => {
  cleanup();
  document.body.replaceChildren();
  observers.clear();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function mount(scrollTop: number, initialMargin = 0, scrollPadding = 0) {
  const viewport = document.createElement('div');
  viewport.setAttribute('data-viewport', '');
  document.body.append(viewport);
  viewport.scrollTop = scrollTop;
  const [margin, setMargin] = createSignal(initialMargin);
  const [keys, setKeys] = createSignal(
    Array.from({ length: 100 }, (_, index) => `row-${index}`)
  );
  const [retained, setRetained] = createSignal<number[]>([]);
  const [scrollRoot, setScrollRoot] = createSignal(viewport);
  let handle: ChannelRailVirtualizerHandle | undefined;
  const onRangeChange = vi.fn();
  const scrollTo = vi.fn((options: ScrollToOptions) => {
    viewport.scrollTop = options.top ?? 0;
    viewport.dispatchEvent(new Event('scroll'));
  });
  Object.defineProperties(viewport, {
    clientHeight: { get: () => viewportHeight, configurable: true },
    scrollHeight: { get: () => 3200 + margin() },
    scrollTo: { value: scrollTo },
  });
  const result = render(
    () =>
      createComponent(ChannelRailVirtualizer<string>, {
        get keys() {
          return keys();
        },
        get scrollRoot() {
          return scrollRoot();
        },
        estimateSize: 32,
        overscan: 0,
        get scrollMargin() {
          return margin();
        },
        scrollPadding,
        get keepMounted() {
          return retained();
        },
        onRangeChange,
        ref: (value) => {
          handle = value;
        },
        children: (id) => {
          const row = document.createElement('button');
          row.textContent = id;
          return row;
        },
      }),
    { container: viewport }
  );
  return {
    ...result,
    viewport,
    scrollTo,
    setMargin,
    setKeys,
    setRetained,
    setScrollRoot,
    onRangeChange,
    handle: () => handle,
  };
}

describe('channel rail virtualizer', () => {
  it('starts at an existing scroll offset without blocking pointer input', () => {
    const view = mount(640);
    measure(200);
    expect(view.queryByText('row-0')).toBeNull();
    expect(view.getByText('row-20')).toBeTruthy();
    expect(
      view.viewport.querySelector('[style*="pointer-events: none"]')
    ).toBeNull();
  });

  it('notifies pagination when scrolling unchanged rows near the end', () => {
    const view = mount(0);
    measure(200);
    view.onRangeChange.mockClear();

    view.viewport.scrollTop = 2900;
    view.viewport.dispatchEvent(new Event('scroll'));

    expect(view.onRangeChange).toHaveBeenCalled();
    expect(view.handle()?.scrollMetrics()).toEqual({
      size: 3200,
      offset: 2900,
      viewport: 200,
    });
  });

  it('updates its range when preceding content changes height without scrolling', () => {
    const view = mount(640);
    measure(200);
    expect(view.getByText('row-20')).toBeTruthy();

    view.setMargin(320);

    expect(view.getByText('row-10')).toBeTruthy();
    expect(view.queryByText('row-20')).toBeNull();
  });

  it('includes preceding content in nearest keyboard scrolling', async () => {
    const view = mount(500, 500);
    measure(600);
    view.handle()?.scrollToIndex(25, { align: 'nearest' });
    await vi.advanceTimersByTimeAsync(200);
    expect(view.viewport.scrollTop).toBe(732);
  });

  it('immediately reveals two context rows above and below the focused row', async () => {
    const view = mount(320, 0, 64);
    measure(200);

    view.handle()?.scrollToIndex(15, { align: 'nearest' });
    await vi.advanceTimersByTimeAsync(200);
    expect(view.scrollTo).toHaveBeenCalledWith({
      top: 376,
      behavior: 'auto',
    });

    view.handle()?.scrollToIndex(10, { align: 'nearest' });
    await vi.advanceTimersByTimeAsync(200);
    expect(view.viewport.scrollTop).toBe(256);
  });

  it('keeps a row still when it already has enough surrounding context', async () => {
    const view = mount(320, 0, 64);
    measure(200);

    view.handle()?.scrollToIndex(13, { align: 'nearest' });
    await vi.advanceTimersByTimeAsync(200);
    expect(view.viewport.scrollTop).toBe(320);
  });

  it('includes preceding sections in padded scrolling', async () => {
    const view = mount(500, 500, 64);
    measure(600);

    view.handle()?.scrollToIndex(25, { align: 'nearest' });
    await vi.advanceTimersByTimeAsync(200);
    expect(view.viewport.scrollTop).toBe(796);
  });

  it('reduces context padding so small viewports can show the focused row', async () => {
    const view = mount(320, 0, 64);
    measure(64);

    view.handle()?.scrollToIndex(15, { align: 'nearest' });
    await vi.advanceTimersByTimeAsync(200);
    expect(view.viewport.scrollTop).toBe(464);
  });

  it('immediately follows rapid changes to the keyboard target', () => {
    const view = mount(320, 0, 64);
    measure(200);
    view.scrollTo.mockClear();

    view.handle()?.scrollToIndex(15, { align: 'nearest' });
    expect(view.viewport.scrollTop).toBe(376);
    view.handle()?.scrollToIndex(40, { align: 'nearest' });
    expect(view.viewport.scrollTop).toBe(1176);
    view.handle()?.scrollToIndex(10, { align: 'nearest' });

    expect(view.scrollTo).toHaveBeenLastCalledWith({
      top: 256,
      behavior: 'auto',
    });
    expect(view.viewport.scrollTop).toBe(256);
  });

  it('preserves row elements through refreshed keys and reordering', () => {
    const view = mount(0);
    measure(200);
    const row = view.getByText('row-0');
    const keys = Array.from({ length: 100 }, (_, index) => `row-${index}`);

    view.setKeys([...keys]);
    expect(view.getByText('row-0')).toBe(row);

    view.setKeys([keys[1], keys[0], ...keys.slice(2)]);
    expect(view.getByText('row-0')).toBe(row);
  });

  it('measures unequal section heights before and after reordering', () => {
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
      function (this: HTMLElement) {
        if (this.hasAttribute('data-viewport')) return 200;
        return Number(
          this.firstElementChild?.getAttribute('data-height') ?? 32
        );
      }
    );
    const viewport = document.createElement('div');
    viewport.setAttribute('data-viewport', '');
    Object.defineProperty(viewport, 'clientHeight', { value: 200 });
    document.body.append(viewport);
    const [keys, setKeys] = createSignal(['short', 'long', 'last']);
    let handle: ChannelRailVirtualizerHandle | undefined;
    const view = render(
      () =>
        createComponent(ChannelRailVirtualizer<string>, {
          get keys() {
            return keys();
          },
          scrollRoot: viewport,
          estimateSize: 200,
          keepMounted: [0, 1, 2],
          ref: (current) => {
            handle = current;
          },
          children: (key) => {
            const button = document.createElement('button');
            button.textContent = key;
            button.setAttribute('data-height', key === 'long' ? '260' : '40');
            return button;
          },
        }),
      { container: viewport }
    );
    const short = view.getByText('short');
    const long = view.getByText('long');
    expect(handle?.scrollMetrics().size).toBe(340);
    expect(long.parentElement?.style.top).toBe('40px');

    setKeys(['long', 'short', 'last']);

    expect(view.getByText('short')).toBe(short);
    expect(view.getByText('long')).toBe(long);
    expect(handle?.scrollMetrics().size).toBe(340);
    expect(long.parentElement?.style.top).toBe('0px');
    expect(short.parentElement?.style.top).toBe('260px');
    expect(view.getByText('last').parentElement?.style.top).toBe('300px');
  });

  it('keeps row heights measured while a transition still shows the previous rows', async () => {
    // Solid commits transitions from its scheduler, which fake timers stop.
    vi.useRealTimers();
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
      function (this: HTMLElement) {
        if (this.hasAttribute('data-viewport')) return 200;
        return Number(
          this.firstElementChild?.getAttribute('data-height') ?? 32
        );
      }
    );
    const viewport = document.createElement('div');
    viewport.setAttribute('data-viewport', '');
    Object.defineProperty(viewport, 'clientHeight', { value: 200 });
    document.body.append(viewport);
    const [keys, setKeys] = createSignal(['a', 'b', 'c']);
    const [request, setRequest] = createSignal(0);
    let release = () => {};
    const [route] = createResource(request, (value) =>
      value === 0
        ? 0
        : new Promise<number>((resolve) => {
            release = () => resolve(value);
          })
    );
    const view = render(
      () =>
        createComponent(Suspense, {
          get children() {
            // Reading the route suspends this boundary while it loads.
            const routeText = document.createTextNode('');
            createRenderEffect(() => {
              routeText.data = String(route() ?? '');
            });
            return [
              routeText,
              createComponent(ChannelRailVirtualizer<string>, {
                get keys() {
                  return keys();
                },
                scrollRoot: viewport,
                estimateSize: 32,
                children: (key) => {
                  const row = document.createElement('button');
                  row.textContent = key;
                  row.setAttribute('data-height', '32');
                  return row;
                },
              }),
            ];
          },
        }),
      { container: viewport }
    );
    measure(200);

    // A navigation waits on its route while a new conversation reaches the top.
    fireAndForget(
      startTransition(() => {
        setRequest(1);
        setKeys(['new', 'a', 'b', 'c']);
      }),
      'channels-view'
    );
    // Solid starts the transition in a microtask.
    await Promise.resolve();
    // The rows on screen still show the previous keys when one of them
    // empties, as a section's status row does once nothing is left to load.
    expect(view.queryByText('new')).toBeNull();
    view.getByText('b').setAttribute('data-height', '0');
    measure(200);
    release();
    // A resize observer reports only sizes that changed, so none arrive now.
    await vi.waitFor(() => expect(view.getByText('new')).toBeTruthy());

    expect(view.getByText('new').parentElement?.style.top).toBe('0px');
    expect(view.getByText('a').parentElement?.style.top).toBe('32px');
    expect(view.getByText('b').parentElement?.style.top).toBe('64px');
    expect(view.getByText('c').parentElement?.style.top).toBe('64px');
  });

  it('keeps a row resized while a transition removes rows above it', async () => {
    vi.useRealTimers();
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
      function (this: HTMLElement) {
        if (this.hasAttribute('data-viewport')) return 200;
        return Number(
          this.firstElementChild?.getAttribute('data-height') ?? 32
        );
      }
    );
    const viewport = document.createElement('div');
    viewport.setAttribute('data-viewport', '');
    Object.defineProperty(viewport, 'clientHeight', { value: 200 });
    document.body.append(viewport);
    const [keys, setKeys] = createSignal(['a', 'b', 'status']);
    const [request, setRequest] = createSignal(0);
    let release = () => {};
    const [route] = createResource(request, (value) =>
      value === 0
        ? 0
        : new Promise<number>((resolve) => {
            release = () => resolve(value);
          })
    );
    let handle: ChannelRailVirtualizerHandle | undefined;
    const view = render(
      () =>
        createComponent(Suspense, {
          get children() {
            const routeText = document.createTextNode('');
            createRenderEffect(() => {
              routeText.data = String(route() ?? '');
            });
            return [
              routeText,
              createComponent(ChannelRailVirtualizer<string>, {
                get keys() {
                  return keys();
                },
                scrollRoot: viewport,
                estimateSize: 32,
                ref: (current) => {
                  handle = current;
                },
                children: (key) => {
                  const row = document.createElement('button');
                  row.textContent = key;
                  row.setAttribute(
                    'data-height',
                    key === 'status' ? '0' : '32'
                  );
                  return row;
                },
              }),
            ];
          },
        }),
      { container: viewport }
    );
    measure(200);
    expect(handle?.scrollMetrics().size).toBe(64);

    // A navigation waits on its route while a conversation leaves the section.
    fireAndForget(
      startTransition(() => {
        setRequest(1);
        setKeys(['a', 'status']);
      }),
      'channels-view'
    );
    await Promise.resolve();
    // The status row starts loading while the screen still shows three rows,
    // so its resize reports an index the pending keys no longer have.
    view.getByText('status').setAttribute('data-height', '32');
    measure(200);
    release();
    await vi.waitFor(() => expect(view.queryByText('b')).toBeNull());

    expect(handle?.scrollMetrics().size).toBe(64);
  });

  it('repositions nested rows when section heights change but total height stays the same', () => {
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
      function (this: HTMLElement) {
        if (this.hasAttribute('data-viewport')) return 200;
        return Number(
          this.firstElementChild?.getAttribute('data-height') ?? 32
        );
      }
    );
    const viewport = document.createElement('div');
    viewport.setAttribute('data-viewport', '');
    Object.defineProperty(viewport, 'clientHeight', { value: 200 });
    viewport.scrollTop = 128;
    document.body.append(viewport);
    const [counts, setCounts] = createSignal({ first: 2, middle: 20, last: 2 });
    let handle: ChannelRailVirtualizerHandle | undefined;
    const view = render(
      () =>
        createComponent(ChannelRailVirtualizer<'first' | 'middle' | 'last'>, {
          keys: ['first', 'middle', 'last'],
          scrollRoot: viewport,
          estimateSize: 200,
          keepMounted: [0, 1, 2],
          ref: (current) => {
            handle = current;
          },
          children: (key, start) => {
            const container = document.createElement('div');
            createEffect(() =>
              container.setAttribute('data-height', String(counts()[key] * 32))
            );
            insert(
              container,
              createComponent(ChannelRailVirtualizer<string>, {
                get keys() {
                  return Array.from(
                    { length: counts()[key] },
                    (_, index) => `${key}-${index}`
                  );
                },
                scrollRoot: viewport,
                get scrollMargin() {
                  return start();
                },
                estimateSize: 32,
                overscan: 0,
                children: (id) => {
                  const button = document.createElement('button');
                  button.textContent = id;
                  return button;
                },
              })
            );
            return container;
          },
        }),
      { container: viewport }
    );
    measure(200);
    expect(handle?.scrollMetrics().size).toBe(768);
    expect(view.queryByText('middle-1')).toBeNull();
    expect(view.getByText('middle-2')).toBeTruthy();

    setCounts({ first: 3, middle: 20, last: 1 });
    measure(200);

    expect(handle?.scrollMetrics().size).toBe(768);
    expect(view.getByText('middle-1')).toBeTruthy();
    expect(view.getByText('middle-2')).toBeTruthy();
  });

  it('retains focused or dragged rows outside the viewport', () => {
    const view = mount(0);
    measure(200);
    expect(view.queryByText('row-80')).toBeNull();

    view.setRetained([80]);
    const row = view.getByText('row-80');
    view.viewport.scrollTop = 1600;
    view.viewport.dispatchEvent(new Event('scroll'));

    expect(view.getByText('row-80')).toBe(row);
    expect(view.queryByText('row-0')).toBeNull();
  });

  it('uses the new scroll root offset when switching between nested and outer scrolling', () => {
    const view = mount(0);
    measure(200);
    const outer = document.createElement('div');
    outer.setAttribute('data-viewport', '');
    outer.scrollTop = 640;
    document.body.append(outer);
    outer.append(view.viewport);

    view.setScrollRoot(outer);
    measure(200);

    expect(view.queryByText('row-0')).toBeNull();
    expect(view.getByText('row-20')).toBeTruthy();
    outer.remove();
  });
});

describe('channel rail target scrolling', () => {
  it('reveals a bottom row even when its section is taller than the sidebar', () => {
    const container = document.createElement('div');
    const row = document.createElement('div');
    Object.defineProperties(container, {
      clientHeight: { value: 300 },
      offsetHeight: { value: 300 },
    });
    container.scrollTop = 100;
    container.scrollTo = vi.fn();
    vi.spyOn(container, 'getBoundingClientRect').mockReturnValue(
      new DOMRect(0, 0, 300, 300)
    );
    vi.spyOn(row, 'getBoundingClientRect').mockReturnValue(
      new DOMRect(0, 368, 300, 32)
    );

    scrollChannelRailTargetIntoView(container, row, 64);

    expect(container.scrollTo).toHaveBeenCalledWith({
      top: 264,
      behavior: 'instant',
    });
  });

  it('uses the row position after a pending inner scroll', async () => {
    const inner = mount(0, 0, 64);
    measure(500);
    const nextOffset = inner
      .handle()
      ?.getScrollOffsetForIndex(30, { align: 'nearest' });
    expect(nextOffset).toBe(556);
    if (nextOffset === undefined) throw new Error('Missing target offset');
    const container = document.createElement('div');
    const row = document.createElement('div');
    Object.defineProperties(container, {
      clientHeight: { value: 300 },
      offsetHeight: { value: 300 },
    });
    container.scrollTo = vi.fn();
    vi.spyOn(container, 'getBoundingClientRect').mockReturnValue(
      new DOMRect(0, 0, 300, 300)
    );
    vi.spyOn(row, 'getBoundingClientRect').mockReturnValue(
      new DOMRect(0, 960, 300, 32)
    );

    scrollChannelRailTargetIntoView(container, row, 64, -nextOffset);
    inner.handle()?.scrollToIndex(30, { align: 'nearest' });
    await vi.advanceTimersByTimeAsync(200);

    expect(container.scrollTo).toHaveBeenCalledWith({
      top: 200,
      behavior: 'instant',
    });
    expect(inner.viewport.scrollTop).toBe(556);
  });

  it('keeps an already visible heading in place after a distant target', () => {
    const container = document.createElement('div');
    const heading = document.createElement('div');
    Object.defineProperties(container, {
      clientHeight: { value: 300 },
      offsetHeight: { value: 300 },
    });
    container.scrollTo = vi.fn();
    vi.spyOn(container, 'getBoundingClientRect').mockReturnValue(
      new DOMRect(0, 0, 300, 300)
    );
    const bounds = vi.spyOn(heading, 'getBoundingClientRect');
    bounds.mockReturnValue(new DOMRect(0, 700, 300, 32));
    scrollChannelRailTargetIntoView(container, heading, 64);
    expect(container.scrollTo).toHaveBeenLastCalledWith({
      top: 496,
      behavior: 'instant',
    });

    bounds.mockReturnValue(new DOMRect(0, 100, 300, 32));
    scrollChannelRailTargetIntoView(container, heading, 64);

    expect(container.scrollTo).toHaveBeenLastCalledWith({
      top: 0,
      behavior: 'instant',
    });
  });
});

/** Lets the update that mounted a section finish, as the browser does before drawing. */
const updateFinished = () => Promise.resolve();

/** A section viewport `top` px down the rail's scroll content. */
function sectionViewport(rail: HTMLElement, top: () => number) {
  const viewport = document.createElement('div');
  Object.defineProperties(viewport, {
    offsetTop: { get: top },
    offsetParent: { get: () => rail },
  });
  rail.append(viewport);
  return viewport;
}

/** A rail whose scroll root holds one section viewport `top` px down. */
function mountSection(options: { top: number; railScroll: boolean }) {
  const rail = document.createElement('div');
  rail.setAttribute('data-viewport', '');
  Object.defineProperty(rail, 'clientHeight', { value: 200 });
  document.body.append(rail);
  const [top, setTop] = createSignal(options.top);
  const firstViewport = sectionViewport(rail, top);
  const [viewport, setViewport] = createSignal(firstViewport);
  const [railScroll, setRailScroll] = createSignal(options.railScroll);

  const created: string[] = [];
  let rows: ReturnType<typeof createSectionRowsScroll>;
  render(
    () => {
      rows = createSectionRowsScroll({
        viewport,
        railRoot: () => rail,
        railScroll,
        moved: top,
      });
      return createComponent(ChannelRailVirtualizer<string>, {
        keys: Array.from({ length: 100 }, (_, index) => `row-${index}`),
        get scrollRoot() {
          return rows.root();
        },
        get scrollMargin() {
          return rows.margin();
        },
        estimateSize: 32,
        overscan: 0,
        children: (id) => {
          created.push(id);
          const row = document.createElement('button');
          row.textContent = id;
          return row;
        },
      });
    },
    { container: firstViewport }
  );

  return {
    rail,
    viewport,
    created,
    setTop,
    setRailScroll,
    /** Collapses the section: its viewport leaves the rail. */
    collapse: () => viewport().remove(),
    /** Opens the section again with a new viewport `at` px down. */
    reopen: (at: number) => setViewport(sectionViewport(rail, () => at)),
    rows: () => rows,
  };
}

describe('section rows scroll', () => {
  it('mounts a section below the fold with only the rows its start shows', async () => {
    const section = mountSection({ top: 600, railScroll: true });
    expect(section.rows().root()).toBeUndefined();
    await updateFinished();

    expect(section.rows().root()).toBe(section.rail);
    expect(section.rows().margin()).toBe(600);
    // At a start of 0 the first 200px would have mounted rows 0 to 6.
    expect(section.created).toEqual(['row-0']);
  });

  it('mounts the rows a section at the top of the rail shows', async () => {
    const section = mountSection({ top: 64, railScroll: true });
    await updateFinished();

    expect(section.created).toEqual([
      'row-0',
      'row-1',
      'row-2',
      'row-3',
      'row-4',
    ]);
  });

  it('reads the start again on the next frame after the section moves', async () => {
    const section = mountSection({ top: 600, railScroll: true });
    await updateFinished();

    section.setTop(64);
    expect(section.rows().margin()).toBe(600);

    vi.advanceTimersByTime(20);
    expect(section.rows().margin()).toBe(64);
    expect(section.created).toContain('row-4');
  });

  it('scrolls the rows of a section that scrolls itself in its own viewport', () => {
    const section = mountSection({ top: 600, railScroll: false });

    expect(section.rows().root()).toBe(section.viewport());
    expect(section.rows().margin()).toBe(0);
  });

  it('reads the start of a section opened again before listing its rows', async () => {
    const section = mountSection({ top: 600, railScroll: true });
    await updateFinished();

    // A collapsed section's viewport has no start, wherever the rail moves.
    section.collapse();
    section.setTop(64);
    vi.advanceTimersByTime(20);
    expect(section.rows().root()).toBeUndefined();

    section.reopen(300);
    expect(section.rows().root()).toBeUndefined();
    await updateFinished();
    expect(section.rows().root()).toBe(section.rail);
    expect(section.rows().margin()).toBe(300);
  });

  it('reads the start again when the rail takes over scrolling the rows', async () => {
    const section = mountSection({ top: 600, railScroll: true });
    await updateFinished();

    section.setRailScroll(false);
    section.setTop(300);
    section.setRailScroll(true);
    expect(section.rows().root()).toBeUndefined();

    await updateFinished();
    expect(section.rows().margin()).toBe(300);
  });
});

describe('section rows scroll transitions', () => {
  it('waits for a first start in each new place and reads it again after a move', () => {
    const railRoot = document.createElement('div');
    const viewport = document.createElement('div');
    const reopened = document.createElement('div');
    const layout = (at: HTMLDivElement, railScroll = true) =>
      ({ t: 'layout', viewport: at, railRoot, railScroll }) as const;

    const run = simulate(SECTION_ROWS_SCROLL_DEF, { t: 'own' }, [
      layout(viewport),
      // Moves during the mounting update are left to the first read.
      layout(viewport),
      { t: 'read', start: 600 },
      layout(viewport),
      { t: 'read', start: 600 },
      { t: 'read', start: 600 },
      // Closed and opened again: a new viewport, out of the document at first.
      layout(reopened),
      { t: 'read', start: undefined },
      { t: 'read', start: 300 },
      layout(reopened, false),
      { t: 'read', start: 64 },
    ]);

    expect(
      run.steps.map(({ result }) =>
        result === 'ignored' ? 'ignored' : result.state
      )
    ).toEqual([
      { t: 'placing', viewport, railRoot },
      'ignored',
      { t: 'placed', viewport, railRoot, start: 600, stale: false },
      { t: 'placed', viewport, railRoot, start: 600, stale: true },
      { t: 'placed', viewport, railRoot, start: 600, stale: false },
      'ignored',
      { t: 'placing', viewport: reopened, railRoot },
      { t: 'placing', viewport: reopened, railRoot },
      { t: 'placed', viewport: reopened, railRoot, start: 300, stale: false },
      { t: 'own' },
      'ignored',
    ]);
  });
});
