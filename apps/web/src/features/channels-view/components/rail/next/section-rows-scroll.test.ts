import { cleanup, render } from '@solidjs/testing-library';
import { createComponent, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ChannelRailVirtualizer } from './ChannelRailVirtualizer';
import { createSectionRowsScroll } from './section-rows-scroll';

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

/** A rail whose scroll root holds one section viewport `top` px down. */
function mountSection(options: { top: number; railScroll: boolean }) {
  const rail = document.createElement('div');
  rail.setAttribute('data-rail', '');
  Object.defineProperty(rail, 'clientHeight', { value: 200 });
  const viewport = document.createElement('div');
  const [top, setTop] = createSignal(options.top);
  Object.defineProperties(viewport, {
    offsetTop: { get: top },
    offsetParent: { get: () => rail },
  });
  rail.append(viewport);
  document.body.append(rail);

  const created: string[] = [];
  let rows: ReturnType<typeof createSectionRowsScroll<HTMLDivElement>>;
  render(
    () => {
      rows = createSectionRowsScroll({
        viewport: () => viewport,
        railRoot: () => rail,
        railScroll: () => options.railScroll,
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
    { container: viewport }
  );

  return { rail, viewport, created, setTop, rows: () => rows };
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

    expect(section.rows().root()).toBe(section.viewport);
    expect(section.rows().margin()).toBe(0);
  });
});
