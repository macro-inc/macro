import { onElementConnect } from '@core/util/onElementConnect';
import type { MachineDef, Transition } from '@macro-inc/machine';
import { createSolidMachine, solidScope } from '@macro-inc/machine/solid';
import {
  type Accessor,
  createEffect,
  createMemo,
  on,
  onCleanup,
} from 'solid-js';
import { match, P } from 'ts-pattern';

/** Where a section sits: its own viewport inside the rail's scroll root. */
type SectionPlace = {
  readonly viewport: HTMLDivElement;
  readonly railRoot: HTMLDivElement;
};

export type SectionRowsScrollState =
  /** The section scrolls its rows itself, or has no viewport or rail yet. */
  | { readonly t: 'own' }
  /** The rail scrolls the rows; their start is read once the update placing the section ends. */
  | ({ readonly t: 'placing' } & SectionPlace)
  /** The rows start `start` px down the rail; `stale` reads it again next frame. */
  | ({
      readonly t: 'placed';
      readonly start: number;
      readonly stale: boolean;
    } & SectionPlace);

export type SectionRowsScrollEvent =
  /** The section's viewport, the rail, who scrolls the rows, or where the section sits may have changed. */
  | {
      readonly t: 'layout';
      readonly viewport: HTMLDivElement | undefined;
      readonly railRoot: HTMLDivElement | undefined;
      readonly railScroll: boolean;
    }
  /** Where the viewport starts in the rail; undefined once it left the document. */
  | { readonly t: 'read'; readonly start: number | undefined };

type SectionRowsScrollTransition = Transition<SectionRowsScrollState, never>;

/** Where the event places the section, when the rail scrolls its rows. */
const placeOf = (
  e: Extract<SectionRowsScrollEvent, { t: 'layout' }>
): SectionPlace | undefined =>
  e.railScroll && e.viewport && e.railRoot
    ? { viewport: e.viewport, railRoot: e.railRoot }
    : undefined;

const samePlace = (a: SectionPlace, b: SectionPlace) =>
  a.viewport === b.viewport && a.railRoot === b.railRoot;

/** Rows the rail scrolls wait for their start again in a new place. */
const placing = (place: SectionPlace | undefined): SectionRowsScrollState =>
  place ? { t: 'placing', ...place } : { t: 'own' };

export const SECTION_ROWS_SCROLL_DEF: MachineDef<
  SectionRowsScrollState,
  SectionRowsScrollEvent
> = {
  own: {
    on: (_s, e) =>
      match(e)
        .returnType<SectionRowsScrollTransition | undefined>()
        .with({ t: 'layout' }, (e) => ({ state: placing(placeOf(e)) }))
        .with({ t: 'read' }, () => undefined)
        .exhaustive(),
  },
  placing: {
    on: (s, e) =>
      match(e)
        .returnType<SectionRowsScrollTransition | undefined>()
        .with({ t: 'layout' }, (e) => {
          const place = placeOf(e);
          // The read still to come sees where the section ends up.
          if (place && samePlace(s, place)) return undefined;
          return { state: placing(place) };
        })
        // A viewport out of the document waits until it is back.
        .with({ t: 'read', start: P.nullish }, () => ({ state: { ...s } }))
        .with({ t: 'read', start: P.number }, ({ start }) => ({
          state: {
            t: 'placed',
            viewport: s.viewport,
            railRoot: s.railRoot,
            start,
            stale: false,
          },
        }))
        .exhaustive(),
  },
  placed: {
    on: (s, e) =>
      match(e)
        .returnType<SectionRowsScrollTransition | undefined>()
        .with({ t: 'layout' }, (e) => {
          const place = placeOf(e);
          if (place && samePlace(s, place))
            return { state: { ...s, stale: true } };
          return { state: placing(place) };
        })
        .with({ t: 'read', start: P.nullish }, () => ({
          state: placing({ viewport: s.viewport, railRoot: s.railRoot }),
        }))
        .with({ t: 'read', start: P.number }, ({ start }) => {
          if (start === s.start && !s.stale) return undefined;
          return { state: { ...s, start, stale: false } };
        })
        .exhaustive(),
  },
};

/** How far down the rail's scroll content `viewport` starts, if it is in the document. */
function readStart({ viewport, railRoot }: SectionPlace) {
  if (!viewport.isConnected) return undefined;
  let element: HTMLElement | undefined = viewport;
  let offset = 0;
  while (element && element !== railRoot) {
    offset += element.offsetTop;
    element =
      element.offsetParent instanceof HTMLElement
        ? element.offsetParent
        : undefined;
  }
  return offset;
}

/**
 * Where a rail section's rows scroll, and where they start in that scroll
 * content. A section the rail scrolls (`railScroll`) lists its rows in the
 * rail's own scroll root, offset by how far down the rail the section's
 * viewport sits; otherwise the section scrolls its rows itself.
 *
 * Rows the rail scrolls have no scroll root until their start is read: placed
 * at the top of the rail, a section below the fold would mount a screenful of
 * rows and drop all but its overscan a frame later. The start is read first
 * once the section's viewport is in the document and the update that put it
 * there has finished, before the frame is drawn: during that update the rail
 * places the section at an estimate, and moves it once it has measured the
 * sections above. After that it is read again on the next frame whenever
 * `moved` changes. A new viewport (the section closed and opened again), a new
 * rail root, or rows the section scrolled itself in the meantime wait for a
 * new first read, and so does a viewport that left the document.
 */
export function createSectionRowsScroll(options: {
  /** The section's own viewport. */
  viewport: Accessor<HTMLDivElement | undefined>;
  /** The rail's scroll root, which holds the viewport for as long as the section lives. */
  railRoot: Accessor<HTMLDivElement | undefined>;
  railScroll: Accessor<boolean>;
  /**
   * Changes whenever the section may have moved in the rail: nothing else
   * tells a placed section that its viewport sits somewhere new.
   */
  moved: Accessor<unknown>;
}) {
  const machine = createSolidMachine({
    initial: { t: 'own' },
    def: SECTION_ROWS_SCROLL_DEF,
    scopes: {
      placing: solidScope((state, dispatch) => {
        let current = true;
        onCleanup(() => {
          current = false;
        });
        onElementConnect(state.viewport, () => {
          queueMicrotask(() => {
            if (current) dispatch({ t: 'read', start: readStart(state) });
          });
        });
      }),
      placed: (state, dispatch) => {
        if (!state.stale) return;
        const frame = requestAnimationFrame(() =>
          dispatch({ t: 'read', start: readStart(state) })
        );
        return () => cancelAnimationFrame(frame);
      },
    },
  });

  createEffect(
    on(
      [options.viewport, options.railRoot, options.railScroll, options.moved],
      ([viewport, railRoot, railScroll]) =>
        machine.dispatch({ t: 'layout', viewport, railRoot, railScroll })
    )
  );

  const placed = () => machine.matches('placed');
  return {
    root: createMemo(() => {
      if (!options.railScroll()) return options.viewport();
      return placed()?.railRoot;
    }),
    margin: createMemo(() =>
      options.railScroll() ? (placed()?.start ?? 0) : 0
    ),
  };
}
