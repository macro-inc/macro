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
  add(entryIds: readonly string[]): void;
  /** Whether history state shows a forgotten entry in any of its panes. */
  shows(state: ExternalLocation['state']): boolean;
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

  const save = () => {
    try {
      storage?.setItem(FORGOTTEN_KEY, JSON.stringify([...ids]));
    } catch {
      // Without storage they are forgotten until a reload.
    }
  };

  return {
    add(entryIds) {
      // Another router in this tab may have added some since this one loaded.
      for (const id of readForgotten(storage)) ids.add(id);
      for (const id of entryIds) ids.add(id);

      for (const id of ids) {
        if (ids.size <= FORGOTTEN_LIMIT) break;
        ids.delete(id);
      }

      save();
    },

    shows: (state) => state?.panes.some((pane) => ids.has(pane.entry)) ?? false,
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

/**
 * Moves on from a forgotten entry Back or Forward landed on, the way the
 * router's own Back passes over removed entries: one more step the same way
 * when the host is known to hold an entry there (`furthest` is the last
 * index known to exist), otherwise back to where the traversal started, or
 * over the entry when the positions can't tell which way it went.
 */
export function passOver(
  landed: HistorySlice,
  fromIndex: number,
  furthest: number,
  host: { go(delta: number): void; replace(): void }
): void {
  const step = Math.sign(landed.index - fromIndex);
  const next = landed.index + step;
  const known = step !== 0 && next >= 0 && next <= furthest;
  if (known) {
    host.go(step);
    return;
  }

  if (step !== 0) {
    host.go(fromIndex - landed.index);
    return;
  }

  host.replace();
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
