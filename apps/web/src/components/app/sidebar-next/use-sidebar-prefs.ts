import { createAssertedContextProvider } from '@core/context/createContext';
import { createSignal, onMount } from 'solid-js';

const STORAGE_KEY = 'macro:sidebar:prefs';
const LEGACY_PINNED_KEY = 'macro:sidebar:pinned-items';

/** Items hidden from the rail by default (reachable via the More menu). */
export const DEFAULT_HIDDEN_IDS = [
  'calls',
  'reviews',
  'booking-links',
  'activity',
] as const;

export type SidebarPrefs = {
  /** Item ids hidden from the outer rail. */
  hidden: Set<string>;
  /** Custom rail order. Missing ids fall back to the default catalog order. */
  order: string[];
  /** Whether the rail shows each button's label beside its icon. */
  expanded: boolean;
};

type StoredPrefs = {
  version?: 1 | 2;
  hidden?: string[];
  order?: string[];
  expanded?: boolean;
};

function defaultPrefs(): SidebarPrefs {
  return {
    hidden: new Set(DEFAULT_HIDDEN_IDS),
    order: [],
    expanded: false,
  };
}

/**
 * The saved preferences, read from this device's storage. The app reads them
 * outside the sidebar too, to find the default page.
 */
export function loadSidebarPrefs(): SidebarPrefs {
  try {
    const stored = localStorage.getItem(STORAGE_KEY);
    if (stored) {
      const parsed = JSON.parse(stored) as StoredPrefs;
      const hidden = [...(parsed.hidden ?? [])];
      // Scheduling was previously More-only, before it became customizable.
      if (parsed.version === undefined && !hidden.includes('booking-links')) {
        hidden.push('booking-links');
      }
      // Activity joined the rail after version 1; start it in More.
      if ((parsed.version ?? 0) < 2 && !hidden.includes('activity')) {
        hidden.push('activity');
      }
      return {
        hidden: new Set(hidden),
        order: Array.isArray(parsed.order) ? parsed.order : [],
        expanded: parsed.expanded === true,
      };
    }

    // Migrate the short-lived pinned-items key (calls/reviews only).
    const legacy = localStorage.getItem(LEGACY_PINNED_KEY);
    if (legacy) {
      const pinned = JSON.parse(legacy);
      if (Array.isArray(pinned)) {
        const pinnedSet = new Set(pinned as string[]);
        const hidden = DEFAULT_HIDDEN_IDS.filter((id) => !pinnedSet.has(id));
        localStorage.removeItem(LEGACY_PINNED_KEY);
        const prefs = {
          hidden: new Set(hidden),
          order: [] as string[],
          expanded: false,
        };
        savePrefs(prefs);
        return prefs;
      }
    }
  } catch {
    // Ignore parse errors
  }
  return defaultPrefs();
}

function savePrefs(prefs: SidebarPrefs): void {
  try {
    const payload: StoredPrefs = {
      version: 2,
      hidden: [...prefs.hidden],
      order: prefs.order,
      expanded: prefs.expanded,
    };
    localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
  } catch {
    // Ignore storage errors
  }
}

export const [SidebarPrefsProvider, useSidebarPrefs] =
  createAssertedContextProvider('SidebarPrefs', () => {
    const [prefs, setPrefs] = createSignal<SidebarPrefs>(defaultPrefs());
    onMount(() => setPrefs(loadSidebarPrefs()));

    function updatePrefs(
      mutator: (current: SidebarPrefs) => SidebarPrefs
    ): void {
      setPrefs((current) => {
        const next = mutator(current);
        savePrefs(next);
        return next;
      });
    }

    /** Hide an item from the outer rail. */
    function hideSidebarItem(itemId: string): void {
      updatePrefs((current) => {
        const hidden = new Set(current.hidden);
        hidden.add(itemId);
        return { ...current, hidden };
      });
    }

    /** Show an item on the outer rail. */
    function showSidebarItem(itemId: string): void {
      updatePrefs((current) => {
        const hidden = new Set(current.hidden);
        hidden.delete(itemId);
        return { ...current, hidden };
      });
    }

    /** Toggle whether an item is visible on the outer rail. */
    function setSidebarItemVisible(itemId: string, visible: boolean): void {
      if (visible) showSidebarItem(itemId);
      else hideSidebarItem(itemId);
    }

    /** Reorder items by moving the item at `fromIndex` to `toIndex`. */
    function reorderSidebarItems(
      fromIndex: number,
      toIndex: number,
      orderIds: readonly string[]
    ): void {
      if (fromIndex === toIndex) return;
      if (fromIndex < 0 || toIndex < 0) return;
      if (fromIndex >= orderIds.length || toIndex >= orderIds.length) return;

      const nextOrder = [...orderIds];
      const [removed] = nextOrder.splice(fromIndex, 1);
      nextOrder.splice(toIndex, 0, removed);

      updatePrefs((current) => ({ ...current, order: nextOrder }));
    }

    /** Show or hide the rail's labels beside its icons. */
    function setRailExpanded(expanded: boolean): void {
      updatePrefs((current) => ({ ...current, expanded }));
    }

    return {
      prefs,
      railExpanded: () => prefs().expanded,
      setRailExpanded,
      hideSidebarItem,
      setSidebarItemVisible,
      reorderSidebarItems,
    };
  });
