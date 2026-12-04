import { simulate } from '@macro-inc/machine';
import { cleanup, render } from '@solidjs/testing-library';
import { createComponent, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ChannelRailVirtualizer } from './ChannelRailVirtualizer';
import {
  createSectionRowsScroll,
  SECTION_ROWS_SCROLL_DEF,
} from './section-rows-scroll';

class IdleResizeObserver implements ResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('ResizeObserver', IdleResizeObserver);
  // The rail's viewport is 200px tall and every row 32px.
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.hasAttribute('data-rail') ? 200 : 32;
    }
  );
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(300);
});

afterEach(() => {
  cleanup();
  document.body.replaceChildren();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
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
  rail.setAttribute('data-rail', '');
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
