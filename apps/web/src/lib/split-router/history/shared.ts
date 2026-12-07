import {
  formatLocation,
  parseLocation,
  readHistoryState,
} from '../routes/codec';
import type { ExternalLocation } from '../routes/types';
import { isRecord, type MaybePromise } from '../utils';

/** Where the adapters keep their slice of `history.state`. */
export const STATE_KEY = '__splitRouter';

/** The adapter's slice of `history.state`: its position in the session and the router's state. */
export type HistorySlice = {
  index: number;
  value?: ExternalLocation['state'];
};

type StoredSlice = { index: number; value?: unknown };

function isHistoryIndex(value: unknown): value is number {
  if (typeof value !== 'number') return false;

  return Number.isSafeInteger(value) && value >= 0;
}

function isStoredSlice(value: unknown): value is StoredSlice {
  return isRecord(value) && isHistoryIndex(value.index);
}

export function readSlice(state: unknown): HistorySlice | undefined {
  const stored = isRecord(state) ? state[STATE_KEY] : undefined;
  if (!isStoredSlice(stored)) return;

  return { index: stored.index, value: readHistoryState(stored.value) };
}

/**
 * History state for a write. A push carries only our slice: hosts such as
 * Solid Router stamp their own bookkeeping after a push, and inheriting the
 * previous entry's would corrupt it. A replace keeps the host's state.
 */
export function stateForWrite(options: {
  index: number;
  location: ExternalLocation;
  replace: boolean;
  current: unknown;
}): Record<string, unknown> {
  const own = {
    [STATE_KEY]: { index: options.index, value: options.location.state },
  };
  if (!options.replace) return own;

  const hostState = isRecord(options.current) ? options.current : {};

  return { ...hostState, ...own };
}

export function normalizeBase(base: string | undefined): string {
  return (base ?? '').replace(/\/+$/, '');
}

/** `/app` holds `/app` and `/app/…`, never `/application`. */
function isUnderBase(path: string, base: string): boolean {
  if (!base) return true;

  const lowerPath = path.toLowerCase();
  const lowerBase = base.toLowerCase();
  if (!lowerPath.startsWith(lowerBase)) return false;

  const rest = lowerPath.slice(lowerBase.length);

  return rest === '' || rest.startsWith('/');
}

/** The mount-relative location for a host path, or undefined outside the base. */
export function toMountLocation(
  hostPath: string,
  base: string,
  transformPath?: (path: string) => string
): Omit<ExternalLocation, 'state'> | undefined {
  const parsed = parseLocation(hostPath);
  if (!isUnderBase(parsed.path, base)) return;

  const relative = parsed.path.slice(base.length) || '/';
  const path = transformPath?.(relative) ?? relative;

  return { ...parsed, path };
}

export function hostPath(
  base: string,
  location: Omit<ExternalLocation, 'state'>
): string {
  return `${base}${formatLocation(location)}`;
}

const FORGOTTEN_KEY = `${STATE_KEY}:forgotten`;
/** The most entry ids kept; the oldest are dropped first. */
const FORGOTTEN_LIMIT = 500;

export type ForgottenEntries = {
  /** Forgets `entryIds` until the returned function stops it. */
  add(entryIds: readonly string[]): () => void;
  /** Also forget host entries `test` matches, until the returned function stops it. */
  skip(test: (location: ExternalLocation) => boolean): () => void;
  /** Whether a host entry shows a forgotten entry in any of its panes. */
  shows(location: ExternalLocation): boolean;
};

function readForgotten(storage: Storage | undefined): string[] {
  try {
    const saved: unknown = JSON.parse(storage?.getItem(FORGOTTEN_KEY) ?? '[]');
    if (!Array.isArray(saved)) return [];

    return saved.filter((id): id is string => typeof id === 'string');
  } catch {
    return [];
  }
}

/**
 * Entries the router dropped from its panes, kept in the tab's `storage` so a
 * reload still knows them. Entry ids are random, so a later entry never
 * reuses a forgotten id.
 */
export function createForgottenEntries(storage?: Storage): ForgottenEntries {
  const ids = new Set(readForgotten(storage));
  /**
   * Unreleased additions holding each id. Ids from before this document have
   * no holders and stay forgotten.
   */
  const holders = new Map<string, Set<object>>();
  const tests = createList<(location: ExternalLocation) => boolean>();

  const save = () => {
    try {
      storage?.setItem(FORGOTTEN_KEY, JSON.stringify([...ids]));
    } catch {
      // Without storage they are forgotten until a reload.
    }
  };

  return {
    add(entryIds) {
      const holder = {};
      for (const id of entryIds) {
        const held = holders.get(id);
        if (held) held.add(holder);
        else if (!ids.has(id)) holders.set(id, new Set([holder]));
        ids.add(id);
      }

      for (const id of ids) {
        if (ids.size <= FORGOTTEN_LIMIT) break;
        ids.delete(id);
        holders.delete(id);
      }

      save();

      return () => {
        for (const id of entryIds) {
          const held = holders.get(id);
          if (!held?.delete(holder) || held.size > 0) continue;

          holders.delete(id);
          ids.delete(id);
        }

        save();
      };
    },

    skip: tests.add,

    shows(location) {
      const showsId =
        location.state?.panes.some((pane) => ids.has(pane.entry)) ?? false;

      return showsId || tests.items().some((test) => test(location));
    },
  };
}

const SHOWN_KEY = `${STATE_KEY}:shown`;
/**
 * The most host locations kept, twice the 50 entries Chrome and Firefox keep
 * of a tab's session history; the oldest are dropped first.
 */
const SHOWN_LIMIT = 100;

export type ShownLocations = {
  /**
   * Records what the host entry at history `index` shows, in place of what it
   * showed before with the same pane entries and of `replaced`, what a
   * replace overwrote there.
   */
  add(
    location: ExternalLocation,
    index: number,
    replaced?: ExternalLocation
  ): void;
  /** Oldest first. */
  list(): readonly ExternalLocation[];
};

/** Pane state can be large and needn't survive JSON; a removal reads only entry ids and paths. */
function withoutPaneState(
  location: ExternalLocation
): ExternalLocation | undefined {
  const panes = location.state?.panes;
  if (!panes?.length) return;

  const { path, search, hash } = location;

  return {
    path,
    search,
    hash,
    state: { panes: panes.map(({ pane, entry }) => ({ pane, entry })) },
  };
}

type ShownEntry = { index: number; location: ExternalLocation };

/**
 * The index tells apart host entries that show the same pane entries, as a
 * pane's own Back leaves behind; the ids tell apart host entries a fresh
 * document in the tab numbers from 0 again.
 */
const shownKey = (index: number, location: ExternalLocation) =>
  `${index}:${location.state?.panes.map((pane) => pane.entry).join(' ') ?? ''}`;

function readShownLocation(value: unknown): ExternalLocation | undefined {
  if (!isRecord(value)) return;

  const { path, search, hash } = value;
  if (typeof path !== 'string') return;
  if (typeof search !== 'string' || typeof hash !== 'string') return;

  const state = readHistoryState(value.state);
  if (!state) return;

  return { path, search, hash, state };
}

function readShownEntry(value: unknown): ShownEntry | undefined {
  if (!isRecord(value) || !isHistoryIndex(value.index)) return;

  const location = readShownLocation(value.location);
  if (!location) return;

  return { index: value.index, location };
}

function readShown(storage: Storage | undefined): ShownEntry[] {
  try {
    const saved: unknown = JSON.parse(storage?.getItem(SHOWN_KEY) ?? '[]');
    if (!Array.isArray(saved)) return [];

    return saved.flatMap((value) => readShownEntry(value) ?? []);
  } catch {
    return [];
  }
}

/**
 * Host locations the tab has shown, kept in its `storage` so a reload still
 * knows them: the only record of entries from before a reload, which no pane
 * holds, so a removal can forget the ones that show what it removed.
 */
export function createShownLocations(storage?: Storage): ShownLocations {
  const shown = new Map(
    readShown(storage).map((entry) => [
      shownKey(entry.index, entry.location),
      entry,
    ])
  );

  const save = () => {
    try {
      storage?.setItem(SHOWN_KEY, JSON.stringify([...shown.values()]));
    } catch {
      // Without storage a reload starts the record over.
    }
  };

  return {
    add(location, index, replaced) {
      // A replace reuses the host entry, so what it showed there is gone.
      if (replaced) shown.delete(shownKey(index, replaced));

      const kept = withoutPaneState(location);
      if (!kept) {
        if (replaced) save();
        return;
      }

      const key = shownKey(index, kept);
      shown.delete(key);
      shown.set(key, { index, location: kept });

      for (const oldest of shown.keys()) {
        if (shown.size <= SHOWN_LIMIT) break;
        shown.delete(oldest);
      }

      save();
    },

    list: () => [...shown.values()].map((entry) => entry.location),
  };
}

/** The window's session storage, or undefined where the browser refuses it. */
export function sessionStorageOf(win: Window): Storage | undefined {
  try {
    return win.sessionStorage;
  } catch {
    return;
  }
}

/** How long a pass-over waits for the host to report where its step landed. */
export const STEP_TIMEOUT_MS = 300;

type PassOverHost = {
  go(delta: number): void;
  /** Puts back the entry the traversal started from. */
  replace(): void;
  /**
   * Nothing reported where the step landed: the host didn't move (after Back,
   * `back`, nothing comes before the entry), or it moved without an event.
   */
  unheard(back: boolean): void;
};

/**
 * Moves on from a forgotten entry Back or Forward landed on, the way the
 * router's own Back passes over removed entries. Back always takes one more
 * step, since pages from before the app can sit before its first entry, and
 * Forward does when an entry is known to exist there (`furthest` is the last
 * index known to); otherwise it returns where the traversal started. When the
 * positions can't tell which way it went, it puts that entry back. The adapter
 * calls `landed` whenever the host reports a move; a step that none reports
 * within `STEP_TIMEOUT_MS` is the host's to check (`unheard`).
 */
export function createPassOver() {
  let stranded: ReturnType<typeof setTimeout> | undefined;

  const landed = () => {
    clearTimeout(stranded);
    stranded = undefined;
  };

  const passOver = (
    on: HistorySlice,
    fromIndex: number,
    furthest: number,
    host: PassOverHost
  ) => {
    landed();
    const step = Math.sign(on.index - fromIndex);
    if (step === 0) {
      host.replace();
      return;
    }

    const goesOn = step < 0 || on.index + step <= furthest;
    if (!goesOn) {
      host.go(fromIndex - on.index);
      return;
    }

    host.go(step);
    stranded = setTimeout(() => {
      stranded = undefined;
      host.unheard(step < 0);
    }, STEP_TIMEOUT_MS);
  };

  return { passOver, landed };
}

/** Undo a reported change: step back when both positions are known, otherwise overwrite it. */
export function revertChange(
  landed: HistorySlice | undefined,
  previousIndex: number,
  host: { go(delta: number): MaybePromise<void>; replace(): MaybePromise<void> }
): MaybePromise<void> {
  const canStep = landed !== undefined && landed.index !== previousIndex;
  if (canStep) return host.go(previousIndex - landed.index);

  return host.replace();
}

type List<T> = {
  add(item: T): () => void;
  /** A copy, so items can be removed while iterating. */
  items(): readonly T[];
};

export function createList<T>(): List<T> {
  const items: T[] = [];

  return {
    add(item) {
      items.push(item);

      return () => {
        const index = items.indexOf(item);
        if (index >= 0) items.splice(index, 1);
      };
    },

    items: () => [...items],
  };
}
