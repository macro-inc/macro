import { type Accessor, createEffect, createMemo, on } from 'solid-js';

/**
 * What regroups a list's rows: Search's Best Matches as results arrive, and a
 * new search's rows landing. Search keeps the last search's rows on screen
 * while the next one loads, so the first row the search change focused can be
 * the last search's; once the rows settle, another item may lead.
 */
type FirstRowRegroups = {
  featuredIds: Accessor<readonly string[]>;
  firstId: Accessor<string | undefined>;
  /** Nothing is loading: the rows on screen are the current search's. */
  settled: Accessor<boolean>;
  enabled: Accessor<boolean>;
};

/**
 * Puts a list's focus on its first row, and puts it back there when the rows
 * regroup, as Search's Best Matches do while results arrive, only while focus
 * is still on the row it put it on and the keyboard isn't in the list: a row
 * the person arrowed to (even the first) or pointed to keeps the focus.
 */
export function createFirstRowFocus(options: {
  focusedId: () => string | undefined;
  focusFirst: () => void;
  /** Whether the keyboard is in the list, where the person moves the focus. */
  keyboardInList: () => boolean;
}) {
  let placed: string | undefined;
  const focusFirst = () => {
    options.focusFirst();
    placed = options.focusedId();
  };
  const regrouped = () => {
    if (options.keyboardInList()) return;
    const focused = options.focusedId();
    if (focused !== undefined && focused !== placed) return;
    focusFirst();
  };
  return {
    focusFirst,
    regrouped,
    /** Puts the focus back on the first row each time `regroups` regroup it. */
    regroupOn: (regroups: FirstRowRegroups) => {
      // Once the focus leaves the row it was put on, the person has moved
      // it: even back to that row, it is theirs, not placed.
      createEffect(
        on(
          options.focusedId,
          (focused) => {
            if (focused !== placed) placed = undefined;
          },
          { defer: true }
        )
      );
      createEffect(
        on(
          regroups.featuredIds,
          () => {
            if (regroups.enabled()) regrouped();
          },
          { defer: true }
        )
      );
      // Only as rows land: a list that changes later, as live rows do, keeps
      // the focus on its item.
      const settled = createMemo(regroups.settled);
      createEffect(
        on(
          settled,
          (settled) => {
            if (!settled || !regroups.enabled()) return;
            const first = regroups.firstId();
            const focused = options.focusedId();
            if (first === undefined || first === focused) return;
            // The new search's rows landed. Its first row takes the focus
            // from the last search's first row, where the search change put it
            // (Enter or ArrowDown from the field land there too), and from a
            // row that left the list (which drops the focus), even with the
            // keyboard in the list: only a row the person arrowed to keeps it.
            if (focused === undefined || focused === placed) {
              focusFirst();
              return;
            }
            regrouped();
          },
          { defer: true }
        )
      );
    },
  };
}
