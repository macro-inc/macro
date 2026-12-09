import { type Accessor, createDeferred, createMemo } from 'solid-js';

/** The visible page's occurrence state (`useCalendarOccurrenceData`). */
export interface VisiblePageData {
  isLoading: Accessor<boolean>;
  occurrencesQuery: { isFetching: boolean };
}

/**
 * Whether the visible page has loaded since the view last changed; a refetch
 * after that never counts it unloaded again. A view change keeps the page and
 * its query, whose state follows the new range only later in the same update,
 * so the check that counts it loaded runs a task later.
 */
export function createVisiblePageLoad<View>(options: {
  view: Accessor<View>;
  active: Accessor<VisiblePageData | undefined>;
}): Accessor<boolean> {
  const checked = createDeferred(
    () => {
      const active = options.active();
      return {
        view: options.view(),
        settled:
          active !== undefined &&
          !active.isLoading() &&
          !active.occurrencesQuery.isFetching,
      };
    },
    // Solid compares the first check with an unset value.
    { equals: (a, b) => a?.view === b?.view && a?.settled === b?.settled }
  );
  const loadedView = createMemo<{ view: View } | undefined>((loaded) => {
    const view = options.view();
    if (loaded?.view === view) return loaded;
    const check = checked();
    return check.view === view && check.settled ? { view } : undefined;
  });
  return () => loadedView()?.view === options.view();
}
