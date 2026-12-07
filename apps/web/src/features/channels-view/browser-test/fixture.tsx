import { fireAndForget } from '@core/util/fireAndForget';
import {
  createMemo,
  createResource,
  createSignal,
  For,
  Show,
  Suspense,
  startTransition,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { render } from 'solid-js/web';
import { ChannelRailVirtualizer } from '../components/rail/next/ChannelRailVirtualizer';

const ROW_HEIGHT = 34;

type Row = { id: string; kind: 'conversation' | 'status' };

const sectionRows = (prefix: string, count: number): Row[] => [
  ...Array.from(
    { length: count },
    (_, index): Row => ({
      id: `channel:${prefix}${index}`,
      kind: 'conversation',
    })
  ),
  { id: `status:${prefix}`, kind: 'status' },
];

// One signal per section, as each sidebar section reads its own rows.
const sections = [
  sectionRows('f', 6),
  sectionRows('t', 14),
  sectionRows('c', 30),
].map((rows) => createSignal(rows));
const [statusHeights, setStatusHeight] = createStore([0, 0, 0]);
// A transition that also loads a route stays pending until the route arrives.
const [route, setRoute] = createSignal(0);
const [routeData] = createResource(route, (value) =>
  value === 0
    ? 0
    : new Promise<number>((resolve) => setTimeout(() => resolve(value), 120))
);
// Reading this inside the sidebar shows its fallback, detaching the sections,
// until the value arrives.
const [hold, setHold] = createSignal(0);
const [held] = createResource(hold, (value) =>
  value === 0
    ? 0
    : new Promise<number>((resolve) => setTimeout(() => resolve(value), 120))
);
const pending = new Set<Promise<void>>();

async function forget(done: Promise<void>) {
  await done;
  pending.delete(done);
}

function Section(props: { index: number; root: HTMLDivElement }) {
  let container!: HTMLDivElement;
  const [margin, setMargin] = createSignal(0);
  const rowsById = createMemo(
    () => new Map(sections[props.index][0]().map((row) => [row.id, row]))
  );
  requestAnimationFrame(function update() {
    setMargin(container.offsetTop);
    requestAnimationFrame(update);
  });

  return (
    <section data-section={props.index}>
      <div style={{ height: '30px' }}>Section {props.index}</div>
      <div ref={container}>
        <ChannelRailVirtualizer
          keys={[...rowsById().keys()]}
          scrollRoot={props.root}
          scrollMargin={margin()}
          estimateSize={ROW_HEIGHT}
        >
          {(id) => (
            <Show when={rowsById().get(id)}>
              {(row) => (
                <div
                  style={{
                    height: `${row().kind === 'status' ? statusHeights[props.index] : ROW_HEIGHT}px`,
                  }}
                >
                  {row().kind === 'status' ? '' : row().id}
                </div>
              )}
            </Show>
          )}
        </ChannelRailVirtualizer>
      </div>
    </section>
  );
}

function App() {
  const [root, setRoot] = createSignal<HTMLDivElement>();
  return (
    <div style={{ display: 'flex' }}>
      <div
        ref={setRoot}
        id="scroller"
        style={{
          height: '700px',
          width: '300px',
          overflow: 'auto',
          position: 'relative',
        }}
      >
        <Show when={root()}>
          {(scrollRoot) => (
            <Suspense fallback={<div>Loading</div>}>
              <span data-held={held()} />
              <For each={[0, 1, 2]}>
                {(index) => <Section index={index} root={scrollRoot()} />}
              </For>
            </Suspense>
          )}
        </Show>
      </div>
      <Suspense fallback={<div>Loading</div>}>
        <div>Route {routeData()}</div>
      </Suspense>
    </div>
  );
}

/** Rows that overlap, leave gaps, or run past their section, by section. */
function layoutProblems() {
  const problems: string[] = [];
  for (const section of document.querySelectorAll<HTMLElement>(
    '[data-section]'
  )) {
    const index = Number(section.dataset.section);
    const committed = sections[index][0]().map((row) => row.id);
    const rows = [...section.querySelectorAll<HTMLElement>('[data-key]')].sort(
      (a, b) => Number(a.dataset.index) - Number(b.dataset.index)
    );
    for (const row of rows) {
      if (
        committed.indexOf(row.dataset.key ?? '') !== Number(row.dataset.index)
      ) {
        problems.push(
          `section ${index}: ${row.dataset.key} at index ${row.dataset.index}`
        );
      }
    }
    for (const [at, row] of rows.entries()) {
      const next = rows[at + 1];
      if (
        next &&
        Number(next.dataset.index) === Number(row.dataset.index) + 1
      ) {
        const gap = next.offsetTop - row.offsetTop;
        if (gap !== row.offsetHeight) {
          problems.push(
            `section ${index}: ${next.dataset.key} starts ${gap}px below ${row.dataset.key}, which is ${row.offsetHeight}px tall`
          );
        }
      }
      if (!next && Number(row.dataset.index) === committed.length - 1) {
        const end = row.offsetTop + row.offsetHeight;
        const height = row.parentElement?.offsetHeight ?? 0;
        if (end !== height) {
          problems.push(
            `section ${index}: ${row.dataset.key} ends at ${end}px of ${height}px`
          );
        }
      }
    }
  }
  return problems;
}

declare global {
  interface Window {
    sidebar: {
      ids: (section: number) => string[];
      setRows: (section: number, ids: string[], transition: boolean) => void;
      setStatusHeight: (section: number, height: number) => void;
      suspend: () => void;
      settle: () => Promise<void>;
      layoutProblems: () => string[];
    };
  }
}

window.sidebar = {
  ids: (section) => sections[section][0]().map((row) => row.id),
  setRows: (section, ids, transition) => {
    const rows = ids.map(
      (id): Row => ({
        id,
        kind: id.startsWith('status:') ? 'status' : 'conversation',
      })
    );
    const apply = () => sections[section][1](rows);
    if (!transition) {
      apply();
      return;
    }
    const done = startTransition(() => {
      setRoute((value) => value + 1);
      apply();
    });
    pending.add(done);
    fireAndForget(forget(done), 'channels-view');
  },
  setStatusHeight,
  suspend: () => setHold((value) => value + 1),
  settle: async () => {
    while (pending.size) await Promise.all(pending);
    await new Promise((resolve) => setTimeout(resolve, 300));
    await new Promise((resolve) =>
      requestAnimationFrame(() => requestAnimationFrame(resolve))
    );
  },
  layoutProblems,
};

const root = document.getElementById('root');
if (root) render(() => <App />, root);
