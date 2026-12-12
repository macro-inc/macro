import { LIST_VIEW_ID, type ListView } from '@app/constants/list-views';
import {
  parseAgentDmRoute,
  parseAgentsRoute,
} from '@app/features/agents-view/core/route';
import type {
  Entry,
  NavigationResult,
  PaneArrival,
  PaneId,
  SplitLocation,
  SplitNavigateOptions,
  SplitRouter,
  SplitSearchUpdate,
  SplitSide,
} from '@app/lib/split-router';
import { claimOf } from '@app/lib/split-router';
import { trackNavigationLifecycle } from '@app/observability/navigation-lifecycle';
import { globalTabManager } from '@app/signal/tabLayout';
import { consumeOpenInNewTabIntent } from '@components/app/tab-layout/open-in-tab-intent';
import type {
  BlockAlias,
  BlockAliasContext,
  BlockComponentProps,
  BlockName,
} from '@core/block';
import { isBlockAlias, resolveBlockAlias } from '@core/constant/allBlocks';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type {
  BlockInstanceHandle,
  BlockOrchestrator,
} from '@core/orchestrator';
import { useFocusLock } from '@core/util/createControlledOpenSignal';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { debounce } from '@solid-primitives/scheduled';
import {
  type Accessor,
  batch,
  createComputed,
  createMemo,
  createSignal,
  type JSXElement,
  mapArray,
  onCleanup,
  untrack,
} from 'solid-js';
import { createStore, produce, type Store } from 'solid-js/store';
import {
  type ComponentMeta,
  type ComponentMetaMap,
  resolveComponent,
} from './componentRegistry';
import { contentReference } from './content-reference';
import {
  type ContentInstance,
  createContentInstanceRegistry,
} from './contentInstanceRegistry';
import { createListReturns, type ListReturns } from './list-return';
import { adjacentPane, type SplitDirection } from './split-direction';
import { fitsNewColumn, fitsSplit, type TileArea } from './split-geometry';
import { viewRestorationKey } from './view-restoration-key';
import { createViewState, type ViewState } from './view-state';

/** Checked on every route change in a pane, so entry state is captured before the pane moves. */
const ENTRY_STATE_GUARD_DEPTH = Number.MAX_SAFE_INTEGER;

type MaybePromise<T> = T | Promise<T>;

async function settleNavigation(
  result: Promise<NavigationResult>,
  then: (outcome: NavigationResult) => void
) {
  then(await result);
}

/** Runs `then` once a router navigation settles, right away when it already has. */
function afterNavigation(
  result: MaybePromise<NavigationResult>,
  then: (outcome: NavigationResult) => void
): void {
  if (result instanceof Promise) {
    fireAndForget(settleNavigation(result, then), 'split-layout');
    return;
  }

  then(result);
}

export type SplitId = string & { readonly SplitId: unique symbol };
type SplitKey = `${BlockName | BlockAlias | 'component'}:${string}`;

/**
 * Per-entry runtime state, opaque at the layout-manager level.
 * Owned by components via `useEntryState`. Survives back/forward within a
 * split's history and can be supplied on fresh entries. Does not contribute to entry identity.
 */
export type EntryState = Record<string, unknown>;

type SplitContentState = {
  /**
   * Whether to preserve the params originally passed when navigating to this content.
   * If false, then it only does so the first time.
   */
  preserveParams?: boolean;
  state?: EntryState;
  /** Per-entry integration metadata, opaque to the layout manager. */
  entryMetadata?: unknown;
};

export type SplitContent = SplitContentState &
  (
    | {
        type: BlockName | BlockAlias;
        id: string;
        params?: BlockComponentProps[BlockName];
        aliasContext?: BlockAliasContext;
      }
    | {
        type: 'component';
        id: string;
        params?: Record<string, unknown>;
      }
  );

export type SplitContentType = SplitContent['type'];

/**
 * Why a split's mounted content changed. Read via `useNavigationCause` to
 * adjust behavior that depends on whether the user arrived fresh vs. via
 * back/forward (e.g. don't auto-focus the search bar on history navigation).
 */
export type NavigationCause =
  | 'fresh'
  | 'history-back'
  | 'history-forward'
  | 'replace';

function keyOfSplitContent(s: SplitContent): SplitKey {
  return `${s.type}:${s.id}`;
}

type ElementFn = () => JSXElement;

type BlockMount = {
  kind: 'block';
  type: string;
  id: string;
  handle: BlockInstanceHandle;
  element: ElementFn;
  aliasContext?: BlockAliasContext;
};

type ComponentMount = {
  kind: 'component';
  name: string;
  element: ElementFn;
  meta: Store<ComponentMeta>;
  updateMeta: (data: Omit<ComponentMeta, 'kind'>) => void;
};

export type SplitMount = BlockMount | ComponentMount;

export type PopoverSplitOptions = {
  content: SplitContent;
  /**
   * Most of the window rather than the default dialog width: for content
   * built around a picture, such as an agent's screen.
   */
  wide?: boolean;
  /** Handles a close request. Call `close` to finish closing the popover. */
  onClose?: (close: () => void) => void;
  /**
   * Where focus returns on close, in place of the element focused when the
   * popover opened, which may be gone by then.
   */
  returnFocus?: () => HTMLElement | undefined;
};

export type PopoverSplitHandle = {
  close: () => void;
  isOpen: () => boolean;
  content: () => SplitContent;
  id: string;
};

export type ReferredFrom =
  | ListView
  | 'kommand-menu'
  | 'mention'
  | 'attachment'
  | 'launcher'
  | 'sidebar'
  | 'dock'
  | 'home'
  | 'entity-actions-menu'
  | 'hotkey'
  | 'quick-access'
  | 'file-upload'
  | 'fork'
  | null;

export type ReplaceAllSplitsOptions = {
  /** Resume a view that opted into layout-owned session state. */
  resume?: boolean;
  referredFrom?: ReferredFrom;
  /** Router state validated by the destination route, separate from runtime EntryState. */
  routeState?: unknown;
};

export type SplitState = {
  id: SplitId;
  content: SplitContent; // mirror of the pane's current router entry
  mount: SplitMount; // contains pinned element
  referredFrom: ReferredFrom;
  /** Source of this arrival, cleared when the next navigation omits one. */
  lastNavigationSource: ReferredFrom;
};

export type CreateNewSplitOptions = {
  content?: SplitContent;
  activate?: boolean;
  /** Shell components only; entity blocks are always single-instance. */
  allowDuplicate?: boolean;
  referredFrom: ReferredFrom;
  beside?: SplitPlacement;
};

/** A new split beside `split`, on `side`. */
export type SplitPlacement = { split: SplitId; side: SplitSide };

export type OpenWithSplitOptions = {
  /** Resume an opted-in view; explicit new-split actions stay fresh. */
  resume?: boolean;
  /** Route-owned targets must pass through middleware and content claims before opening. */
  search?: Record<string, SplitSearchUpdate>;
  /** Schema-validated route state, separate from opaque runtime EntryState. */
  routeState?: unknown;
  /** Runs after a cooperating navigator applies or reuses its destination. */
  onApplied?: () => void;
  mergeHistory?: boolean;
  activate?: boolean;
  referredFrom?: ReferredFrom;
  /** Shell components only; entity blocks are always single-instance. */
  allowDuplicate?: boolean;
  /**
   * With `preferNewSplit`, duplicate a shell component only when a new split
   * fits where it opens (below its source on an Option+Shift click); without
   * room the split already showing it is brought up.
   */
  duplicateWhenRoom?: boolean;
  replaceWhenFull?: boolean;
  /** If true, prefers opening in a new split. May still replace if layout is at capacity. */
  preferNewSplit?: boolean;
  /**
   * When the router brings up a split already showing the content instead,
   * that split takes the keyboard, as `bringForward` gives a reused view.
   */
  focusShownPane?: boolean;
  /** Where a new split goes; a full-height split at the end by default. */
  beside?: SplitPlacement;
  handle?: SplitHandle;
  /**
   * Ask the block to land on its latest content via the `goToLatest` block
   * method. Covers content that is already mounted (e.g. a channel open in
   * another split parked at an old scroll position), which would otherwise
   * just be activated as-is. Omit when navigating to a specific location
   * within the block.
   */
  reopen?: 'latest';
};

export type OpenSplitResult = {
  /** The source panel supplied by the caller, if any. */
  sourceOwner?: SplitId;
} & (
  | { status: 'opened'; split: SplitHandle }
  | { status: 'reused'; owner: ContentInstance['owner']; split?: SplitHandle }
  | { status: 'unavailable'; split?: undefined }
  | { status: 'navigating'; split?: undefined }
);

export enum SplitEvent {
  Insert,
  Remove,
  ContentChange,
  ReturnFocus,
}

export type SplitEventPayload = {
  [SplitEvent.Insert]: {
    activate?: boolean;
    initial?: SplitContent;
    splitId: SplitId;
  };
  [SplitEvent.Remove]: {
    splitId: SplitId;
    splitIndex: number;
  };
  [SplitEvent.ContentChange]: {
    splitId: SplitId;
    splitIndex: number;
    newContent: SplitContent;
    previousContent: SplitContent;
    cause: NavigationCause;
    referredFrom?: ReferredFrom;
  };
  [SplitEvent.ReturnFocus]: void;
};

export type SplitEventWithType =
  | ({ type: SplitEvent.Insert } & SplitEventPayload[SplitEvent.Insert])
  | ({ type: SplitEvent.Remove } & SplitEventPayload[SplitEvent.Remove])
  | ({
      type: SplitEvent.ContentChange;
    } & SplitEventPayload[SplitEvent.ContentChange])
  | { type: SplitEvent.ReturnFocus };

/**
 * If a split layout helper passes and aliased block type, make sure to wrap
 * that with the alias info.
 * @param content
 * @returns
 */
function attachAliasContext(content: SplitContent): SplitContent {
  if (content.type !== 'component' && isBlockAlias(content.type)) {
    return {
      ...content,
      aliasContext: {
        alias: content.type,
        baseType: resolveBlockAlias(content.type),
      },
    };
  }
  return content;
}

export type OpenView = ContentInstance & {
  /** Present when this view is a top-level layout split, rather than an inline detail or popover. */
  topLevelSplit?: SplitHandle;
};

export type SplitLayoutOptions = {
  router: SplitRouter;
  /** Where content lives in the router's route table. */
  toLocation: (content: SplitContent) => SplitLocation;
  /** The content a router location shows. */
  toContent: (location: SplitLocation) => SplitContent;
  defaultSplitContent?: SplitContent;
  /**
   * Panes stack and only the front one shows, as on native mobile. Opens
   * add a pane in front unless they merge history, and activating a pane
   * behind moves it to the front.
   */
  stacked?: () => boolean;
  /** Changing the session retires retained snapshots and ownership of existing entries. */
  sessionKey?: Accessor<string | undefined>;
  /** True once when the click that opened a new split asked for it below its source. */
  consumeSplitBelowIntent?: () => boolean;
};

export type SplitManager = {
  readonly viewState: ViewState;
  /** Each split's way back from an open item to its view's list. */
  readonly listReturns: ListReturns;
  /** Whether the router has loaded the URL, so route-owned opens can run. */
  readonly contentNavigationReady: Accessor<boolean>;
  /** Changes when route-owned navigation becomes available. */
  readonly contentNavigationVersion: Accessor<number>;
  /** Find the view owning this content without activating it. */
  findOpenView: (
    content: SplitContent,
    options?: {
      /** Instances to pass over, such as those inside the asking split. */
      skip?: (view: ContentInstance) => boolean;
    }
  ) => OpenView | undefined;
  /**
   * The split that already shows this content, by its claim, outside
   * `exclude`: a hosted detail too, which `findOpenView` can't tell from its
   * host view, or a preview inside a split.
   */
  paneShowing: (
    content: SplitContent,
    exclude?: SplitId
  ) => SplitHandle | undefined;
  /** Register live inline views; call the returned function when the host is disposed. */
  registerOpenViews: (source: () => readonly ContentInstance[]) => () => void;
  readonly splits: Accessor<ReadonlyArray<SplitState>>;
  /** A split's state, including splits of parked panes, which `splits` omits. */
  splitState: (id: SplitId) => SplitState | undefined;
  readonly activeSplitId: Accessor<SplitId | undefined>;
  readonly activeSplit: Accessor<SplitHandle | undefined>;
  /** The split that was active before the active one. */
  readonly lastActiveSplitId: Accessor<SplitId | undefined>;
  readonly events: Accessor<SplitEventWithType | undefined>;

  // methods
  settled: () => Promise<void>;
  /** Get a split by its split id */
  getSplit: (id: SplitId) => SplitHandle | undefined;

  /** Remove a split by its split id */
  removeSplit: (id: SplitId) => void;

  /**
   * An Undo brought back what splits' `removeFromHistory(predicate)` removed:
   * the browser's Back and Forward reach it again.
   */
  releaseHistoryRemoval: (
    predicate: (content: SplitContent) => boolean
  ) => void;

  /** Swap a split with its immediate neighbor in the requested direction. */
  swapSplit: (id: SplitId, direction: 'left' | 'right') => void;

  /** Whether a split group has a neighbor in the requested direction. */
  canSwapSplit: (id: SplitId, direction: 'left' | 'right') => boolean;

  /** The split directional focus moves to from `id`, by where the splits tile. */
  adjacentSplit: (
    id: SplitId,
    direction: SplitDirection
  ) => SplitId | undefined;

  /** Create a new split with the provided initial content and activate it */
  createNewSplit: (options: CreateNewSplitOptions) => SplitHandle | undefined;

  openWithSplit: (
    content: SplitContent,
    options?: OpenWithSplitOptions
  ) => OpenSplitResult;

  /** Starts loading `content`'s route, as on hover, without opening it. */
  preloadContent: (content: SplitContent) => void;

  /** Set a split as active by its split id  */
  activateSplit: (id: SplitId) => void;
  /**
   * When the active split last changed, in `performance.now()` time, recorded
   * as it happens. The split focus tracker orders focus changes against it.
   */
  lastActivatedAt: () => number;

  spotlightSplit: (id: SplitId) => void;

  unSpotlightSplit: () => void;

  toggleSpotlightSplit: (id: SplitId) => void;

  getOrchestrator: () => BlockOrchestrator;

  /** Whether a new full-height split fits beside the others. */
  canAppendSplit: () => boolean;

  /** Whether splitting `id` toward `side` leaves every split its minimum size. */
  canSplit: (id: SplitId, side: SplitSide) => boolean;

  /** Divides every split's space equally. */
  resetSizes: () => void;

  /** Replace all splits with a single split containing the given content. */
  replaceAllSplits: (
    content: SplitContent,
    options?: ReplaceAllSplitsOptions
  ) => SplitHandle | undefined;

  /** Check if a split exists by its split id */
  hasSplit: (type: SplitContentType, id: string) => boolean;

  /** Get a potential split id by its content type and id */
  getSplitByContent: {
    <K extends keyof ComponentMetaMap>(
      type: 'component',
      id: K
    ): SplitHandle<ComponentMetaMap[K]> | undefined;
    (type: SplitContentType, id: string): SplitHandle | undefined;
  };

  /** Get a reactive string that is the display name of the active split. */
  tabTitle: () => string | undefined;

  /** A function to return focus to the most recent split. */
  returnFocus: () => void;

  /** The area the layout measured for its splits. */
  setTileArea: (area: TileArea) => void;

  /** Create a temporary popover split that renders content in a modal dialog */
  createPopoverSplit: (
    options: PopoverSplitOptions
  ) => PopoverSplitHandle | undefined;

  /** Get all active popover splits */
  getActivePopovers: () => PopoverSplitHandle[];

  /** Close all popover splits */
  closeAllPopovers: () => void;

  /** Splits on screen, in order; stacked panes show only the front one. */
  getVisibleSplits: () => SplitState[];

  /** Count of splits on screen. */
  getVisibleSplitCount: () => number;

  /** Get reactive accessor to popovers map */
  popovers: () => Map<
    string,
    {
      id: string;
      content: SplitContent;
      mount: SplitMount;
      isOpen: boolean;
      options: PopoverSplitOptions;
      handle: PopoverSplitHandle;
    }
  >;
};

export type SplitHandle<TMeta extends ComponentMeta = ComponentMeta> = {
  unregisterContentChangeListener: (
    cb: (payload: SplitEventPayload[SplitEvent.ContentChange]) => void
  ) => void;
  registerContentChangeListener: (
    cb: (payload: SplitEventPayload[SplitEvent.ContentChange]) => void
  ) => void;
  replace: (options: {
    next: SplitContent;
    mergeHistory?: boolean;
    referredFrom?: ReferredFrom;
    /** Show a shell here even while another split shows it. */
    allowDuplicate?: boolean;
  }) => void;
  /**
   * Point this split at a new id for the same mounted surface without remounting it.
   *
   * `replace` tears the mount down and builds a new one, which is right when
   * the user navigates somewhere else. This is the other case: the block is
   * already showing the right thing and only just learned what it is called.
   * The agent block opens on a client-minted placeholder and adopts its real
   * session id when the create resolves, with the composer the user is typing
   * into left untouched.
   *
   * Components may also adopt a resolved route id, as the Agents workspace does.
   * Only the id moves — same content type, same mount, same history entry
   * (rewritten in place, so Back still goes where it did and the URL swaps
   * without a new entry). A no-op unless the split currently shows content of
   * `type`.
   */
  adoptContentId: (options: {
    type: BlockName | 'component';
    nextId: string;
  }) => void;
  removeFromHistory: (predicate: (content: SplitContent) => boolean) => void;
  toggleSpotlight: (force?: boolean) => void;
  setDisplayName: (name: string) => void;
  canGoForward: () => boolean;
  content: () => SplitContent;
  isSpotLight: () => boolean;
  isPopover: () => boolean;
  displayName: () => string;
  canGoBack: () => boolean;
  isActive: () => boolean;
  isFirst: () => boolean;
  goForward: () => void;
  isLast: () => boolean;
  activate: () => void;
  goBack: () => void;
  /**
   * Jump back to the nearest earlier history entry matching `predicate`,
   * skipping the entries in between. Entries whose content another split
   * already displays are skipped too, since this split cannot mount them.
   * Returns false — navigating nowhere — when no earlier entry qualifies.
   */
  goBackTo: (predicate: (content: SplitContent) => boolean) => boolean;
  close: () => void;
  reset: (options?: { replace?: boolean }) => void;
  /** Returns the content item one step back in this split's history, without mutating. */
  previousContent: () => SplitContent | null;
  /**
   * Returns all history items up to and including the current one.
   */
  history: () => SplitContent[];
  id: SplitId;
  /** Component metadata store (only available for component splits) */
  meta: () => Store<TMeta> | undefined;
  /** Update component metadata (only available for component splits) */
  updateMeta: ((data: Omit<TMeta, 'kind'>) => void) | undefined;
  referredFrom: () => ReferredFrom;
  lastNavigationSource: () => ReferredFrom;
  /**
   * Cause of the most recent navigation event for this split. `'fresh'` on
   * initial mount, then updated by back/forward/replace/push.
   */
  lastNavigationCause: () => NavigationCause;
  /**
   * Register a function that captures a slice of this split's current entry
   * state. The captor is invoked just before any navigation away from the
   * current entry; its return value is merged into the entry's `state` field
   * keyed by `key`. Returns a teardown.
   */
  registerEntryStateCaptor: (key: string, getter: () => unknown) => () => void;
  /**
   * Immediately capture registered entry-state slices into the split's current
   * history entry. This is usually done implicitly on navigation, but here we offer
   * an explicit handle to trigger it manually, e.g. for mobile to manage it's split.
   */
  captureEntryState: () => void;
  /**
   * Read the `state` blob attached to this split's *current* history entry.
   * Returns `undefined` if no state has been captured.
   */
  currentEntryState: () => EntryState | undefined;
  /**
   * Replace the current history entry without remounting its content or
   * notifying content-identity listeners. Identity-changing updates are ignored.
   */
  updateCurrentEntry: (
    updater: (current: SplitContent) => SplitContent
  ) => void;
};

function createPinnedMount(
  orchestrator: BlockOrchestrator,
  content: SplitContent
): SplitMount {
  if (content.type === 'component') {
    const resolved = resolveComponent(content.id, content.params);
    const [meta, setMeta] = createStore<ComponentMeta>(
      resolved.initialMeta ?? {}
    );
    const updateMeta = (data: Omit<ComponentMeta, 'kind'>) => {
      setMeta({ kind: content.id, ...data } as ComponentMeta);
    };
    return {
      kind: 'component',
      name: content.id,
      element: resolved.element,
      meta,
      updateMeta,
    };
  }

  const blockType = resolveBlockAlias(content.type);
  const handle = orchestrator.createBlockInstance(blockType, content.id, {
    aliasContext: content.aliasContext,
    params: content.params,
  });

  return {
    kind: 'block',
    type: content.type,
    id: content.id,
    handle,
    element: handle.element,
    aliasContext: content.aliasContext,
  };
}

function contentIdentity(content: SplitContent) {
  const dm =
    content.type === 'component' ? parseAgentDmRoute(content.id) : undefined;
  if (dm) return { type: 'channel' as const, id: dm.channelId };

  const route =
    content.type === 'component' ? parseAgentsRoute(content.id) : undefined;
  return route
    ? {
        type:
          route.conversation.type === 'agent_session'
            ? ('agent' as const)
            : ('chat' as const),
        id: route.conversation.id,
      }
    : content;
}

/** A split is its router pane; the ids are the same string. */
export const paneOf = (id: SplitId) => id as string as PaneId;
export const splitOf = (pane: PaneId) => pane as string as SplitId;

export function createSplitLayout(
  orchestrator: BlockOrchestrator,
  options: SplitLayoutOptions
): SplitManager {
  const { router, toLocation, toContent, defaultSplitContent } = options;
  const stacked = () => options.stacked?.() ?? false;
  // When the active split last changed (see `lastActivatedAt`).
  let lastActivatedAt = 0;
  const [state, setState] = createStore<{
    splits: SplitState[];
    /** Splits whose panes the router parked: mounted elsewhere, off screen. */
    parked: SplitState[];
    activeSplitId: SplitId | undefined;
    lastActiveSplitId: SplitId | undefined;
    spotlightId: SplitId | undefined;
    popovers: Map<
      string,
      {
        id: string;
        content: SplitContent;
        mount: SplitMount;
        isOpen: boolean;
        options: PopoverSplitOptions;
        handle: PopoverSplitHandle;
      }
    >;
  }>({
    splits: [],
    parked: [],
    activeSplitId: undefined,
    lastActiveSplitId: undefined,
    spotlightId: undefined,
    popovers: new Map(),
  });
  const [lastEvent, setLastEvent] = createSignal<SplitEventWithType>();
  const viewState = createViewState({
    activeOwner: () => state.activeSplitId,
    sessionKey: options.sessionKey,
  });
  const listReturns = createListReturns();

  // A view in a parked split (a background desktop tab) keeps its selection
  // but holds nothing, so another tab can open the same content.
  const contentInstances = createContentInstanceRegistry(
    ({ split }) =>
      split === undefined || state.splits.some(({ id }) => id === split)
  );
  const unregisterContentInstances = contentInstances.register(() => [
    ...state.splits.map((split) => ({
      owner: split.id,
      content: contentIdentity(split.content),
      activate: () => getSplit(split.id)?.activate(),
    })),
    ...[...state.popovers.values()]
      .filter((popover) => popover.isOpen)
      .map((popover) => ({
        owner: popover.id,
        content: contentIdentity(popover.content),
      })),
  ]);
  onCleanup(unregisterContentInstances);
  const canOpenContent = (content: SplitContent, owner?: SplitId) =>
    !contentInstances.isOpenElsewhere(contentIdentity(content), owner);

  /**
   * Whether `content` lands on its shell's own claim (Notifications' list),
   * not on an entity the shell hosts (a CRM record in Customers). Only an open
   * aimed at a split (its header's view switcher) may duplicate the former
   * there; the rail and Go To bring up the split already showing it, and an
   * entity always stays in the one split that shows it.
   */
  const claimsItsShell = (content: SplitContent) =>
    content.type === 'component' &&
    claimOf(router.routes, toLocation(content).route) ===
      `component:${content.id}`;

  // An open that reuses a view gives it the keyboard, as a new split takes
  // focus: otherwise focus stays where the open started, in a split that is
  // no longer active, whose keys then stop working. Focus moves after the
  // event that asked for the open, because the browser focuses a row that
  // opens on mousedown once its handler returns.
  const returnFocusAfterOpen = debounce(
    () => dispatchEvent(SplitEvent.ReturnFocus, undefined),
    0
  );
  function bringForward(view: OpenView) {
    if (!view.activate) return;
    view.activate();
    if (!isTouchDevice()) returnFocusAfterOpen();
  }

  function paneShowing(
    content: SplitContent,
    exclude?: SplitId
  ): SplitHandle | undefined {
    const claim = claimOf(router.routes, toLocation(content).route);
    if (!claim) return;
    const holder = router.claims.holderOf(
      claim,
      exclude ? paneOf(exclude) : undefined
    );
    return holder?.pane ? getSplit(splitOf(holder.pane)) : undefined;
  }

  /** Resolve an entity to its owning view, regardless of how that view renders it. */
  function findOpenView(
    content: SplitContent,
    options: { skip?: (view: ContentInstance) => boolean } = {}
  ): OpenView | undefined {
    const identity = contentIdentity(content);
    const instance = contentInstances.find(identity, undefined, options.skip);
    if (instance) {
      const split = state.splits.find((split) => split.id === instance.owner);
      return {
        ...instance,
        topLevelSplit: split ? getSplit(split.id) : undefined,
      };
    }

    // Shells have no entity identity; find them by their route instead.
    if (identity.type !== 'component') return;
    const split = getSplitByContent(content.type, content.id);
    if (split && !options.skip?.({ owner: split.id, content: identity }))
      return {
        owner: split.id,
        content: identity,
        activate: split.activate,
        topLevelSplit: split,
      };
  }

  // Unmeasured, as on native mobile, every split fits.
  const [tileArea, setTileArea] = createSignal<TileArea>();

  const isFront = (id: SplitId) => state.splits.at(-1)?.id === id;
  const onScreen = (split: SplitState) => !stacked() || isFront(split.id);

  const canAppendSplit = createMemo(() => {
    const area = tileArea();

    return area ? fitsNewColumn(router.layout(), area) : true;
  });

  const canSplit = (id: SplitId, side: SplitSide) => {
    const area = tileArea();

    return area ? fitsSplit(router.layout(), area, paneOf(id), side) : true;
  };

  /** Room for a new split where `beside` puts it. */
  const hasRoomFor = (beside: SplitPlacement | undefined) =>
    beside ? canSplit(beside.split, beside.side) : canAppendSplit();

  /** The router's hint for placing a new split. */
  const placementIntent = (beside: SplitPlacement | undefined) => ({
    direct: true,
    split: beside && { pane: paneOf(beside.split), side: beside.side },
  });

  const [splitNamesById, setSplitNamesById] = createStore<{
    [id: SplitId]: string;
  }>({});

  const contentChangeListeners = new Map<
    SplitId,
    Set<(payload: SplitEventPayload[SplitEvent.ContentChange]) => void>
  >();

  /**
   * Per-split, per-key captors. A captor returns the current value of a
   * component-owned state slice. Right before a pane leaves its current
   * entry, we invoke all captors for that split and keep the resulting blob
   * for that router entry, so returning to it restores the slices.
   */
  const entryStateCaptors = new Map<SplitId, Map<string, () => unknown>>();
  const entryStates = new Map<string, EntryState>();

  function captureEntry(id: SplitId, entry: Entry): EntryState | undefined {
    const captors = entryStateCaptors.get(id);
    if (!captors || captors.size === 0) return;

    const state: EntryState = { ...entryStates.get(entry.id) };
    for (const [key, getter] of captors) {
      try {
        state[key] = getter();
      } catch (err) {
        console.error(
          `Entry state captor for split ${id} key "${key}" threw`,
          err
        );
      }
    }
    entryStates.set(entry.id, state);

    return state;
  }

  function captureCurrentEntryState(split: SplitState): void {
    const entry = untrack(() => router.entry(paneOf(split.id)));
    if (!entry) return;

    const state = captureEntry(split.id, entry);
    if (!state) return;

    // Mirror onto SplitState.content so live reads see the captured state.
    updateSplit(split.id, (current) => ({
      ...current,
      content: { ...current.content, state },
    }));
  }

  const DEFAULT_SPLIT_CONTENT = defaultSplitContent ?? {
    type: 'component',
    id: LIST_VIEW_ID.home,
  };

  function dispatchEvent(
    type: SplitEvent,
    payload: SplitEventPayload[SplitEvent]
  ) {
    // Consumers read only the latest event. Keeping older payloads retains
    // the departed views' params and captured state for the whole document.
    setLastEvent({ type, ...payload } as SplitEventWithType);
  }

  const findSplitById = (id: SplitId) =>
    state.splits.find((s) => s.id === id) ??
    state.parked.find((s) => s.id === id);

  /** Updates a split, open or parked. */
  function updateSplit(id: SplitId, update: (split: SplitState) => SplitState) {
    const inList = (list: SplitState[]) => {
      const i = list.findIndex((x) => x.id === id);
      return i < 0 ? list : list.with(i, update(list[i]!));
    };
    batch(() => {
      setState('splits', inList);
      setState('parked', inList);
    });
  }
  const splitIndexById = (id: SplitId) =>
    state.splits.findIndex((s) => s.id === id);

  /**
   * The content a router entry shows. A fresh visit or replace delivers the
   * entry's one-shot props as `params`; history traversal does not, unless the
   * entry keeps them.
   */
  function contentOfEntry(entry: Entry, deliverParams: boolean): SplitContent {
    const routed = toContent(entry.location);
    const delivers = deliverParams || entry.keepProps === true;
    const params = delivers ? entry.props : undefined;
    const state = entryStates.get(entry.id);
    const content = {
      ...routed,
      ...(params !== undefined && { params }),
      ...(entry.keepProps && { preserveParams: true }),
      ...(state && { state }),
      entryMetadata: entry.location,
    } as SplitContent;

    return attachAliasContext(content);
  }

  function contentAt(entry: Entry): SplitContent {
    return contentOfEntry(entry, false);
  }

  const causeOf = (arrival: PaneArrival): NavigationCause => {
    if (arrival === 'back') return 'history-back';
    if (arrival === 'forward') return 'history-forward';
    if (arrival === 'replace') return 'replace';

    return 'fresh';
  };

  function newSplitState(
    id: SplitId,
    content: SplitContent,
    referredFrom: ReferredFrom | undefined
  ): SplitState {
    return {
      id,
      content,
      mount: createPinnedMount(orchestrator, content),
      referredFrom: referredFrom ?? null,
      lastNavigationSource: referredFrom ?? null,
    };
  }

  /** Shows `content`, the pane's new current entry, in `split`; a new identity remounts. */
  function reattach(
    split: SplitState,
    content: SplitContent,
    referredFrom: ReferredFrom | undefined,
    cause: NavigationCause
  ) {
    const splitIndex = splitIndexById(split.id);
    if (
      splitIndex >= 0 &&
      keyOfSplitContent(split.content) !== keyOfSplitContent(content)
    ) {
      setSplitNamesById(
        produce((map) => {
          delete map[split.id];
          return map;
        })
      );

      const payload: SplitEventPayload[SplitEvent.ContentChange] = {
        splitId: split.id,
        splitIndex,
        newContent: content,
        previousContent: split.content,
        cause,
        referredFrom,
      };

      dispatchEvent(SplitEvent.ContentChange, payload);

      const listeners = contentChangeListeners.get(split.id);
      if (listeners) {
        listeners.forEach((listener) => {
          listener(payload);
        });
      }
    }

    if (keyOfSplitContent(split.content) === keyOfSplitContent(content)) {
      // Update referredFrom if provided, even if content is the same
      if (referredFrom !== undefined) {
        return updateSplit(split.id, (current) => ({
          ...current,
          content: content,
          referredFrom,
          lastNavigationSource: referredFrom,
        }));
      }
      return updateSplit(split.id, (current) => ({
        ...current,
        content: content,
        lastNavigationSource: null,
      }));
    }

    const newMount = createPinnedMount(orchestrator, content);

    updateSplit(split.id, (current) => ({
      ...current,
      content,
      mount: newMount,
      lastNavigationSource: referredFrom ?? null,
      ...(referredFrom !== undefined && { referredFrom }),
    }));
  }

  /** How the manager reached an entry; kept on the router entry, in memory only. */
  type EntryMeta = {
    referredFrom?: ReferredFrom;
    activate?: boolean;
    entryState?: EntryState;
  };

  const metaOf = (entry: Entry) => (entry.meta ?? {}) as EntryMeta;

  function entryOptionsOf(
    content: SplitContent,
    meta: EntryMeta = {}
  ): SplitNavigateOptions {
    const entryMeta: EntryMeta = {
      ...meta,
      ...(content.state && { entryState: content.state }),
    };

    return {
      props: content.params,
      keepProps: content.preserveParams,
      meta: entryMeta,
    };
  }

  /** Splits whose next entry relabels the mount instead of remounting it. */
  const pendingAdoptions = new Set<SplitId>();

  function navigateSplit(
    id: SplitId,
    content: SplitContent,
    navigateOptions: {
      replace?: boolean;
      referredFrom?: ReferredFrom;
      allowDuplicate?: boolean;
    } = {}
  ): MaybePromise<NavigationResult> {
    const { replace, referredFrom, allowDuplicate } = navigateOptions;
    const target = { location: toLocation(content) };

    return router.navigatePane(paneOf(id), target, {
      ...entryOptionsOf(content, { referredFrom }),
      replace,
      allowDuplicate,
    });
  }

  function back(id: SplitId) {
    fireAndForget(router.navigatePane(paneOf(id), -1), 'split-layout');
  }

  /**
   * Jump a split back to the nearest earlier history entry matching
   * `predicate`, skipping the entries in between (they stay reachable with
   * `forward`). Returns whether a match was found; the split is left untouched
   * when none is.
   */
  function backTo(
    id: SplitId,
    predicate: (content: SplitContent) => boolean
  ): boolean {
    const result = router.goBackTo(paneOf(id), (entry) =>
      predicate(contentAt(entry))
    );
    if (result instanceof Promise) return true;

    return result;
  }

  function forward(id: SplitId) {
    fireAndForget(router.navigatePane(paneOf(id), 1), 'split-layout');
  }

  // One entry predicate per content predicate: the router keeps one rule per removal, not one per split.
  const entryPredicates = new WeakMap<
    (content: SplitContent) => boolean,
    (entry: Entry) => boolean
  >();

  function removeFromHistory(
    id: SplitId,
    predicate: (content: SplitContent) => boolean
  ) {
    let matches = entryPredicates.get(predicate);
    if (!matches) {
      matches = (entry: Entry) => predicate(contentAt(entry));
      entryPredicates.set(predicate, matches);
    }

    fireAndForget(router.removeEntries(paneOf(id), matches), 'split-layout');
  }

  function releaseHistoryRemoval(
    predicate: (content: SplitContent) => boolean
  ) {
    const matches = entryPredicates.get(predicate);
    if (matches) router.releaseRemoval(matches);
  }

  /**
   * Replace the content of a split with the provided content. If mergeHistory is true, the current history index will be replaced with the new content.
   */
  function replace(
    id: SplitId,
    options: {
      next: SplitContent;
      mergeHistory?: boolean;
      referredFrom?: ReferredFrom;
      allowDuplicate?: boolean;
    }
  ) {
    const { next, mergeHistory, referredFrom, allowDuplicate } = options;
    if (!findSplitById(id))
      return console.error(`Split with id ${id} not found`);

    const content = attachAliasContext(next);
    if (!canOpenContent(content, id)) {
      openWithSplit(content);
      return;
    }

    fireAndForget(
      navigateSplit(id, content, {
        replace: mergeHistory,
        referredFrom,
        allowDuplicate,
      }),
      'split-layout'
    );
  }

  /**
   * Move a split onto a new id for the block it is already showing, keeping
   * the mount. See `SplitHandle.adoptContentId` for why this exists.
   *
   * The current entry is rewritten rather than pushed, so external state can
   * replace the id instead of adding a back step to a placeholder the user can
   * never return to.
   */
  function adoptContentId(
    id: SplitId,
    type: BlockName | 'component',
    nextId: string
  ) {
    const split = findSplitById(id);
    if (!split) return;

    const current = split.content;
    if (current.type !== type || current.id === nextId) return;
    const next: SplitContent = { ...current, id: nextId, params: undefined };
    if (!canOpenContent(next, id)) {
      openWithSplit(next);
      return;
    }

    pendingAdoptions.add(id);
    const result = router.rewriteCurrent(paneOf(id), {
      location: toLocation(next),
    });
    afterNavigation(result, () => pendingAdoptions.delete(id));
  }

  /** Relabels the mount for an adopted id: the same surface, nothing unmounts. */
  function adoptMount(split: SplitState, next: SplitContent) {
    const current = split.content;

    batch(() => {
      updateSplit(split.id, (previous) => ({
        ...previous,
        content: next,
        mount:
          previous.mount.kind === 'block'
            ? { ...previous.mount, id: next.id }
            : previous.mount,
      }));
      if (current.type !== 'component') {
        orchestrator.rekeyBlockInstance(
          resolveBlockAlias(current.type),
          current.id,
          next.id
        );
      }
    });
  }

  function updateCurrentEntry(
    id: SplitId,
    updater: (current: SplitContent) => SplitContent
  ): void {
    const split = findSplitById(id);
    if (!split) return;

    const current = split.content;
    const next = updater(current);
    const sameIdentity = keyOfSplitContent(current) === keyOfSplitContent(next);
    if (next === current || !sameIdentity) return;

    const entry = untrack(() => router.entry(paneOf(id)));
    if (entry && next.state) entryStates.set(entry.id, next.state);

    fireAndForget(
      router.rewriteCurrent(paneOf(id), { location: toLocation(next) }),
      'split-layout'
    );
  }

  function reset(id: SplitId, options?: { replace?: boolean }) {
    if (!findSplitById(id))
      return console.error(`Split with id ${id} not found`);

    fireAndForget(
      navigateSplit(id, DEFAULT_SPLIT_CONTENT, options),
      'split-layout'
    );
  }

  /** Mirrors a pane's new current entry onto its split, creating the split when the pane is new. */
  function applyEntry(id: SplitId, entry: Entry, arrival: PaneArrival) {
    viewState.observe(entry);
    const deliversParams = arrival === 'fresh' || arrival === 'replace';
    const meta = metaOf(entry);
    if (meta.entryState && !entryStates.has(entry.id)) {
      entryStates.set(entry.id, meta.entryState);
    }
    const content = contentOfEntry(entry, deliversParams);
    const referredFrom = deliversParams ? meta.referredFrom : undefined;
    const split = findSplitById(id);

    if (!split) {
      addSplit(id, content, referredFrom, meta.activate ?? true);
      return;
    }

    if (pendingAdoptions.has(id)) {
      pendingAdoptions.delete(id);
      adoptMount(split, content);
      return;
    }

    reattach(split, content, referredFrom, causeOf(arrival));
  }

  function addSplit(
    id: SplitId,
    content: SplitContent,
    referredFrom: ReferredFrom | undefined,
    activate: boolean
  ) {
    const split = newSplitState(id, content, referredFrom);

    batch(() => {
      setState('splits', (splits) => [...splits, split]);
      if (activate) activateSplit(id);
      dispatchEvent(SplitEvent.Insert, {
        splitId: id,
        activate,
        initial: content,
      });
    });
  }

  /** Forgets a split whose pane the router removed. */
  function dropSplit(id: SplitId) {
    const index = splitIndexById(id);
    // A discarded parked split is not open, but its state and captors go too.
    const parked = state.parked.some((split) => split.id === id);
    if (index < 0 && !parked) return;

    contentChangeListeners.delete(id);
    entryStateCaptors.delete(id);

    batch(() => {
      setSplitNamesById(
        produce((map) => {
          delete map[id];
          return map;
        })
      );
      setState('splits', (splits) => splits.filter((s) => s.id !== id));
      setState('parked', (splits) => splits.filter((s) => s.id !== id));
      const front = state.splits.at(-1);
      if (stacked() && state.activeSplitId === id && front) {
        lastActivatedAt = performance.now();
        setState('activeSplitId', front.id);
        viewState.activate(front.id);
      }
      if (index >= 0) {
        dispatchEvent(SplitEvent.Remove, { splitId: id, splitIndex: index });
      }
    });
  }

  /**
   * Puts the open splits in the router's pane order; splits of retained panes
   * the router no longer shows move to `parked`, keeping their state.
   */
  function orderSplits(ids: readonly SplitId[]) {
    const all = [...state.splits, ...state.parked];
    const byId = new Map(all.map((split) => [split.id, split]));
    const ordered = ids.flatMap((id) => byId.get(id) ?? []);
    const inOrder =
      ordered.length === state.splits.length &&
      ordered.every((split, index) => split === state.splits[index]);
    if (inOrder) return;

    const open = new Set(ids);
    batch(() => {
      setState('splits', ordered);
      setState(
        'parked',
        all.filter((split) => !open.has(split.id))
      );
    });
  }

  function activateSplit(id: SplitId) {
    if (stacked() && !isFront(id)) {
      bringToFront(id);
      return;
    }

    setActiveSplit(id);
  }

  function setActiveSplit(id: SplitId) {
    const current = state.activeSplitId;
    if (current !== id) {
      lastActivatedAt = performance.now();
      setState('lastActiveSplitId', current);
    }
    if (state.spotlightId && state.spotlightId !== id) {
      setState('spotlightId', undefined);
    }
    setState('activeSplitId', id);
    viewState.activate(id);
  }

  /**
   * Stacked panes bring a pane behind the front forward; the panes that were in
   * front of it stay, behind it. The router applies the move later while it is
   * busy, and the splits follow its order only when their computations run, so
   * neither has happened yet inside an effect, a batch, or a router commit: the
   * split is activated without waiting. The move targets the end of the panes
   * as they are when it applies, which the router clamps to the front.
   */
  function bringToFront(id: SplitId) {
    if (splitIndexById(id) < 0) return;

    router.move(paneOf(id), Number.MAX_SAFE_INTEGER);
    setActiveSplit(id);
  }

  function spotlightSplit(id: SplitId) {
    if (state.splits.length <= 1) {
      return;
    }
    const split = findSplitById(id);
    if (!split) {
      console.error(`Split with id ${id} not found`);
      return;
    }
    setState('spotlightId', id);
    activateSplit(id);
  }
  function unSpotlightSplit() {
    setState('spotlightId', undefined);
  }

  function toggleSpotlightSplit(id: SplitId, force?: boolean) {
    if (force !== undefined) {
      if (force === true) {
        spotlightSplit(id);
      } else {
        if (state.spotlightId === id) {
          unSpotlightSplit();
        }
      }
      return;
    }
    if (state.spotlightId === id) {
      unSpotlightSplit();
    } else {
      spotlightSplit(id);
    }
  }

  const getSplit = (id: SplitId): SplitHandle | undefined => {
    const s = () => findSplitById(id);
    const currentSplit = s();
    if (!currentSplit) return;
    // s() can return undefined if this split is removed from state.splits before
    // all reactive consumers have stopped reading it. lastKnownContent prevents
    // this error and ensures consumers see the most recent content, not the initial one.
    let lastKnownContent: SplitContent = currentSplit.content;
    const content = () => {
      const current = s()?.content;
      if (current !== undefined) lastKnownContent = current;
      return lastKnownContent;
    };

    return {
      id: currentSplit.id,
      content,
      activate: () => activateSplit(currentSplit.id),
      canGoBack: () => router.canGo(paneOf(currentSplit.id), -1),
      canGoForward: () => router.canGo(paneOf(currentSplit.id), 1),
      goBack: () => back(currentSplit.id),
      goBackTo: (predicate: (content: SplitContent) => boolean) =>
        backTo(currentSplit.id, predicate),
      reset: (options) => reset(currentSplit.id, options),
      goForward: () => forward(currentSplit.id),
      replace: ({ next, mergeHistory = false, referredFrom, allowDuplicate }) =>
        replace(currentSplit.id, {
          next,
          mergeHistory,
          referredFrom,
          allowDuplicate,
        }),
      adoptContentId: ({ type, nextId }) =>
        adoptContentId(currentSplit.id, type, nextId),
      removeFromHistory: (predicate: (content: SplitContent) => boolean) => {
        removeFromHistory(currentSplit.id, predicate);
      },
      previousContent: () => {
        const snapshot = router.history(paneOf(currentSplit.id));
        if (!snapshot || snapshot.index <= 0) return null;

        const previous = snapshot.entries[snapshot.index - 1];
        return previous ? contentAt(previous) : null;
      },
      history: () => {
        const snapshot = router.history(paneOf(currentSplit.id));
        if (!snapshot) return [];

        return snapshot.entries.slice(0, snapshot.index + 1).map(contentAt);
      },
      close: () => {
        fireAndForget(router.close(paneOf(currentSplit.id)), 'split-layout');
      },
      isFirst: () => state.splits.at(0)?.id === id,
      isLast: () => state.splits.at(-1)?.id === id,
      isActive: () => currentSplit.id === state.activeSplitId,
      isSpotLight: () => state.spotlightId === currentSplit.id,
      isPopover: () => state.popovers.has(currentSplit.id),
      toggleSpotlight: (force?: boolean) => {
        toggleSpotlightSplit(currentSplit.id, force);
      },
      displayName: () => splitNamesById[currentSplit.id] ?? '',
      setDisplayName: (name: string) =>
        setSplitNamesById(currentSplit.id, name),
      registerContentChangeListener: (
        cb: (payload: SplitEventPayload[SplitEvent.ContentChange]) => void
      ) => {
        if (!contentChangeListeners.has(currentSplit.id)) {
          contentChangeListeners.set(currentSplit.id, new Set());
        }
        contentChangeListeners.get(currentSplit.id)!.add(cb);
      },
      unregisterContentChangeListener: (
        cb: (payload: SplitEventPayload[SplitEvent.ContentChange]) => void
      ) => {
        const listeners = contentChangeListeners.get(currentSplit.id);
        if (listeners) {
          listeners.delete(cb);
          if (listeners.size === 0) {
            contentChangeListeners.delete(currentSplit.id);
          }
        }
      },
      meta: () => {
        const mount = findSplitById(currentSplit.id)?.mount;
        return mount?.kind === 'component' ? mount.meta : undefined;
      },
      get updateMeta() {
        // Untracked so a render effect that writes layout does not re-run when
        // the split's mount changes and stamp the previous view onto the next.
        const mount = untrack(() => findSplitById(currentSplit.id)?.mount);
        return mount?.kind === 'component' ? mount.updateMeta : undefined;
      },
      referredFrom: () => s()?.referredFrom ?? null,
      lastNavigationSource: () => s()?.lastNavigationSource ?? null,
      // Read from the router, not mirrored onto the split: a pane's new view
      // mounts before `applyEntry` mirrors the entry, and must already see
      // how it was reached (Back restores where the reader left).
      lastNavigationCause: () =>
        causeOf(router.arrival(paneOf(currentSplit.id))),
      registerEntryStateCaptor: (key: string, getter: () => unknown) => {
        let perSplit = entryStateCaptors.get(currentSplit.id);
        if (!perSplit) {
          perSplit = new Map();
          entryStateCaptors.set(currentSplit.id, perSplit);
        }
        perSplit.set(key, getter);
        return () => {
          const map = entryStateCaptors.get(currentSplit.id);
          if (!map) return;
          if (map.get(key) === getter) map.delete(key);
          if (map.size === 0) entryStateCaptors.delete(currentSplit.id);
        };
      },
      captureEntryState: () => {
        const live = s();
        if (!live) return;
        captureCurrentEntryState(live);
      },
      currentEntryState: () => {
        const entry = router.entry(paneOf(currentSplit.id));
        if (!entry) return;
        // The outlet can mount before applyEntry mirrors the router entry.
        return entryStates.get(entry.id) ?? metaOf(entry).entryState;
      },
      updateCurrentEntry: (updater) =>
        updateCurrentEntry(currentSplit.id, updater),
    };
  };

  /** Opens `content` in a new pane where the policy places it, at the end by default. */
  function openPane(
    content: SplitContent,
    openOptions: {
      beside?: SplitPlacement;
      referredFrom?: ReferredFrom;
      activate?: boolean;
      allowDuplicate?: boolean;
    }
  ): MaybePromise<NavigationResult> {
    const { beside, referredFrom, activate, allowDuplicate } = openOptions;
    const active = state.activeSplitId;
    const source = active ? paneOf(active) : undefined;

    return router.open(
      { location: toLocation(content) },
      { newPane: true, source, intent: placementIntent(beside) },
      {
        ...entryOptionsOf(content, { referredFrom, activate }),
        allowDuplicate,
      }
    );
  }

  function createNewSplit(
    options: CreateNewSplitOptions
  ): SplitHandle | undefined {
    const { content, activate, referredFrom, beside, allowDuplicate } = options;
    const initialContent = attachAliasContext(content ?? DEFAULT_SPLIT_CONTENT);

    // Direct split creation permits duplicate shells, but never duplicate entities.
    const existing = findOpenView(initialContent);
    if (existing && existing.content.type !== 'component') {
      if (activate) bringForward(existing);
      return existing.topLevelSplit;
    }

    const existingSplits = new Set(state.splits.map((split) => split.id));
    const result = openPane(initialContent, {
      beside,
      referredFrom,
      activate: activate ?? false,
      allowDuplicate,
    });
    // The router hands content another pane already shows (a hosted detail
    // that findOpenView can't see) to that pane instead of a new one; bring
    // it up as the open asked, as a replace does.
    if (activate) {
      afterNavigation(result, (outcome) => {
        if (outcome.status !== 'committed') return;
        const split = splitOf(outcome.pane);
        if (existingSplits.has(split)) activateSplit(split);
      });
    }
    if (result instanceof Promise) return;
    if (result.status !== 'committed') return;

    return getSplit(splitOf(result.pane));
  }

  /** Removes a split; the last one shows the default content instead. */
  function removeSplit(id: SplitId, createNewOnEmpty: boolean = true) {
    if (!findSplitById(id)) return;

    const isLast = state.splits.length <= 1;
    if (isLast) {
      if (createNewOnEmpty)
        fireAndForget(navigateSplit(id, DEFAULT_SPLIT_CONTENT), 'split-layout');
      return;
    }

    fireAndForget(router.remove(paneOf(id)), 'split-layout');
  }

  function canSwapSplit(id: SplitId, direction: 'left' | 'right') {
    const index = splitIndexById(id);
    const target = index + (direction === 'left' ? -1 : 1);
    return index >= 0 && target >= 0 && target < state.splits.length;
  }

  function swapSplit(id: SplitId, direction: 'left' | 'right') {
    if (!canSwapSplit(id, direction)) return;
    const index = splitIndexById(id);
    const targetIndex = index + (direction === 'left' ? -1 : 1);
    // The tiles keep their sizes; the two splits trade places.
    router.move(paneOf(id), targetIndex);
  }

  function adjacentSplit(id: SplitId, direction: SplitDirection) {
    const layout = router.layout();
    if (!layout) return;

    const previous = state.lastActiveSplitId;
    const pane = adjacentPane(
      layout,
      paneOf(id),
      direction,
      previous && paneOf(previous)
    );

    return pane && splitOf(pane);
  }

  function hasSplit(type: SplitContentType, id: string): boolean {
    return !!state.splits.find(
      (s) => s.content.type === type && s.content.id === id
    );
  }

  function getSplitByContent(
    type: SplitContentType,
    id: string
  ): SplitHandle | undefined {
    const instance = contentInstances.find(
      contentIdentity(contentReference(type, id))
    );
    const match = state.splits.find(
      (s) =>
        s.id === instance?.owner ||
        (s.content.type === type && s.content.id === id)
    );
    if (!match) return;
    return getSplit(match.id);
  }

  // The router owns each pane's history; splits mirror what its panes show.
  // Parked panes keep their splits, so their views can stay mounted.
  const paneSplits = mapArray(router.retainedPanes, (pane) => {
    const id = splitOf(pane);
    let entryIds = new Set<string>();

    createComputed(() => {
      const retained = new Set(
        router.history(pane)?.entries.map((entry) => entry.id)
      );
      for (const entryId of entryIds) {
        if (!retained.has(entryId)) {
          entryStates.delete(entryId);
          viewState.forget(entryId);
        }
      }
      entryIds = retained;
    });

    createComputed(() => {
      const entry = router.entry(pane);
      const arrival = router.arrival(pane);
      if (!entry) return;

      untrack(() => applyEntry(id, entry, arrival));
    });

    const unregisterGuard = router.registerGuard(
      pane,
      ENTRY_STATE_GUARD_DEPTH,
      ({ from }) => {
        captureEntry(id, from);
        return true;
      }
    );

    onCleanup(() => {
      unregisterGuard();
      for (const entryId of entryIds) {
        entryStates.delete(entryId);
        viewState.forget(entryId);
      }
      untrack(() => dropSplit(id));
    });

    return id;
  });

  createComputed(() => {
    paneSplits();
    const open = router.panes().map(splitOf);
    untrack(() => orderSplits(open));
  });

  trackNavigationLifecycle(router, () => entryStates.size);

  const tabTitle = () => {
    if (state.activeSplitId === undefined) return undefined;
    return splitNamesById[state.activeSplitId] || undefined;
  };

  // Popover split functions
  function createPopoverSplit(
    options: PopoverSplitOptions
  ): PopoverSplitHandle | undefined {
    if (!canOpenContent(options.content)) {
      openWithSplit(options.content);
      return;
    }
    const id = `popover-${Date.now()}-${Math.random().toString(36).substr(2, 9)}`;

    // Acquire focus lock BEFORE any state updates to capture the correct element
    const focusLock = useFocusLock(`popover-${id}`);
    focusLock.acquire();

    const mount = createPinnedMount(orchestrator, options.content);
    let closed = false;

    const close = () => {
      if (closed) return;
      closed = true;

      // Release focus lock to return focus to previously focused element
      focusLock.release(true, options.returnFocus);

      setState('popovers', (prev) => {
        const newMap = new Map(prev);
        const popover = newMap.get(id);
        if (popover) {
          newMap.set(id, { ...popover, isOpen: false });
          // Schedule cleanup after a brief delay to allow for animations
          setTimeout(() => {
            setState('popovers', (prev) => {
              const cleanupMap = new Map(prev);
              cleanupMap.delete(id);
              return cleanupMap;
            });
          }, 300);
        }
        return newMap;
      });
    };

    const handle: PopoverSplitHandle = {
      id,
      close: () => {
        if (closed) return;
        if (options.onClose) {
          options.onClose(close);
          return;
        }
        close();
      },
      isOpen: () => {
        const popover = state.popovers.get(id);
        return popover?.isOpen ?? false;
      },
      content: () => options.content,
    };

    const popoverData = {
      id,
      content: options.content,
      mount,
      isOpen: true,
      options,
      handle, // Store the handle so getActivePopovers can return it
    };

    setState('popovers', (prev) => {
      const newMap = new Map(prev);
      newMap.set(id, popoverData);
      return newMap;
    });

    return handle;
  }

  function getActivePopovers(): PopoverSplitHandle[] {
    return Array.from(state.popovers.values())
      .filter((popover) => popover.isOpen)
      .map((popover) => popover.handle);
  }

  function closeAllPopovers(): void {
    const popovers = Array.from(state.popovers.values());
    for (const popover of popovers) {
      popover.handle.close();
    }
  }

  /** Route-owned search and state pass through the router and its content claims. */
  function openThroughRouter(
    content: SplitContent,
    options: OpenWithSplitOptions
  ) {
    const firstVisible = getVisibleSplits()[0];
    const source =
      options.handle ??
      activeSplit() ??
      (firstVisible ? getSplit(firstVisible.id) : undefined);
    const target = { location: toLocation(content) };
    const navigateOptions = {
      ...entryOptionsOf(content, {
        referredFrom: options.referredFrom ?? null,
      }),
      replace: options.mergeHistory,
      search: options.search,
      allowDuplicate: options.allowDuplicate,
      ...(options.routeState !== undefined && { state: options.routeState }),
    };
    const wantsNewPane = stacked()
      ? !options.mergeHistory
      : options.preferNewSplit === true && hasRoomFor(options.beside);

    const result =
      !source || wantsNewPane
        ? router.open(
            target,
            {
              newPane: true,
              source: source && paneOf(source.id),
              intent: placementIntent(options.beside),
            },
            navigateOptions
          )
        : router.navigatePane(paneOf(source.id), target, navigateOptions);

    afterNavigation(result, (outcome) => {
      const applied = outcome.status !== 'cancelled';
      if (applied) options.onApplied?.();
      if (
        options.focusShownPane &&
        outcome.status === 'activated' &&
        options.activate !== false &&
        !isTouchDevice()
      )
        returnFocusAfterOpen();
    });
  }

  /** Resolve a retained entry before the destination mounts, never by redirecting after mount. */
  function resumeView(
    content: SplitContent,
    targetPane?: PaneId
  ): { content: SplitContent; routeState: unknown } | undefined {
    const span = Telemetry.span('navigation.view.resume');
    span.setAttr('view.id', content.id);
    try {
      const snapshot =
        content.type === 'component'
          ? viewState.get(viewRestorationKey(content.id, toLocation(content)))
          : undefined;
      span.setAttr('view.restored', false);
      if (!snapshot) return;
      const restored = toContent(snapshot.location);
      if (restored.type !== 'component') return;
      // Restoring a detail must not redirect a desktop app switch to another
      // pane. Keep the requested list when that detail is already open there.
      const claim = claimOf(router.routes, snapshot.location.route);
      if (targetPane && claim && router.claims.holderOf(claim, targetPane)) {
        span.setAttr('view.restore_skipped', 'open_elsewhere');
        return;
      }
      span.setAttr('view.restored', true);
      return {
        content: {
          ...restored,
          params: snapshot.params,
          preserveParams: snapshot.preserveParams,
          state: snapshot.entryState,
          entryMetadata: snapshot.location,
        },
        routeState: snapshot.routeState,
      };
    } finally {
      span.end();
    }
  }

  /** A Shift-click that also held Option opens below the split it came from. */
  function withClickedSide(open: OpenWithSplitOptions): OpenWithSplitOptions {
    if (stacked() || !open.preferNewSplit || open.beside) return open;
    if (!options.consumeSplitBelowIntent?.()) return open;

    const source = open.handle ?? activeSplit();
    if (!source) return open;

    return { ...open, beside: { split: source.id, side: 'below' } };
  }

  /** A shell duplicates under `duplicateWhenRoom` only where a new split fits. */
  function withDuplicateWhenRoom(
    open: OpenWithSplitOptions
  ): OpenWithSplitOptions {
    if (!open.duplicateWhenRoom || !open.preferNewSplit) return open;
    return hasRoomFor(open.beside) ? { ...open, allowDuplicate: true } : open;
  }

  /**
   * Cmd+click and "Open in new tab" open `content` as a new desktop tab here,
   * before reuse and the current split's leave guards: the current tab is
   * not navigated, and a tab may show what this one already has open.
   */
  function openAsNewTab(
    content: SplitContent,
    options: OpenWithSplitOptions
  ): boolean {
    const tabManager = globalTabManager();
    if (!tabManager) return false;
    const intent = consumeOpenInNewTabIntent();
    if (!intent) return false;

    const { props, keepProps, meta } = entryOptionsOf(content, {
      referredFrom: options.referredFrom ?? null,
    });
    const entry: Entry = {
      id: `entry_${crypto.randomUUID()}`,
      location: toLocation(content),
      ...(props !== undefined && { props }),
      ...(keepProps && { keepProps }),
      ...(meta && { meta }),
    };
    tabManager.openEntryInNewTab(entry, intent);
    return true;
  }

  function openWithSplit(
    content: SplitContent,
    requested: OpenWithSplitOptions = {}
  ): OpenSplitResult {
    let options = withDuplicateWhenRoom(withClickedSide(requested));
    const sourceOwner = options.handle?.id;
    if (options.resume && !options.preferNewSplit) {
      const source = options.handle ?? activeSplit();
      const restored = resumeView(
        content,
        !stacked() && source ? paneOf(source.id) : undefined
      );
      if (restored) {
        content = restored.content;
        options = {
          ...options,
          search: options.search ?? {},
          allowDuplicate: false,
          routeState: options.routeState ?? restored.routeState,
        };
      }
    }
    if (options.search || options.routeState !== undefined) {
      openThroughRouter(content, options);
      return { status: 'navigating', sourceOwner };
    }
    if (openAsNewTab(content, options)) {
      return { status: 'navigating', sourceOwner };
    }
    const existing = findOpenView(content);

    if (options.reopen === 'latest') {
      // Fire-and-forget so it covers every open path (fresh mount or
      // duplicate activation). The block-handle proxy waits for the block
      // and method to register before invoking.
      void orchestrator
        .getBlockHandle(content.id)
        .then((handle) => handle?.goToLatest())
        .catch((e) => console.error('openWithSplit: goToLatest failed', e));
    }

    // Entity views are always reused; only shell components may be duplicated.
    const canDuplicateShell =
      options.allowDuplicate && existing?.content.type === 'component';

    if (existing && !canDuplicateShell) {
      const existingSplit = existing.topLevelSplit;
      // Preserve per-entry state when the owning split replaces its current entry.
      if (
        existingSplit &&
        options.mergeHistory &&
        options.handle?.id === existingSplit.id
      ) {
        existingSplit.captureEntryState();
        const currentState = existingSplit.currentEntryState();
        const nextContent =
          currentState || content.state
            ? {
                ...content,
                state: { ...currentState, ...content.state },
              }
            : content;
        existingSplit.replace({
          next: nextContent,
          referredFrom: options.referredFrom ?? null,
          mergeHistory: true,
        });
      }

      if (options.activate !== false) bringForward(existing);
      return {
        status: 'reused',
        owner: existing.owner,
        split: existingSplit,
        sourceOwner,
      };
    }

    let splitHandle = options.handle;

    if (!splitHandle) {
      splitHandle = state.activeSplitId
        ? getSplit(state.activeSplitId)
        : undefined;
    }

    const shouldReplaceWhenFull =
      options.replaceWhenFull !== false && !hasRoomFor(options.beside);

    const shouldReplace = stacked()
      ? options.mergeHistory === true
      : !options.preferNewSplit || shouldReplaceWhenFull;

    if (splitHandle && shouldReplace) {
      // Activate before replacing: a visit the router yields to another pane
      // that already claims the content brings that pane up, and activating
      // afterwards would take it back.
      if (options.activate !== false) {
        splitHandle.activate();
      }

      splitHandle.replace({
        next: content,
        referredFrom: options.referredFrom ?? null,
        mergeHistory: options.mergeHistory,
        allowDuplicate:
          options.allowDuplicate &&
          options.handle !== undefined &&
          claimsItsShell(content),
      });

      return { status: 'opened', split: splitHandle, sourceOwner };
    } else {
      const split = createNewSplit({
        content,
        activate: options.activate ?? true,
        referredFrom: options.referredFrom ?? null,
        allowDuplicate: options.allowDuplicate,
        beside: options.beside,
      });
      return split
        ? { status: 'opened', split, sourceOwner }
        : { status: 'unavailable', sourceOwner };
    }
  }

  /** Shows `content` as the only split, in one navigation; a split already showing it stays. */
  function replaceAllSplits(
    content: SplitContent,
    options: ReplaceAllSplitsOptions = {}
  ): SplitHandle | undefined {
    if (options.resume) {
      const restored = resumeView(content);
      if (restored) {
        content = restored.content;
        options = {
          ...options,
          routeState: options.routeState ?? restored.routeState,
        };
      }
    }
    if (
      !canOpenContent(content, getSplitByContent(content.type, content.id)?.id)
    ) {
      openWithSplit(content);
      return;
    }

    const result = router.navigate(
      { location: toLocation(content) },
      {
        ...entryOptionsOf(content, {
          referredFrom: options.referredFrom ?? null,
          activate: true,
        }),
        ...(options.routeState !== undefined && { state: options.routeState }),
      }
    );
    const showAlone = (outcome: NavigationResult) => {
      if (outcome.status !== 'committed') return;

      activateSplit(splitOf(outcome.pane));
      unSpotlightSplit();
    };

    if (result instanceof Promise) {
      fireAndForget(settleNavigation(result, showAlone), 'split-layout');
      return;
    }

    showAlone(result);
    if (result.status !== 'committed') return;

    return getSplit(splitOf(result.pane));
  }

  const activeSplit = () => {
    const id = state.activeSplitId;
    return id ? getSplit(id) : undefined;
  };

  const getVisibleSplits = () => state.splits.filter(onScreen);

  return {
    viewState,
    listReturns,
    splits: () => state.splits,
    /** A split's state, whether open or parked. */
    splitState: findSplitById,
    findOpenView,
    paneShowing,
    registerOpenViews: contentInstances.register,
    activeSplitId: () => state.activeSplitId,
    activeSplit,
    lastActiveSplitId: () => state.lastActiveSplitId,
    events: lastEvent,
    replaceAllSplits,
    getSplit,
    openWithSplit,
    preloadContent: (content) => {
      try {
        fireAndForget(router.preload(toLocation(content)), 'split-layout');
      } catch {
        // Speculative: the navigation itself reports content it can't route.
      }
    },
    removeSplit,
    releaseHistoryRemoval,
    settled: () => router.settled(),
    swapSplit,
    canSwapSplit,
    adjacentSplit,
    createNewSplit,
    activateSplit,
    lastActivatedAt: () => lastActivatedAt,
    hasSplit,
    getSplitByContent,
    spotlightSplit,
    unSpotlightSplit,
    toggleSpotlightSplit,
    tabTitle,
    returnFocus: () => dispatchEvent(SplitEvent.ReturnFocus, undefined),
    setTileArea,
    getOrchestrator: () => orchestrator,
    createPopoverSplit,
    getActivePopovers,
    closeAllPopovers,
    popovers: () => state.popovers,
    canAppendSplit,
    canSplit,
    resetSizes: router.resetLayoutSizes,
    getVisibleSplits,
    getVisibleSplitCount: () => getVisibleSplits().length,
    contentNavigationReady: router.ready,
    contentNavigationVersion: () => (router.ready() ? 1 : 0),
  };
}
