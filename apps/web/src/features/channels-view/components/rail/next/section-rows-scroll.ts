import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';

/**
 * Where a rail section's rows scroll, and where they start in that scroll
 * content. A section the rail scrolls (`railScroll`) lists its rows in the
 * rail's own scroll root, offset by how far down the rail the section's
 * viewport sits; otherwise the section scrolls its rows itself.
 *
 * Rows the rail scrolls have no scroll root until their start is read, which
 * happens as soon as the section's viewport is in the document: placed at the
 * top of the rail, a section below the fold would mount a screenful of rows
 * and drop all but its overscan a frame later. After that, and for a viewport
 * not yet in the document, the start is read on the next frame, again each
 * time `moved` changes.
 */
export function createSectionRowsScroll<E extends HTMLElement>(options: {
  /** The section's own viewport. */
  viewport: Accessor<E | undefined>;
  /** The rail's scroll root. */
  railRoot: Accessor<E | undefined>;
  railScroll: Accessor<boolean>;
  /** Changes whenever the section may have moved in the rail. */
  moved: Accessor<unknown>;
}) {
  const [start, setStart] = createSignal<number>();

  const readStart = () => {
    const railRoot = options.railRoot();
    let element: HTMLElement | undefined = options.viewport();
    let offset = 0;

    while (element && element !== railRoot) {
      offset += element.offsetTop;
      element =
        element.offsetParent instanceof HTMLElement
          ? element.offsetParent
          : undefined;
    }

    setStart(offset);
  };

  createEffect(
    on([options.viewport, options.railScroll, options.moved], ([viewport]) => {
      if (!options.railScroll() || !viewport) return;

      if (start() === undefined && viewport.isConnected) {
        readStart();
        return;
      }

      const frame = requestAnimationFrame(readStart);
      onCleanup(() => cancelAnimationFrame(frame));
    })
  );

  return {
    root: () => {
      if (!options.railScroll()) return options.viewport();
      return start() === undefined ? undefined : options.railRoot();
    },
    margin: () => (options.railScroll() ? (start() ?? 0) : 0),
  };
}
