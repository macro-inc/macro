import { untrack } from 'solid-js';
import type { HistoryAdapter } from '../history/types';
import { layoutShape } from '../panes/layout-tree';
import {
  decodePanes,
  encodePanes,
  sameExternalLocation,
} from '../routes/codec';
import type { SplitRoutesManifest } from '../routes/manifest';
import type {
  Entry,
  ExternalLocation,
  PaneId,
  WriteMode,
} from '../routes/types';
import type { RouterPanes } from './types';

export type Url = ReturnType<typeof createUrl>;

/** The most removals whose entries Back and Forward pass over; the oldest are dropped first. */
const REMOVALS_LIMIT = 500;

/** Writes the panes to the URL, and remembers the URL they were last known to show. */
export function createUrl(options: {
  routes: SplitRoutesManifest;
  history: HistoryAdapter;
  panes: RouterPanes;
}) {
  const { routes, history, panes } = options;
  let lastKnown: ExternalLocation = history.read();
  let removals: ((entry: Entry) => boolean)[] = [];
  // A released removal forgets and passes over nothing, also if it runs or commits later.
  const released = new WeakSet<(entry: Entry) => boolean>();
  // What stops passing over the entry ids each removal dropped, outside the
  // capped removals so a release clears them after its removal was dropped.
  const remembers = new WeakMap<(entry: Entry) => boolean, (() => void)[]>();

  /** Entry ids in some pane's history, open or parked. */
  const heldIds = () =>
    new Set(
      untrack(panes.retained).flatMap(
        (pane) =>
          untrack(() => panes.read(pane))?.entries.map((entry) => entry.id) ??
          []
      )
    );

  /** Back and Forward pass over host entries showing `entryIds` until `showed`'s removal is released. */
  const forgetFor = (
    entryIds: readonly string[],
    showed: (entry: Entry) => boolean
  ) => {
    if (entryIds.length === 0 || released.has(showed)) return;

    const remember = history.forget?.(entryIds);
    if (!remember) return;

    remembers.set(showed, [...(remembers.get(showed) ?? []), remember]);
  };

  const shownPanes = () =>
    untrack(panes.ids).flatMap((pane) => {
      const entry = untrack(() => panes.current(pane));
      if (!entry) return [];

      return [{ paneId: pane, entry }];
    });

  return {
    lastKnown: () => lastKnown,

    /** The URL shows `location` now, though the router didn't write it. */
    remember(location: ExternalLocation) {
      lastKnown = location;
    },

    /** `landed` is the URL a URL navigation landed on; its hash and global keys carry over. */
    write(mode: WriteMode, writeOptions: { landed?: ExternalLocation } = {}) {
      const shown = shownPanes();
      if (shown.length === 0) return;

      const { landed } = writeOptions;
      const basis = landed ?? lastKnown;
      const keepHash = landed !== undefined;
      const layout = untrack(panes.layout);
      const next = encodePanes(routes, shown, basis, {
        keepHash,
        layout: layout && layoutShape(layout),
      });
      if (sameExternalLocation(next, lastKnown)) return;

      // A write that throws never reached the URL, so it isn't known yet.
      history.write(next, { mode });
      lastKnown = next;
    },

    /** Entries `showed`'s removal dropped from the panes' histories, which Back and Forward pass over. */
    forget: forgetFor,

    /**
     * Until `release`, Back and Forward also pass over a host entry showing
     * what `showed` matches under an id no pane holds: one the router's own
     * Back rewrote, one from before a reload, or one of a closed pane. The
     * host locations the tab has shown name most of them, and forgetting
     * those keeps them passed over after later reloads; the rule covers the
     * rest for the rest of the session.
     */
    passOverShowing(showed: (entry: Entry) => boolean) {
      if (released.has(showed) || removals.includes(showed)) return;

      removals = [...removals, showed].slice(-REMOVALS_LIMIT);

      const shown = history.shown?.() ?? [];
      if (shown.length === 0) return;

      const held = heldIds();
      const unheldShowing = shown.flatMap((location) =>
        decodePanes(routes, location).panes.flatMap(({ entry }) =>
          !held.has(entry.id) && showed(entry) ? [entry.id] : []
        )
      );
      forgetFor([...new Set(unheldShowing)], showed);
    },

    /**
     * What `showed`'s removal hid is back (an Undo, or a failed write): Back
     * and Forward stop passing over the entries it dropped and the host
     * entries showing it.
     */
    release(showed: (entry: Entry) => boolean) {
      released.add(showed);
      removals = removals.filter((each) => each !== showed);
      for (const remember of remembers.get(showed) ?? []) remember();
      remembers.delete(showed);
    },

    /** Whether `location` shows something removed under an id no pane holds. */
    showsRemoved(location: ExternalLocation): boolean {
      if (removals.length === 0) return false;

      const held = heldIds();

      return decodePanes(routes, location).panes.some(
        ({ entry }) =>
          !held.has(entry.id) && removals.some((showed) => showed(entry))
      );
    },

    /** An href for one pane's current entry, for copying or a new tab. */
    href(pane: PaneId): string {
      const entry = untrack(() => panes.current(pane));
      if (!entry) return '';

      const single = [{ paneId: pane, entry }];

      return history.href(encodePanes(routes, single, lastKnown));
    },
  };
}
