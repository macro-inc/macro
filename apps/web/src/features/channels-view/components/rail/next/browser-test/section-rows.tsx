import '@app/index.css';
import { createElementSize } from '@solid-primitives/resize-observer';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import {
  CHANNEL_RAIL_OVERSCAN,
  ChannelRailVirtualizer,
} from '../ChannelRailVirtualizer';
import { createSectionRowsScroll } from '../section-rows-scroll';

declare global {
  interface Window {
    /** Every row the sidebar has created since it opened, and those mounted now. */
    readSectionRows: () => { created: string[]; mounted: string[] };
    /**
     * The rows of a section in the sidebar's view, from where they sit, the
     * rows it has mounted (those in view and an overscan either side), and
     * any mounted row drawn somewhere other than its own slot.
     */
    readSectionRange: (name: string) => {
      inView: number[];
      mounted: number[];
      misplaced: number[];
      overscan: number;
    };
  }
}

const ROW_HEIGHT = 34;
const HEADING_HEIGHT = 32;

// A sidebar like a big account's: one favorite, then sections long enough
// that every one after the second starts below the fold.
const SECTIONS = [
  { key: 'favorites', rows: 1 },
  { key: 'team', rows: 60 },
  { key: 'channels', rows: 40 },
  { key: 'dms', rows: 100 },
];
const SECTION_KEYS = SECTIONS.map((section) => section.key);

const created: string[] = [];

window.readSectionRows = () => ({
  created: [...created],
  mounted: [...document.querySelectorAll<HTMLElement>('[data-row]')].map(
    (row) => row.dataset.row ?? ''
  ),
});

window.readSectionRange = (name) => {
  const sidebar = document.querySelector('[data-testid="sidebar"]');
  const viewport = document.querySelector(`[data-section-rows="${name}"]`);
  const rows = SECTIONS.find((section) => section.key === name)?.rows ?? 0;
  if (!sidebar || !viewport)
    return { inView: [], mounted: [], misplaced: [], overscan: 0 };
  const view = sidebar.getBoundingClientRect();
  const top = viewport.getBoundingClientRect().top;
  const rowElements = [
    ...viewport.querySelectorAll<HTMLElement>(`[data-row^="${name}-"]`),
  ].map((row) => ({
    index: Number(row.dataset.row?.slice(name.length + 1)),
    top: row.getBoundingClientRect().top,
  }));
  return {
    inView: Array.from({ length: rows }, (_, index) => index).filter(
      (index) =>
        top + (index + 1) * ROW_HEIGHT > view.top &&
        top + index * ROW_HEIGHT < view.bottom
    ),
    mounted: rowElements.map((row) => row.index).sort((a, b) => a - b),
    misplaced: rowElements
      .filter((row) => Math.abs(row.top - (top + row.index * ROW_HEIGHT)) > 1)
      .map((row) => row.index),
    overscan: CHANNEL_RAIL_OVERSCAN,
  };
};

// One section as the sidebar's BrowseSection lays it out when the sidebar
// scrolls its rows: a heading, then a viewport whose rows are listed in the
// sidebar's own scroll root.
function Section(props: {
  name: string;
  rows: number;
  railRoot: HTMLDivElement | undefined;
  start: number;
  layoutVersion: number;
}) {
  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  const size = createElementSize(viewport);
  const rowsScroll = createSectionRowsScroll({
    viewport,
    railRoot: () => props.railRoot,
    railScroll: () => true,
    moved: () => [props.layoutVersion, props.start, SECTION_KEYS, size.height],
  });
  const keys = Array.from(
    { length: props.rows },
    (_, index) => `${props.name}-${index}`
  );

  return (
    <section data-section={props.name}>
      <h3 style={{ height: `${HEADING_HEIGHT}px`, margin: 0 }}>{props.name}</h3>
      <div ref={setViewport} data-section-rows={props.name}>
        <ChannelRailVirtualizer
          keys={keys}
          scrollRoot={rowsScroll.root()}
          scrollMargin={rowsScroll.margin()}
          scrollPadding={ROW_HEIGHT * 2}
          estimateSize={ROW_HEIGHT}
        >
          {(id) => {
            created.push(id);
            return (
              <button
                type="button"
                data-row={id}
                style={{
                  display: 'block',
                  width: '100%',
                  height: `${ROW_HEIGHT}px`,
                }}
              >
                {id}
              </button>
            );
          }}
        </ChannelRailVirtualizer>
      </div>
    </section>
  );
}

// The sidebar as ExpandedBrowse lays it out: sections in a virtual list over
// the sidebar's scroll root, each told where it starts.
function Sidebar() {
  const [root, setRoot] = createSignal<HTMLDivElement>();
  const [stack, setStack] = createSignal<HTMLDivElement>();
  const stackSize = createElementSize(stack);

  return (
    <div
      ref={setRoot}
      data-testid="sidebar"
      // Positioned like the rail's scroll root, so the section's start is read
      // from the top of its scroll content, not from the page.
      style={{
        position: 'relative',
        height: '600px',
        width: '280px',
        'overflow-y': 'auto',
      }}
    >
      <div ref={setStack}>
        <ChannelRailVirtualizer
          scrollRoot={root()}
          keys={SECTION_KEYS}
          estimateSize={200}
          overscan={3}
        >
          {(key, start) => (
            <Show when={SECTIONS.find((section) => section.key === key)}>
              {(section) => (
                <Section
                  name={section().key}
                  rows={section().rows}
                  railRoot={root()}
                  start={start()}
                  layoutVersion={stackSize.height ?? 0}
                />
              )}
            </Show>
          )}
        </ChannelRailVirtualizer>
      </div>
    </div>
  );
}

function Fixture() {
  const [open, setOpen] = createSignal(false);
  return (
    <div>
      <button type="button" onClick={() => setOpen(true)}>
        Open sidebar
      </button>
      <Show when={open()}>
        <Sidebar />
      </Show>
    </div>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
