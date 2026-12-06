import { type Accessor, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';

/** Region render order in the host, top to bottom. Add new regions here. */
export const FLOAT_REGIONS = ['accessory', 'call', 'timer', 'dock'] as const;

export type FloatRegionName = (typeof FLOAT_REGIONS)[number];

export type ScrollDockSource = {
  scroller: Accessor<HTMLElement | undefined>;
  isActive: Accessor<boolean>;
  blocked: Accessor<boolean>;
  programmatic: Accessor<boolean>;
  suppressed: Accessor<boolean>;
  resume: () => void;
};

type FloatRegionRegistration = {
  /** Unique identity; comparisons use this rather than object reference. */
  id: symbol;
  /** Higher wins; ties go to the most recently mounted contributor. May be
   *  reactive so a contributor can take a region over without remounting. */
  priority: number | Accessor<number>;
  /** Reactive gate: panel activity, keyboard visibility, etc. */
  isActive: Accessor<boolean>;
  /** Mount order, used to break priority ties. */
  seq: number;
  /** Pane-local chrome follows its content rather than the app-wide host. */
  anchor?: Accessor<HTMLElement | undefined>;
  pane?: string;
};

type FloatRegionScopeRegistration = {
  pane: string;
  anchor: Accessor<HTMLElement | undefined>;
  isActive: Accessor<boolean>;
};

const priorityOf = (registration: FloatRegionRegistration) =>
  typeof registration.priority === 'function'
    ? registration.priority()
    : registration.priority;

export type FloatRegionRegistrationHandle = {
  /** Reactive: whether this contribution currently wins its region. */
  isWinner: () => boolean;
  unregister: () => void;
};

function createFloatRegionsState() {
  // Regions are independent silos — keyed by region so winner recomputation
  // in one region never tracks changes in another.
  const [registrations, setRegistrations] = createStore(
    Object.fromEntries(
      FLOAT_REGIONS.map((region) => [region, [] as FloatRegionRegistration[]])
    ) as Record<FloatRegionName, FloatRegionRegistration[]>
  );
  const [mounts, setMounts] = createStore<
    Partial<Record<FloatRegionName, HTMLElement>>
  >({});
  const [hostHeight, setHostHeight] = createSignal(0);
  const [scopes, setScopes] = createSignal<FloatRegionScopeRegistration[]>([]);
  const [scrollDockSources, setScrollDockSources] = createSignal<
    ScrollDockSource[]
  >([]);
  const [drawers, setDrawers] = createSignal<Accessor<boolean>[]>([]);
  let nextSeq = 0;

  function register(
    input: Omit<FloatRegionRegistration, 'id' | 'seq'> & {
      region: FloatRegionName;
    }
  ): FloatRegionRegistrationHandle {
    const { region, ...rest } = input;
    const entry: FloatRegionRegistration = {
      ...rest,
      id: Symbol('float-region-registration'),
      seq: nextSeq++,
    };
    setRegistrations(region, (prev) => [...prev, entry]);
    return {
      isWinner: () => winnerOf(region)?.id === entry.id,
      unregister: () =>
        setRegistrations(region, (prev) =>
          prev.filter((r) => r.id !== entry.id)
        ),
    };
  }

  function winnerOf(
    region: FloatRegionName
  ): FloatRegionRegistration | undefined {
    let winner: FloatRegionRegistration | undefined;
    for (const r of registrations[region]) {
      if (!r.isActive()) continue;
      if (
        !winner ||
        priorityOf(r) > priorityOf(winner) ||
        (priorityOf(r) === priorityOf(winner) && r.seq > winner.seq)
      ) {
        winner = r;
      }
    }
    return winner;
  }

  return {
    register,
    registerScrollDock: (source: ScrollDockSource) => {
      setScrollDockSources((previous) => [...previous, source]);
      return () =>
        setScrollDockSources((previous) =>
          previous.filter((entry) => entry !== source)
        );
    },
    scrollDockSource: () =>
      scrollDockSources().findLast((source) => source.isActive()),
    registerDrawer: (open: Accessor<boolean>) => {
      setDrawers((previous) => [...previous, open]);
      return () =>
        setDrawers((previous) => previous.filter((entry) => entry !== open));
    },
    drawerOpen: () => drawers().some((open) => open()),
    registerScope: (scope: FloatRegionScopeRegistration) => {
      setScopes((previous) => [...previous, scope]);
      return () =>
        setScopes((previous) => previous.filter((entry) => entry !== scope));
    },
    anchor: (region: FloatRegionName) => {
      const winner = winnerOf(region);
      const anchor = winner?.anchor?.();
      if (anchor || !winner?.pane) return anchor;
      const entries = scopes();
      for (let index = entries.length - 1; index >= 0; index--) {
        const scope = entries[index]!;
        if (scope.pane === winner.pane && scope.isActive())
          return scope.anchor();
      }
    },
    setMount: (region: FloatRegionName, el: HTMLElement) =>
      setMounts(region, el),
    mount: (region: FloatRegionName) => mounts[region],
    /** Reserved layout height of the bottom-chrome stack, in px.
     *  Same value as the `--mobile-content-inset-bottom` CSS variable. */
    hostHeight,
    setHostHeight,
  };
}

/** Global mobile bottom-chrome registry — one host per app (see FloatRegionHost). */
export const FloatRegions = createFloatRegionsState();
