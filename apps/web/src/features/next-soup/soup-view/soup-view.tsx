import { ListFindBar } from '@app/components/list/find/ListFindBar';
import { listFindEnabled } from '@app/components/list/find/use-list-find-hotkeys';
import { StickyVirtualizer } from '@app/components/list/StickyVirtualizer';
import { ListHeaderSearch } from '@app/components/view-shell/ListHeader';
import { SearchTipsButton } from '@app/components/view-shell/search-tips';
import {
  LIST_VIEW_DOCS_URL,
  SEARCH_OPERATORS_DOCS_URL,
} from '@app/constants/docs-links';
import { isListViewID, type ListView } from '@app/constants/list-views';
import { MobileAgentComposer } from '@app/features/agents-view/mobile-agent-composer';
import {
  makeMarkDoneAction,
  resolveEntityActionViewContext,
  useEntityActionHotkeys,
} from '@app/features/next-soup/actions';
import { rootsOfRepeatedNames } from '@app/features/next-soup/core/repeated-name-roots';
import type { SearchOperatorBinding } from '@app/features/next-soup/core/search-operators';
import type {
  GroupHeaderProps,
  SoupRow,
} from '@app/features/next-soup/create-soup-state';
import type { Query } from '@app/features/next-soup/filters/filter-store';
import type { SetPredicatesInput } from '@app/features/next-soup/filters/filter-store/predicates-store';
import { VIEW_TAB_PRESETS } from '@app/features/next-soup/sidebar/soup-filter-presets';
import { useSoup } from '@app/features/next-soup/soup-context';
import { DateGroupHeader } from '@app/features/next-soup/soup-view/date-group-header';
import {
  EmptyState,
  shouldShowLoadError,
} from '@app/features/next-soup/soup-view/empty-states';
import { InboxSelector } from '@app/features/next-soup/soup-view/filters-bar/inbox-selector';
import { SoupFiltersBar } from '@app/features/next-soup/soup-view/filters-bar/soup-filters-bar';
import { SoupViewContextGroup } from '@app/features/next-soup/soup-view/filters-bar/soup-view-context-group';
import { SoupViewContextSort } from '@app/features/next-soup/soup-view/filters-bar/soup-view-context-sort';
import { SoupSearchbar } from '@app/features/next-soup/soup-view/filters-bar/soup-view-search-bar';
import { UnifiedFilterDropdown } from '@app/features/next-soup/soup-view/filters-bar/unified-filter-dropdown';
import { useFilterRefinements } from '@app/features/next-soup/soup-view/filters-bar/use-filter-refinements';
import { SoupSectionHeader } from '@app/features/next-soup/soup-view/section-header';
import { SoupRowMetadataProvider } from '@app/features/next-soup/soup-view/soup-row-metadata-provider';
import { useSoupView } from '@app/features/next-soup/soup-view/soup-view-context';
import { SoupViewCreateButton } from '@app/features/next-soup/soup-view/soup-view-create-button';
import { SoupViewFileDropzone } from '@app/features/next-soup/soup-view/soup-view-file-dropzone';
import {
  CollapsedSoupViewTabs,
  MobileSoupViewTabs,
  SoupViewTabs,
} from '@app/features/next-soup/soup-view/soup-view-tabs';
import { useIsHomeView } from '@app/features/next-soup/soup-view/use-is-home-view';
import { InboxListEntity } from '@app/features/next-soup/soup-view/views/inbox/InboxListEntity';
import { TaskListEntity } from '@app/features/next-soup/soup-view/views/tasks/TaskListEntity';
import { ResponsiveTaskListHeader } from '@app/features/next-soup/soup-view/views/tasks/TaskListHeader';
import { TaskGroupHeader } from '@app/features/next-soup/soup-view/views/tasks/task-group-header';
import {
  markChannelNotificationsSeenOnOpen,
  openEntityInNewTab,
  openEntityInSplitFromUnifiedList,
  restoreSoupFocus,
} from '@app/features/next-soup/utils';
import {
  MaybeSoupEntityActionDrawerManager,
  SoupEntityContextMenu,
} from '@app/features/soup';
import { DEBUG_SETTING_KEYS, useDebugSetting } from '@app/lib/debugSettings';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { usePreference } from '@app/preferences/use-preference';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { PullToRefresh } from '@components/app/mobile/PullToRefresh';
import { holdRowPress } from '@components/app/mobile/rowPress';
import { SwipableRowProvider } from '@components/app/mobile/SwipableRow';
import { CollapsibleHeaderItem } from '@components/app/split-layout/components/CollapsibleItem';
import {
  SplitHeaderLeft,
  SplitHeaderRight,
} from '@components/app/split-layout/components/SplitHeader';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { CustomScrollbar } from '@core/component/CustomScrollbar';
import { LoadErrorPanel } from '@core/component/EntityLoadGate';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { ENABLE_UNIFIED_LIST_AI_INPUT } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import {
  soupListContainerAttribute,
  soupListContainerSelector,
} from '@core/dom-selectors';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { DateValue } from '@core/util/date';
import { fireAndForget } from '@core/util/fireAndForget';
import { openExternalUrl } from '@core/util/url';
import { useIsKeyPressActive } from '@core/util/useIsKeyPressActive';
import {
  type EntityData,
  isNonMemberChannelEntity,
  ListEntity,
  ListLayoutProvider,
  type NarrowLayoutVariant,
  type ProjectEntity,
  RootLocationProvider,
  type SearchLocation,
} from '@entity';
import type { SoupRowFamily } from '@entity/composed/list-entity/row-geometry';
import ChevronRightIcon from '@icon/system/regular/caret-right.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import InfoIcon from '@icon/system/regular/info.svg';
import { Telemetry } from '@macro-inc/observability';
import { markRowNotificationsSeenOnOpen } from '@notifications/mark-row-seen';
import { createElementSize } from '@solid-primitives/resize-observer';
import { debounce } from '@solid-primitives/scheduled';
import { Button, cn, Layer, Spinner } from '@ui';
import { tourTarget } from '@ui/components/Tour';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  createRenderEffect,
  createSignal,
  type JSX,
  Match,
  on,
  onCleanup,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import type { VirtualizerHandle } from 'virtua/solid';
import type { CacheSnapshot } from 'virtua/unstable_core';
import { makeMarkNotDoneAction } from '../actions/make-mark-not-done-action';
import { SOUP_TOUR } from '../tour';
import { createFirstRowFocus } from './first-row-focus';
import { SearchAskAiButton } from './search-ask-ai-button';
import { SearchFurther } from './search-further';
import { SearchMoreChats } from './search-more-chats';
import { searchViewTips } from './search-tips';
import { SoupEntitySelectionToolbar } from './soup-entity-selection-toolbar';
import { SoupGroupContinuation } from './soup-group-continuation';
import { SoupListSkeleton } from './soup-list-skeleton';
import { createSoupViewFind, soupRowFindKey } from './soup-view-find';
import { useSoupNavigationHotkeys } from './use-soup-navigation-hotkeys';
import {
  createKeyboardReturn,
  useSoupViewHotkeys,
} from './use-soup-view-hotkeys';

export const DefaultGroupHeader = (
  props: GroupHeaderProps & { highlighted?: boolean; icon?: JSX.Element }
) => {
  return (
    <SoupSectionHeader
      onClick={() => props.group.toggle()}
      highlighted={props.highlighted}
    >
      <Layer depth={3}>
        <div class="flex items-center justify-center size-4.5 rounded-xs group-hover/header:bg-ink/5">
          <ChevronRightIcon
            class={cn('size-2.5', {
              'rotate-90': props.group.isExpanded(),
            })}
          />
        </div>
      </Layer>

      {props.icon}
      <span class="truncate">{props.group.label}</span>
      <span
        class={cn(
          'shrink-0 tabular-nums text-xs font-medium',
          'px-1.5 py-px rounded-full bg-ink/10 text-ink-extra-muted'
        )}
      >
        {props.group.count}
      </span>
    </SoupSectionHeader>
  );
};

/**
 * Thin indeterminate progress bar shown at the top of the mobile soup list
 * while a new tab's query loads. Switching tabs keeps the previous tab's rows
 * on screen (placeholder data), so without this the user gets no feedback that
 * the new soup query is still in flight.
 */
const MobileTabLoadingBar = () => (
  <div class="pointer-events-none absolute inset-x-0 top-(--safe-top) z-10 h-0.5 overflow-hidden bg-accent/10">
    <div class="h-full w-2/5 rounded-full bg-accent animate-indeterminate-bar" />
  </div>
);

const SOUP_LIST_STATE_ENTRY_KEY = 'soup.listState';

const reportSoupViewError = (error: unknown) =>
  Telemetry.error(error, { surface: 'soup-view' });

/** The row components a soup view can render. */
type SoupRowComponent =
  | typeof ListEntity
  | typeof InboxListEntity
  | typeof TaskListEntity;

export type SoupRowEntry = {
  component: SoupRowComponent;
  /**
   * The --soup-row-* geometry the component renders with (ListEntity.css).
   * SoupList stamps it on the list container so group headers can line their
   * label up with row content.
   */
  family: SoupRowFamily;
};

const CONDENSED_NARROW_LIST_VIEWS: ReadonlySet<ListView> = new Set([
  'channels',
]);
// Mixed-type lists render every entity as one specially designed line (see
// NarrowSingleLineLayout) instead of the taller per-type narrow layouts.
const SINGLE_LINE_NARROW_LIST_VIEWS: ReadonlySet<ListView> = new Set([
  'search',
]);
type SoupListEntryState = {
  focus: string | undefined;
  virtualCache?: CacheSnapshot;
  scrollOffset?: number;
};

interface SoupViewProps {
  viewName: string;
  customTabs?: JSX.Element;
  filterBarVariant?: 'default' | 'tag';
  showCreateButton?: boolean;
  initialClientFilters?: SetPredicatesInput<string>;
  initialFilters?: Query;
  initialSearchText?: string;
  /** What the opener's tokens in `initialSearchText` stand for, by id. */
  initialSearchBindings?: SearchOperatorBinding[];
  /**
   * Initial group-by id (same format as `soup.grouping.setActiveGroupId`,
   * e.g. `property:<definition-id>`). Applied only when no persisted state
   * exists for this view.
   */
  initialGroupBy?: string;
  disableLocalSearch?: boolean;
  /**
   * Client sort ids applied when the user has no persisted sort preference.
   * Defaults to `['updated_at']`. Pass `[]` for views whose ordering is the
   * server's (e.g. Recent's touched-by-me order) so rows render as paged —
   * an explicit user sort still wins once chosen.
   */
  initialClientSort?: string[];
  /**
   * Client-side entities to merge into the soup results. Useful for entity
   * types (e.g. routine) that don't come back from the soup API.
   * Visibility is controlled by the active client filter set — use a tab
   * preset whose `clientFilters` include a predicate that matches them.
   */
  additionalEntities?: Accessor<EntityData[]>;
  /** The view's tour, e.g. `<ViewTour tour={callsTour} />`. */
  tour?: JSX.Element;
  /**
   * Replaces the split-header title, tabs, search, and filter toolbar for
   * views that compose their own chrome (e.g. a sidebar layout).
   */
  header?: JSX.Element;
  /** Compose a detail outlet while keeping the list's state initialized. */
  renderContent?: (list: () => JSX.Element) => JSX.Element;
  /** Optional composed destination for ordinary row and keyboard activation. */
  onOpenEntity?: SoupViewListProps['onOpenEntity'];
  /** Pinned above the list's rows, such as a block's tutorial row. */
  listStart?: JSX.Element;
}

export const SoupView = (props: SoupViewProps) => {
  const soup = useSoup();
  const panel = useSplitPanelOrThrow();
  const soupView = useSoupView();
  const isHomeView = useIsHomeView();
  const entryState = panel.handle.currentEntryState();
  const contentId = panel.handle.content().id;

  const persistedFilters = entryState?.['search.filters'] as Query | undefined;

  const persistedPredicates = entryState?.['search.predicates'] as
    | SetPredicatesInput<string>
    | undefined;

  const persistedSearchText = entryState?.['search.text'] as string | undefined;
  const persistedSearchBindings = entryState?.['search.bindings'] as
    | SearchOperatorBinding[]
    | undefined;

  const persistedGroupBy = entryState?.['soup.groupBy'] as
    | string
    | null
    | undefined;

  const persistedActiveTab = entryState?.['soup.tab'] as string | undefined;

  const persistedCollapsedGroups = entryState?.['soup.collapsedGroups'] as
    | string[]
    | undefined;

  const [sortPref, setSortPref] = usePreference<string[]>(
    `macro:pref:soup:${contentId}:sort`,
    { default: [] }
  );
  // We handle the restore of the persistence here instead of within the context
  // because the context is no longer recreated for each soup view because we
  // moved it within the `SplitPanel`.
  //
  // We only restore the following because they either live as state in the
  // context or are used within the context to produce the output (like the
  // client filters, local search state, and additionalEntities)
  //
  // We use `createRenderEffect` to initialize before the elements mount
  let init = false;
  createRenderEffect(() => {
    if (init) return;
    init = true;
    batch(() => {
      soupView.initialize({
        initialQuery: persistedFilters ?? props.initialFilters,
        initialClientFilters: persistedPredicates ?? props.initialClientFilters,
        initialSearchText: persistedSearchText ?? props.initialSearchText,
        // The bindings belong to the text they came with.
        initialSearchBindings:
          persistedSearchText !== undefined
            ? persistedSearchBindings
            : props.initialSearchBindings,
        disableLocalSearch: props.disableLocalSearch,
        additionalEntities: props.additionalEntities,
      });

      const initialGroupBy = persistedGroupBy ?? props.initialGroupBy;

      // The inbox exposes no sort control on either desktop (the toolbar
      // hides SoupViewContextSort) or mobile, so its order is fixed: update
      // recency, which the Signal and Noise presets override with the
      // notified order they serve (see `clientSort`). Ignore any sort
      // persisted back when the control was reachable: honoring it would pin
      // the list to an order the user can no longer change.
      let initialSortIds = contentId === 'home' ? ['updated_at'] : sortPref();
      if (initialSortIds.length === 0) {
        initialSortIds = props.initialClientSort ?? ['updated_at'];
      }

      const persistedViewActiveTab = isListViewID(contentId)
        ? soupView.getPersistedActiveTab(contentId)
        : undefined;
      let initialActiveTab = persistedActiveTab ?? persistedViewActiveTab;

      if (initialActiveTab === undefined && isListViewID(contentId)) {
        initialActiveTab = VIEW_TAB_PRESETS[contentId].default;
      }

      soup.grouping.setActiveGroupId(initialGroupBy);
      soup.grouping.collapseAll(persistedCollapsedGroups ?? []);

      soup.sort.setAll(
        initialSortIds as Parameters<typeof soup.sort.setAll>[0]
      );

      soupView.setActiveTab(initialActiveTab);
    });
  });

  createEffect(() => {
    panel.handle.setDisplayName(props.viewName);
  });

  // Bridge live soup sort state back to preferences. `defer: true` skips the
  // initial run on mount, so we only write when the user actually changes it.
  createEffect(
    on(
      () => soup.sort.active().map((s) => s.id),
      (ids) => setSortPref(ids),
      { defer: true }
    )
  );

  const component = createMemo(() => {
    const content = panel.handle.content();

    if (content.type !== 'component') return;

    return content.id;
  });

  const isComponentListView = (listView: ListView) => {
    return component() === listView;
  };

  const showsAgentInput = () =>
    !isTouchDevice() &&
    ENABLE_UNIFIED_LIST_AI_INPUT &&
    !isHomeView() &&
    !isComponentListView('search') &&
    !isComponentListView('calls');
  const [agentInput, setAgentInput] = createSignal<HTMLDivElement>();
  const agentInputSize = createElementSize(agentInput);

  const activeListView = createMemo<ListView | undefined>(() => {
    const id = component();
    return id && isListViewID(id) ? id : undefined;
  });

  const docsUrl = createMemo(() => {
    const view = activeListView();
    return view ? LIST_VIEW_DOCS_URL[view] : undefined;
  });

  const [filterOpen, setFilterOpen] = createSignal(false);
  let focusSearch: (() => void) | undefined;

  const focusListSearch = () => {
    // The Search view's own field owns the shortcut.
    if (isTouchDevice() || isComponentListView('search')) return false;
    focusSearch?.();
    return true;
  };
  registerHotkey({
    hotkey: 'cmd+f',
    hotkeyToken: TOKENS.soup.openSearch,
    scopeId: panel.splitHotkeyScope,
    registrationType: 'add',
    description: 'Search',
    keyDownHandler: focusListSearch,
  });
  // With find in lists, Cmd+F finds in the list (`createSoupViewFind`) and the
  // search box moves here.
  registerHotkey({
    hotkey: 'shift+cmd+f',
    hotkeyToken: TOKENS.soup.searchList,
    scopeId: panel.splitHotkeyScope,
    registrationType: 'add',
    description: 'Search',
    condition: listFindEnabled,
    runWithInputFocused: true,
    keyDownHandler: focusListSearch,
  });
  // "Search in <list>" takes the find's text into the list's search box.
  const searchInList = (text: string) => {
    soupView.setSearchText(text);
    if (isComponentListView('search')) soupView.focusSearchField();
    else focusSearch?.();
  };

  const [suggestionsHost, setSuggestionsHost] = createSignal<HTMLElement>();
  const content = () => (
    <div
      class="relative size-full flex flex-col @container"
      style={
        isTouchDevice() && props.header === undefined
          ? {
              '--mobile-content-inset-top':
                'calc(var(--safe-top, 0px) + 3.75rem)',
            }
          : undefined
      }
      data-list-view={activeListView()}
    >
      <Show when={props.header === undefined} fallback={props.header}>
        <div class="flex flex-col w-full">
          <Show
            when={!isTouchDevice()}
            fallback={
              <header class="pointer-events-none absolute inset-x-0 top-0 z-split-panel-chrome flex min-w-0 pt-[calc(var(--safe-top,0px)+0.5rem)]">
                <MobileSoupViewTabs />
              </header>
            }
          >
            <SplitHeaderLeft>
              <div
                class={cn(
                  'h-full flex gap-3 @max-[380px]/split-header:gap-2 items-center',
                  {
                    'shrink-0': !isTouchDevice(),
                    'w-full flex-1 min-w-0': isTouchDevice(),
                  }
                )}
              >
                {/* On mobile/tablet the header strip hosts the filter pills instead of
                the view title (the bottom accessory region now belongs to the
                global views row). */}
                <Show when={isTouchDevice()}>
                  <MobileSoupViewTabs />
                </Show>
                <Show when={!isTouchDevice()}>
                  <div class="flex items-center gap-1">
                    <span class="text-sm font-semibold">{props.viewName}</span>
                    <Show
                      when={
                        isComponentListView('search') && soupView.typedSearch()
                      }
                      fallback={
                        <Show when={docsUrl()}>
                          {(url) => (
                            <Button
                              aria-label="View documentation"
                              tooltip="View documentation"
                              size="icon-sm"
                              variant="ghost"
                              class="@max-[380px]/split-header:hidden"
                              onClick={() => openExternalUrl(url())}
                            >
                              <InfoIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
                            </Button>
                          )}
                        </Show>
                      }
                    >
                      <SearchTipsButton
                        tips={searchViewTips()}
                        docsUrl={SEARCH_OPERATORS_DOCS_URL}
                        class="@max-[380px]/split-header:hidden"
                      />
                    </Show>
                  </div>
                </Show>
                <Show when={!isComponentListView('search')}>
                  <Show when={!isTouchDevice()}>
                    <CollapsibleHeaderItem
                      id="tabs"
                      priority={1}
                      containerClass="h-full"
                    >
                      {(isCollapsed) => (
                        <Show
                          when={!isCollapsed()}
                          fallback={
                            props.customTabs ?? <CollapsedSoupViewTabs />
                          }
                        >
                          {props.customTabs ?? <SoupViewTabs />}
                        </Show>
                      )}
                    </CollapsibleHeaderItem>
                  </Show>
                </Show>
                <Show when={!isTouchDevice() && isComponentListView('mail')}>
                  <InboxSelector />
                </Show>
              </div>
            </SplitHeaderLeft>
          </Show>
          <Show when={!isTouchDevice()}>
            <SplitHeaderRight>
              <Show
                when={!isComponentListView('search')}
                fallback={
                  <>
                    <Layer depth={2}>
                      <div class="grow ml-2 min-w-0 [contain:inline-size]">
                        <SoupSearchbar
                          suggestionsHost={suggestionsHost}
                          variant="secondary"
                          placeholder="Search, @mention contacts"
                          initialValue={props.initialSearchText}
                        />
                      </div>
                    </Layer>
                    <SearchAskAiButton />
                  </>
                }
              >
                <Show when={props.filterBarVariant !== 'tag'}>
                  <HeaderActionGroup label="Filters" size="md">
                    <UnifiedFilterDropdown
                      grouped
                      hideLabel
                      variant="ghost"
                      open={filterOpen}
                      onOpenChange={setFilterOpen}
                    />
                  </HeaderActionGroup>
                </Show>
                <HeaderActionGroup label="View options" size="md">
                  <Show when={!isComponentListView('home')}>
                    <SoupViewContextSort grouped />
                  </Show>
                  <SoupViewContextGroup grouped hideLabel variant="ghost" />
                </HeaderActionGroup>
                <Show when={props.showCreateButton !== false}>
                  <SoupViewCreateButton />
                </Show>
                <ListHeaderSearch
                  label={`Search ${props.viewName}`}
                  value={soupView.searchText()}
                  onValueChange={soupView.setSearchText}
                  focusResults={() => panel.panelRef()?.focus()}
                  registerFocus={(focus) => (focusSearch = focus)}
                />
              </Show>
            </SplitHeaderRight>
          </Show>
        </div>
        <SoupFiltersBar variant={props.filterBarVariant} />
      </Show>
      {props.tour}
      <Show when={soupView.source.cachedMail?.()}>
        <p role="status" class="px-4 py-1 text-xs text-ink-muted">
          Showing cached mail. Only synchronized messages are available.
        </p>
      </Show>
      {/* Search's suggestion rows are listed here, above the results. */}
      <Show when={isComponentListView('search') && !isTouchDevice()}>
        <div ref={setSuggestionsHost} class="shrink-0" />
      </Show>
      <div class="relative grow min-h-1 flex max-sm:flex-col flex-row size-full">
        <Suspense fallback={<SoupListSkeleton label="Loading items" />}>
          <SoupViewList
            findLabel={props.viewName}
            searchInList={searchInList}
            listStart={props.listStart}
            onOpenEntity={props.onOpenEntity}
            bottomInset={
              showsAgentInput()
                ? (agentInputSize.height ?? undefined)
                : undefined
            }
          />
        </Suspense>
      </div>
      <Suspense fallback={null}>
        <Show when={showsAgentInput()}>
          <div
            ref={setAgentInput}
            class="absolute bottom-0 inset-x-px pb-2.5 px-2 flex justify-center pointer-events-none"
          >
            <div class="pointer-events-auto w-full min-w-0 max-w-3xl">
              <MobileAgentComposer />
            </div>
          </div>
        </Show>
      </Suspense>
    </div>
  );
  return props.renderContent ? props.renderContent(content) : content();
};

interface SoupViewListProps {
  rowEntry?: SoupRowEntry;
  listHeader?: JSX.Element;
  /** Scrolls above the rows, outside them, so list focus skips it. */
  listStart?: JSX.Element;
  groupHeader?: import('solid-js').Component<
    GroupHeaderProps & { highlighted?: boolean }
  >;
  emptyState?: (state: {
    filtered: boolean;
    clearFilters: () => void;
  }) => JSX.Element;
  loadingContent?: JSX.Element;
  errorContent?: (retry: () => void) => JSX.Element;
  emptyContent?: JSX.Element;
  timestamp?: (entity: EntityData) => DateValue | null | undefined;
  navigationKey?: string;
  /** Composed folder browsers keep ordinary folder activation in their pane. */
  onOpenProject?: (id: string) => void;
  /** Returns true when a composed view handles ordinary entity activation. */
  onOpenEntity?: (
    entity: EntityData,
    event?: KeyboardEvent | MouseEvent
  ) => boolean;
  uploadProjectId?: string;
  customScrollbarHidden?: boolean;
  scopeId?: string;
  /** Height of chrome pinned to the view's bottom edge (its agent input), which the selection bar sits above. */
  bottomInset?: number;
  /** The list's name in its find bar; defaults to the split's name. */
  findLabel?: string;
  /**
   * Takes Cmd+F's text into the list's own search box, for the find bar's
   * "Search in <list>"; a list with no search box leaves it out.
   */
  searchInList?: (text: string) => void;
}

/**
 * Complete soup-list composition boundary. Exported consumers receive the
 * shared metadata contexts required by every row and row-owned overlay.
 */
export const SoupViewList = (props: SoupViewListProps) => (
  <SoupRowMetadataProvider>
    <SoupViewListContent
      rowEntry={props.rowEntry}
      listHeader={props.listHeader}
      listStart={props.listStart}
      groupHeader={props.groupHeader}
      customScrollbarHidden={props.customScrollbarHidden}
      scopeId={props.scopeId}
      onOpenProject={props.onOpenProject}
      onOpenEntity={props.onOpenEntity}
      uploadProjectId={props.uploadProjectId}
      timestamp={props.timestamp}
      navigationKey={props.navigationKey}
      emptyState={props.emptyState}
      loadingContent={props.loadingContent}
      errorContent={props.errorContent}
      emptyContent={props.emptyContent}
      bottomInset={props.bottomInset}
      findLabel={props.findLabel}
      searchInList={props.searchInList}
    />
  </SoupRowMetadataProvider>
);

/** The first row that is an item, past group headers and load-more rows. */
const firstEntityRowId = (rows: readonly SoupRow[]) =>
  rows.find((row) => !row.getIsGrouped() && !row.getIsLoadMore())?.id;

const SoupViewListContent = (props: SoupViewListProps) => {
  const panel = useSplitPanelOrThrow();
  const {
    soup,
    source,
    rows,
    searchText,
    featuredIds,
    moreChatCount,
    shownChatIds,
    showMoreChats,
    hideMoreChats,
    isSearchServiceLoading,
    isLocalSearchSettling,
    isKeptSearchRow,
    activeTab,
    clientSort,
    fetchNextGroupPage,
    isFetchingGroupPage,
    groupPageError,
    hasNextGroupPage,
    findQuery,
  } = useSoupView();
  usePending('list.items', source.isLoading);
  usePending('list.search.remote', isSearchServiceLoading);
  usePending('list.search.local', isLocalSearchSettling);
  usePending('list.search.pages', () => source.readingOn?.() ?? false);
  const { hasActiveRefinements, hasHiddenItems, resetToTabDefaults } =
    useFilterRefinements();

  // Debug: force nav views to render their empty state regardless of content.
  const forceEmptyState = useDebugSetting(
    DEBUG_SETTING_KEYS.FORCE_EMPTY_STATES
  );

  const { isKeypressActive } = useIsKeyPressActive();

  const [virtualizerHandle, setVirtualizerHandle] =
    createSignal<VirtualizerHandle>();

  const [soupViewRef, setSoupViewRef] = createSignal<HTMLElement | undefined>();

  const currentView = createMemo(() => {
    const { type, id } = panel.handle.content();
    if (type !== 'component') return;
    return isListViewID(id) ? id : undefined;
  });
  // Where Search says the next results are loading: above the rows it keeps.
  const searchingAtTop = () => currentView() === 'search' && !isTouchDevice();
  // Keyboard focus moves to the best match the chats fold under, where the
  // row that lists them again sits.
  const foldChats = () => {
    const shown = shownChatIds();
    const under = featuredIds()
      .filter((id) => !shown.includes(id))
      .at(-1);
    hideMoreChats();
    const target = under ? soup.navigate.toId(under) : undefined;
    if (target)
      virtualizerHandle()?.scrollToIndex(target.index, { align: 'nearest' });
    panel.panelRef()?.focus({ preventScroll: true });
  };

  const narrowLayout = createMemo<NarrowLayoutVariant>(() => {
    const view = currentView();
    if (!view) return 'standard';
    if (SINGLE_LINE_NARROW_LIST_VIEWS.has(view)) return 'single-line';
    return CONDENSED_NARROW_LIST_VIEWS.has(view) ? 'condensed' : 'standard';
  });

  const placeFirstEntity = () => {
    const allRows = rows();
    const firstEntityIndex = allRows.findIndex(
      (row) => !row.getIsGrouped() && !row.getIsLoadMore()
    );

    if (firstEntityIndex === -1) return;

    const result = soup.navigate.toIndex(firstEntityIndex);

    if (result) {
      virtualizerHandle()?.scrollToIndex(result.index, { align: 'nearest' });
    }
  };
  const firstRowFocus = createFirstRowFocus({
    focusedId: () => soup.focus.id(),
    focusFirst: placeFirstEntity,
    // In the pane but not in a field (the Search field is in the pane too).
    keyboardInList: () => {
      const active = document.activeElement;
      const pane = panel.panelRef();
      if (!(active instanceof HTMLElement) || !pane?.contains(active)) {
        return false;
      }
      return !active.isContentEditable && !active.closest('input, textarea');
    },
  });
  const focusFirstEntity = firstRowFocus.focusFirst;

  const [focusEffectsEnabled, setFocusEffectsEnabled] = createSignal(false);
  const [moveInitialFocus, setMoveInitialFocus] = createSignal(true);

  let initialLoad = true;

  // Initial load: focus first entity once rows arrive
  // There can be a case where the data may have arrived but the focusEffectsEnabled
  // and moveInitialFocus were not set correctly by the methods below. So
  // we need to also use them as deps for this effect. `initialLoad` should
  // handle not running after the initial load
  createEffect(
    on([rows, focusEffectsEnabled, moveInitialFocus], () => {
      if (!focusEffectsEnabled() || !moveInitialFocus()) return;
      if (!initialLoad || source.isLoading()) return;

      focusFirstEntity();
      initialLoad = false;
    })
  );

  // Focus first entity on filter/search changes
  createEffect(
    on(
      () => [soup.predicates.activeIds(), searchText()] as const,
      () => {
        if (!focusEffectsEnabled()) return;

        focusFirstEntity();
      },
      { defer: true }
    )
  );

  // Featured rows change as results arrive, and a new search's rows replace
  // the last one's; a row the person moved to keeps the focus.
  firstRowFocus.regroupOn({
    featuredIds,
    firstId: () => firstEntityRowId(rows()),
    settled: () =>
      currentView() !== 'search' ||
      !(
        source.isLoading() ||
        isSearchServiceLoading() ||
        isLocalSearchSettling()
      ),
    enabled: focusEffectsEnabled,
  });

  const registerFocusEffects = (shouldMoveInitialFocus = true) => {
    setMoveInitialFocus(shouldMoveInitialFocus);
    setFocusEffectsEnabled(true);
  };

  // Defer .focus() so the hotkey focusin handler's setActiveScope write doesn't re-invalidate this effect from inside its own tracking scope.
  createEffect(() => {
    const ref = soupViewRef();
    if (!ref) return;
    queueMicrotask(() => {
      // Claiming the hotkey scope must not yank focus from active text entry
      // — e.g. the mobile dock search input, whose session swaps this view in
      // via the pill row while the user keeps typing (blurring it would drop
      // the virtual keyboard).
      const active = document.activeElement;
      if (
        active instanceof HTMLElement &&
        (active.isContentEditable || active.matches('input, textarea'))
      ) {
        return;
      }
      ref.focus();
    });
  });

  const [attachHotkeys, soupViewScope] = useHotkeyDOMScope('soup-view');

  const scopeId = createMemo(() => props.scopeId ?? panel.splitHotkeyScope);
  const entityActionViewContext = () =>
    resolveEntityActionViewContext({
      activeListView: panel.handle.content().id,
      activeTab: activeTab(),
    });

  // Register navigation hotkeys on the active list scope (usually the split
  // scope). Most handlers are disposed with SoupViewList, but j/k intentionally
  // remain on the split scope so an entity opened from the list can continue to
  // drive list navigation and update the split content.
  const bringKeyboardIn = createKeyboardReturn(soupViewRef, () =>
    localEntityListRef()
  );
  useSoupNavigationHotkeys({
    scopeId: scopeId(),
    soup,
    splitHandle: panel.handle,
    virtualizerHandle,
    hasNextPage: source.hasNextPage,
    isFetching: source.isFetching,
    isFetchingNextPage: source.isFetchingNextPage,
    fetchNextPage: source.fetchNextPage,
    error: source.error,
    groupPaging: {
      load: fetchNextGroupPage,
      isLoading: isFetchingGroupPage,
      failed: (groupKey) => Boolean(groupPageError(groupKey)),
    },
    bringKeyboardIn,
    search: {
      active: () => currentView() === 'search',
      shownChatIds,
      foldChats,
    },
  });

  // Register entity action hotkeys
  useEntityActionHotkeys({
    scopeId: scopeId(),
    list: soup,
    selectedEntities: soup.selection.selected,
    focusedEntity: soup.focus.item,
    restoreFocus: restoreSoupFocus,
    viewContext: entityActionViewContext,
    splitHandle: panel.handle,
  });

  // Register soup view hotkeys (jump navigation, enter, escape, cmd+k, etc.)

  // Resolve imported components at mount, not during module evaluation: the
  // legacy block registry can import Soup while the entity barrel is loading.
  // Keeping component and geometry together prevents mismatched row layouts.
  const rowsByView: Partial<Record<ListView, SoupRowEntry>> = {
    home: { component: InboxListEntity, family: 'card' },
    tasks: { component: TaskListEntity, family: 'row' },
  };
  const defaultRow: SoupRowEntry = { component: ListEntity, family: 'row' };
  const rowEntry = (): SoupRowEntry => {
    const view = currentView();
    return props.rowEntry ?? (view && rowsByView[view]) ?? defaultRow;
  };

  const groupHeaderComponent = () => {
    if (currentView() === 'tasks') return TaskGroupHeader;
    if (soup.grouping.activeGroupId() === 'date') return DateGroupHeader;
    return props.groupHeader ?? DefaultGroupHeader;
  };

  useSoupViewHotkeys({
    scopeId: scopeId(),
    soup,
    splitHandle: panel.handle,
    virtualizerHandle,
    currentView,
    fetchNextGroupPage,
    onOpenProject: props.onOpenProject,
    onOpenEntity: props.onOpenEntity,
    isKeptRow: isKeptSearchRow,
    rows: () => localEntityListRef(),
    bringKeyboardIn,
  });

  const find = createSoupViewFind({
    viewKind: () => `soup.${currentView() ?? 'list'}`,
    scopeId: scopeId(),
    soup,
    rows,
    findQuery,
    // Declared further down, read once the list mounts.
    root: () => listScrollerRef(),
    virtualizer: virtualizerHandle,
    hasNextPage: source.hasNextPage,
    fetchNextPage: source.fetchNextPage,
    hasNextGroupPage,
    fetchNextGroupPage,
    searchInList: props.searchInList,
    fallbackFocus: () => panel.panelRef()?.focus({ preventScroll: true }),
  });

  // Create markDone action for swipe/click handlers
  const userId = useUserId();
  const notificationSource = useGlobalNotificationSource();

  // Search names the root of a result at no folder when another result of
  // its name lives elsewhere.
  const repeatedNameRoots = createMemo(() =>
    currentView() === 'search'
      ? rootsOfRepeatedNames(
          rows().map((row) => row.original),
          userId()
        )
      : undefined
  );
  const rootLocation = (entity: EntityData) =>
    match(repeatedNameRoots()?.get(entity.id))
      .with('mine', () => t('searchResults.myFiles'))
      .with('shared', () => t('searchResults.sharedWithMe'))
      .with(undefined, () => undefined)
      .exhaustive();

  const markDoneAction = makeMarkDoneAction({
    userId,
    notificationSource: () => notificationSource,
  });
  const _markNotDoneAction = makeMarkNotDoneAction({
    notificationSource: () => notificationSource,
  });

  const debouncedFetchMore = debounce(() => {
    if (
      source.isFetching() ||
      source.isFetchingNextPage() ||
      !source.hasNextPage()
    )
      return;

    source.fetchNextPage().catch(reportSoupViewError);
  }, 15);

  type EntityClickArgs = {
    type: 'entity' | 'project';
    entity: EntityData;
    projectEntity?: ProjectEntity;
    event: MouseEvent | PointerEvent;
    location?: SearchLocation;
    rowIndex?: number;
  };

  const onEntityClick = async (args: EntityClickArgs) => {
    const { type, event, location } = args;

    const entity = (
      type === 'entity' ? args.entity : args.projectEntity
    ) as EntityData;

    if (
      entity.type === 'project' &&
      props.onOpenProject &&
      !event.metaKey &&
      !event.ctrlKey &&
      !event.shiftKey &&
      !event.altKey
    ) {
      props.onOpenProject(entity.id);
      return;
    }

    markRowNotificationsSeenOnOpen(entity, notificationSource);

    // FIXME: this never gets called because we have overrides
    if (event.metaKey || event.ctrlKey) {
      // Channels the viewer hasn't joined can't be opened; the row's inline
      // Join button (or, in preview, the Viewer's Join prompt) is the only
      // affordance.
      if (!isNonMemberChannelEntity(entity)) {
        markChannelNotificationsSeenOnOpen(entity, notificationSource);
        openEntityInNewTab({ entity, location });
      }
      return;
    }

    if (type === 'entity' && props.onOpenEntity?.(entity, event)) {
      return;
    }

    const releaseRowPress = holdRowPress(event);

    try {
      await openEntityInSplitFromUnifiedList(entity, {
        openInNewSplit: event.shiftKey,
        location,
        splitHandle: panel.handle,
        referredFrom: currentView(),
        notificationSource,
      });
    } finally {
      releaseRowPress?.();
    }
  };

  let lastClickedEntityId = -1;

  const getSelectionAnchorIndex = (params: {
    entities: SoupRow[];
    lastClickedIndex: number;
  }) => {
    // Try to grab the last clicked item and fall back on the highest currently
    // selected index.
    let anchorIndex = params.lastClickedIndex;
    if (anchorIndex === -1) {
      for (let i = 0; i < params.entities.length; i++) {
        if (params.entities[i].isSelected()) {
          anchorIndex = i;
        }
      }
    }
    return anchorIndex;
  };

  const handleMultiSelectChecked = (params: {
    entity: EntityData;
    entityIndex: number;
    next: boolean;
    shiftKey: boolean;
  }) => {
    if (!params.shiftKey) {
      soup.selection.toggle(params.entity);
      lastClickedEntityId = params.entityIndex;
      return;
    }

    const entityList = rows();

    const anchorIndex = getSelectionAnchorIndex({
      entities: entityList,
      lastClickedIndex: lastClickedEntityId,
    });

    if (anchorIndex === -1) {
      soup.selection.toggle(params.entity);
      lastClickedEntityId = params.entityIndex;
      return;
    }

    const sign = Math.sign(params.entityIndex - anchorIndex);

    // Shift-clicking the anchor itself has zero range. Stepping the loop by
    // `sign` (0) would spin forever, so just toggle the single entity.
    if (sign === 0) {
      soup.selection.toggle(params.entity);
      lastClickedEntityId = params.entityIndex;
      return;
    }

    const newEntitiesForSelection = [];

    for (
      let i = anchorIndex;
      sign > 0 ? i <= params.entityIndex : i >= params.entityIndex;
      i += sign
    ) {
      // The anchor can be stale (rows changed since the last click), so guard
      // against indexing past the current list.
      const entity = entityList[i];
      if (entity && !entity.isSelected()) {
        newEntitiesForSelection.push(entity.original);
      }
    }

    soup.selection.selectRange(newEntitiesForSelection);

    lastClickedEntityId = params.entityIndex;
  };

  // reset last clicked on reset multi-selection.
  createEffect(() => {
    if (soup.selection.count() === 0) {
      lastClickedEntityId = -1;
    }
  });

  const [localEntityListRef, setLocalEntityListRef] = createSignal<
    HTMLDivElement | undefined
  >();

  // The virtualizer's scroll container, for mobile pull-to-refresh.
  const [listScrollerRef, setListScrollerRef] = createSignal<
    HTMLDivElement | undefined
  >();

  const searchFurtherPages = async () => {
    try {
      await source.fetchNextPage();
    } catch (error) {
      reportSoupViewError(error);
    }
  };

  // A list too short to scroll never reaches the end that loads its next
  // page, so Search reads on while its rows fit. It stops when the pages run
  // out, a load stops short, or a load adds no row (rows the view drops or
  // already lists); Search further then reads on.
  const listScrollerSize = createElementSize(listScrollerRef);
  const [shortListRead, setShortListRead] = createSignal<{
    request: string;
    rows: number;
  }>();
  const readRequest = () => source.readScope?.() ?? searchText();
  const shortListStalled = () => {
    const read = shortListRead();
    return (
      read !== undefined &&
      read.request === readRequest() &&
      rows().length <= read.rows &&
      source.hasNextPage()
    );
  };
  createEffect(
    on(
      [
        rows,
        source.isFetching,
        source.isFetchingNextPage,
        () => listScrollerSize.height,
      ],
      ([shown, fetching, fetchingNext]) => {
        if (currentView() !== 'search' || shown.length === 0) return;
        if (fetching || fetchingNext || source.stoppedShort?.()) return;
        if (shortListStalled()) return;
        // After the rows lay out; a timer, unlike a frame, runs in a hidden tab.
        const timer = setTimeout(() => {
          const scroller = listScrollerRef();
          if (!scroller || scroller.clientHeight === 0) return;
          if (scroller.scrollHeight > scroller.clientHeight) return;
          if (
            source.isFetching() ||
            source.isFetchingNextPage() ||
            !source.hasNextPage()
          )
            return;
          batch(() => {
            setShortListRead({ request: readRequest(), rows: shown.length });
            fireAndForget(searchFurtherPages(), 'soup-view');
          });
        });
        onCleanup(() => clearTimeout(timer));
      }
    )
  );

  const searchFurther = async () => {
    setShortListRead(undefined);
    // The row goes as the next pages load, so keys move on to the rows they
    // bring; text entry keeps its focus (a click there doesn't take it).
    const active = document.activeElement;
    if (
      !(
        active instanceof HTMLElement &&
        (active.isContentEditable || active.matches('input, textarea'))
      )
    ) {
      panel.panelRef()?.focus({ preventScroll: true });
    }
    await searchFurtherPages();
  };

  const endsWithSearchFurther = (index: number) =>
    index === rows().length - 1 &&
    !source.isFetchingNextPage() &&
    (!!source.stoppedShort?.() || shortListStalled());

  // The empty-state wrapper, so pull-to-refresh still works with no rows.
  const [emptyStateRef, setEmptyStateRef] = createSignal<
    HTMLDivElement | undefined
  >();

  // While a pull-driven refetch is in flight, the pull spinner is already
  // the loading indicator — the loading/searching blocks stay unmounted so
  // the empty state doesn't flash away (which would also unmount the
  // gesture's target element mid-refresh).
  const [isPullRefreshing, setIsPullRefreshing] = createSignal(false);

  const pullRefresh = () => {
    setIsPullRefreshing(true);
    return source.refresh().finally(() => setIsPullRefreshing(false));
  };

  // Search says it is searching until a new search's rows arrive, rather
  // than handing over to the blank loading block once its request is out.
  const searchingWithoutRows = () =>
    currentView() === 'search' &&
    (isSearchServiceLoading() || isLocalSearchSettling());

  // Shared by the empty-state <Match> and the pull-to-refresh target so the
  // gesture always attaches to whichever element is actually mounted.
  const showEmptyState = () =>
    ((!source.isFetching() || isPullRefreshing()) && !rows().length) ||
    forceEmptyState();

  const showLoadError = () =>
    !!source.error() &&
    shouldShowLoadError({
      hasData: source.hasData(),
      forceEmptyState: forceEmptyState(),
    });

  const retryLoad = () => {
    void source.refresh().catch(() => undefined);
  };

  const entityById = createMemo(
    () => {
      const list = rows() ?? [];
      const map = new Map<string, SoupRow>();
      for (const entity of list) {
        map.set(entity.original.id, entity);
      }
      return map;
    },
    new Map<string, SoupRow>(),
    {
      equals(prev, next) {
        return prev.size === next.size;
      },
    }
  );

  const isProjectList = panel.handle.content().type === 'project';

  const readListEntryState = () =>
    panel.handle.currentEntryState()?.[SOUP_LIST_STATE_ENTRY_KEY] as
      | SoupListEntryState
      | undefined;

  // Which groups are collapsed is per-entry state: captured on nav-away
  // and restored on back/forward.
  const collapsedCaptorTeardown = panel.handle.registerEntryStateCaptor(
    'soup.collapsedGroups',
    () => [...soup.grouping.collapsedGroups()]
  );
  onCleanup(collapsedCaptorTeardown);

  // Active grouping is per-entry state too, so back/forward restores the
  // grouping the user left each entry with. `null` (vs. key absent) records
  // an explicit "no grouping" choice, which would otherwise be
  // indistinguishable from a fresh entry.
  const groupByCaptorTeardown = panel.handle.registerEntryStateCaptor(
    'soup.groupBy',
    () => soup.grouping.activeGroupId() ?? null
  );
  onCleanup(groupByCaptorTeardown);

  if (!isProjectList) {
    const listStateCaptorTeardown = panel.handle.registerEntryStateCaptor(
      SOUP_LIST_STATE_ENTRY_KEY,
      (): SoupListEntryState => {
        const virtualHandle = virtualizerHandle();
        return {
          focus: soup.focus.id(),
          virtualCache: virtualHandle?.cache,
          scrollOffset: virtualHandle?.scrollOffset,
        };
      }
    );
    onCleanup(listStateCaptorTeardown);
  }

  // Handles restoring scroll + focus.
  let restored = false;
  const restoreListState = (force = false) => {
    if (isProjectList) return;
    if (restored && !force) return;

    const cached = readListEntryState();
    if (cached) {
      soup.focus.set(cached.focus);
      const handle = virtualizerHandle();
      if (!handle) return;

      handle.scrollTo(cached.scrollOffset ?? 0);
      restored = true;
      registerFocusEffects(false);
      return;
    }

    if (force) return;

    restored = true;
    registerFocusEffects(true);
  };

  createEffect(
    on(
      () => props.navigationKey,
      () => {
        virtualizerHandle()?.scrollTo(0);
      },
      { defer: true }
    )
  );

  const registerVirtualizerHandler = (
    handle: VirtualizerHandle | undefined
  ) => {
    setVirtualizerHandle(handle);

    if (handle) restoreListState();
  };

  const featuredCount = createMemo(() => featuredIds().length);
  const listTarget = tourTarget(SOUP_TOUR.list);

  return (
    <MaybeSoupEntityActionDrawerManager>
      <div
        class="size-full"
        ref={(el) => {
          setSoupViewRef(el);
          listTarget(el);
          attachHotkeys(el);
        }}
        tabIndex={-1}
        onFocusIn={(e) => {
          e.stopPropagation();
        }}
        data-hotkey-scope={soupViewScope}
        data-soup-view
        data-soup-view-id={panel.handle.id}
      >
        <SoupViewFileDropzone projectId={props.uploadProjectId}>
          <div class="@container/u-list size-full unified-list-root flex flex-col relative no-select-children">
            <Show when={find.isOpen()}>
              <ListFindBar
                controller={find}
                listName={props.findLabel ?? panel.handle.displayName()}
              />
            </Show>
            <Show
              when={
                isTouchDevice() && source.isPlaceholderData() && !source.error()
              }
            >
              <MobileTabLoadingBar />
            </Show>
            <Show when={isTouchDevice()}>
              <PullToRefresh
                scrollContainer={() =>
                  showEmptyState() ? emptyStateRef() : listScrollerRef()
                }
                onRefresh={pullRefresh}
              />
            </Show>
            <StaticMarkdownContext>
              <Switch>
                <Match when={showLoadError()}>
                  <div
                    ref={setEmptyStateRef}
                    class="flex-1 min-h-0 flex flex-col touch:pb-(--mobile-content-inset-bottom)"
                  >
                    {props.errorContent ? (
                      props.errorContent(retryLoad)
                    ) : (
                      <LoadErrorPanel onRetry={retryLoad} />
                    )}
                  </div>
                </Match>
                <Match
                  when={
                    source.isFetching() &&
                    !rows().length &&
                    !isPullRefreshing() &&
                    !searchingWithoutRows()
                  }
                >
                  {/* Non-list states pad the chrome top themselves — the
                        panel leaves list views unpadded so rows can
                        under-scroll the status bar. */}
                  <div class="flex-1 min-h-0 flex flex-col touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)">
                    {props.loadingContent ?? (
                      <SoupListSkeleton label="Loading items" />
                    )}
                  </div>
                </Match>
                <Match
                  when={
                    (isSearchServiceLoading() || isLocalSearchSettling()) &&
                    !rows().length &&
                    !isPullRefreshing()
                  }
                >
                  <div class="flex-1 min-h-0 overflow-hidden touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)">
                    <SoupListSkeleton
                      label={t('searchResults.searching')}
                      count={6}
                    />
                  </div>
                </Match>
                <Match when={!rows().length && source.stoppedShort?.()}>
                  <div
                    ref={setEmptyStateRef}
                    class="flex-1 min-h-0 flex flex-col touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)"
                  >
                    <SearchFurther onSearchFurther={searchFurther} />
                  </div>
                </Match>
                <Match when={showEmptyState()}>
                  <div
                    ref={setEmptyStateRef}
                    class="flex-1 min-h-0 flex flex-col touch:pb-(--mobile-content-inset-bottom)"
                  >
                    <Show
                      when={props.emptyState}
                      fallback={
                        <EmptyState
                          content={props.emptyContent}
                          listView={currentView()}
                          search={searchText().trim().length > 0}
                          hasRefinementsFromBase={hasActiveRefinements()}
                          hasHiddenItems={hasHiddenItems()}
                          onClearFilters={resetToTabDefaults}
                        />
                      }
                    >
                      {(emptyState) =>
                        emptyState()({
                          filtered: hasActiveRefinements(),
                          clearFilters: resetToTabDefaults,
                        })
                      }
                    </Show>
                  </div>
                </Match>
                <Match when={rows().length}>
                  <ListLayoutProvider
                    ref={localEntityListRef}
                    narrowLayout={narrowLayout()}
                  >
                    <Show when={currentView() === 'tasks' && !isTouchDevice()}>
                      <ResponsiveTaskListHeader class="shrink-0" />
                    </Show>
                    {props.listHeader}
                    {/* The Search view keeps its last results while the next
                        search loads, so this says they are on their way. On
                        touch the row would sit under the floating chrome, so
                        the one under the rows says it there. */}
                    <Show when={searchingAtTop() && isSearchServiceLoading()}>
                      <div
                        role="status"
                        class="flex shrink-0 items-center gap-2 px-3 py-2 text-xs text-ink-muted"
                      >
                        <Spinner size="sm" decorative />
                        {t('searchResults.searching')}
                      </div>
                    </Show>
                    <SwipableRowProvider
                      container={localEntityListRef}
                      canSwipeLeft={(entityId) => {
                        const entity = entityById().get(entityId);
                        if (!entity) return false;

                        if (!entityActionViewContext().supportsMarkDone) {
                          return false;
                        }

                        return markDoneAction.canExecute(entity.original);
                      }}
                      onSwipeLeft={(entityId) => {
                        const entity = entityById().get(entityId);
                        if (!entity) return;
                        markDoneAction
                          .executeWithSoup([entity.original], soup)
                          .catch(reportSoupViewError);
                      }}
                      setCollapseEntity={soup.collapseEntity.set}
                    >
                      <RootLocationProvider value={rootLocation}>
                        <SoupList
                          cache={readListEntryState()?.virtualCache}
                          ref={setLocalEntityListRef}
                          scrollerRef={setListScrollerRef}
                          virtualizerClass="scrollbar-hidden"
                          // Search draws the arrowed row as Mail's list does,
                          // inverted surfaces included.
                          class={cn(
                            'overflow-hidden flex min-w-0',
                            currentView() === 'search' &&
                              '[--color-list-highlighted:var(--color-active)]'
                          )}
                          start={props.listStart}
                          virtualizerRef={registerVirtualizerHandler}
                          onScrollBottom={debouncedFetchMore}
                          scrollBottomOffset={300}
                          rows={rows()}
                          isSticky={
                            currentView() === 'tasks'
                              ? (row) => row.getIsGrouped()
                              : undefined
                          }
                        >
                          {(row, i) => {
                            const timestamp = () => {
                              if (props.timestamp)
                                return (
                                  props.timestamp(row.original) ?? undefined
                                );
                              const sort_ = clientSort();
                              // The notified order shows when you were told,
                              // ahead of the row's own recency stamp.
                              if (
                                sort_[0]?.id === 'notified_at' &&
                                row.original.notifiedAt
                              ) {
                                return row.original.notifiedAt;
                              }

                              if (row.original.sortTs)
                                return row.original.sortTs;

                              if (!sort_.length) return;

                              switch (sort_[0].id) {
                                case 'viewed_at':
                                  return row.original.viewedAt;
                                case 'created_at':
                                  return row.original.createdAt;
                                case 'updated_at':
                                  return row.original.updatedAt;
                                default:
                                  return row.original.createdAt;
                              }
                            };

                            return (
                              <>
                                <Show when={i() === 0 && featuredCount() > 0}>
                                  <SoupSectionHeader>
                                    <span class="truncate">
                                      {currentView() === 'search'
                                        ? t('searchResults.bestMatches')
                                        : t('searchResults.featuredResults')}
                                    </span>
                                  </SoupSectionHeader>
                                </Show>
                                <Show
                                  when={
                                    i() === featuredCount() &&
                                    featuredCount() > 0
                                  }
                                >
                                  <SoupSectionHeader>
                                    <span class="truncate">
                                      {t('searchResults.moreResults')}
                                    </span>
                                  </SoupSectionHeader>
                                </Show>

                                <Switch>
                                  {/* Group header row */}
                                  <Match when={row.getIsGrouped() && row.group}>
                                    {(group) => (
                                      <Dynamic
                                        component={
                                          group().renderHeader ??
                                          groupHeaderComponent()
                                        }
                                        group={group()}
                                        highlighted={row.isFocused()}
                                        isFirst={row.index === 0}
                                        rowFamily={rowEntry().family}
                                      />
                                    )}
                                  </Match>

                                  {/* Group continuation row */}
                                  <Match
                                    when={
                                      row.group?.isExpanded() &&
                                      row.getIsLoadMore() &&
                                      row.group
                                    }
                                  >
                                    {(group) => (
                                      <SoupGroupContinuation
                                        isLoading={isFetchingGroupPage(
                                          group().key
                                        )}
                                        failed={Boolean(
                                          groupPageError(group().key)
                                        )}
                                        onLoad={() => {
                                          fetchNextGroupPage(group().key).catch(
                                            reportSoupViewError
                                          );
                                        }}
                                      />
                                    )}
                                  </Match>

                                  {/* Entity row */}
                                  <Match
                                    when={!row.group || row.group?.isExpanded()}
                                  >
                                    <SoupEntityContextMenu
                                      entity={row.original}
                                      list={soup}
                                      selectedEntities={soup.selection.selected}
                                      viewContext={entityActionViewContext()}
                                    >
                                      <Dynamic
                                        component={rowEntry().component}
                                        deferInteractions={
                                          source.deferRowInteractions?.() ===
                                          true
                                        }
                                        entity={row.original}
                                        timestamp={timestamp()}
                                        highlighted={row.isFocused()}
                                        onMouseMove={() => {
                                          if (isKeypressActive()) return;
                                          soup.focus.setIndex(row.index);
                                        }}
                                        showUnrollNotifications={
                                          row.original.type !== 'email' &&
                                          soup.predicates.isActive('inbox') &&
                                          !soup.predicates.isActive('noise')
                                        }
                                        isLastInGroup={(() => {
                                          const next = rows()[i() + 1];
                                          return !next || next.getIsGrouped();
                                        })()}
                                        checked={row.isSelected()}
                                        onChecked={(
                                          next: boolean,
                                          shiftKey: boolean
                                        ) =>
                                          handleMultiSelectChecked({
                                            entity: row.original,
                                            entityIndex: i(),
                                            next,
                                            shiftKey: shiftKey ?? false,
                                          })
                                        }
                                        onClick={(event: MouseEvent) => {
                                          onEntityClick({
                                            type: 'entity',
                                            entity: row.original,
                                            event,
                                            location: undefined,
                                            rowIndex: row.index,
                                          }).catch(reportSoupViewError);
                                        }}
                                        onProjectClick={(
                                          projectEntity,
                                          event
                                        ) => {
                                          onEntityClick({
                                            type: 'project',
                                            projectEntity,
                                            entity: row.original,
                                            event,
                                            location: undefined,
                                            rowIndex: row.index,
                                          }).catch(reportSoupViewError);
                                        }}
                                        onContentHitClick={(
                                          e: PointerEvent | MouseEvent,
                                          location?: SearchLocation
                                        ) => {
                                          onEntityClick({
                                            type: 'entity',
                                            entity: row.original,
                                            event: e,
                                            location,
                                            rowIndex: row.index,
                                          }).catch(reportSoupViewError);
                                        }}
                                        entityRowConfig={{
                                          swipeLeftColor: 'bg-success',
                                          swipeLeftRevealedComponent: (
                                            <CheckIcon class="size-8 text-panel" />
                                          ),
                                        }}
                                      />
                                    </SoupEntityContextMenu>
                                  </Match>
                                </Switch>
                                <Show
                                  when={
                                    i() === featuredCount() - 1 &&
                                    (moreChatCount() > 0 ||
                                      shownChatIds().length > 0)
                                  }
                                >
                                  <SearchMoreChats
                                    count={moreChatCount()}
                                    expanded={shownChatIds().length > 0}
                                    rowFamily={rowEntry().family}
                                    onToggle={() => {
                                      if (shownChatIds().length > 0) {
                                        foldChats();
                                        return;
                                      }
                                      // Keyboard focus moves to the first chat
                                      // shown, where this row was.
                                      const index = i() + 1;
                                      showMoreChats();
                                      soup.navigate.toIndex(index);
                                      virtualizerHandle()?.scrollToIndex(
                                        index,
                                        {
                                          align: 'nearest',
                                        }
                                      );
                                      panel
                                        .panelRef()
                                        ?.focus({ preventScroll: true });
                                    }}
                                  />
                                </Show>
                                <Show
                                  when={
                                    i() === rows().length - 1 &&
                                    ((!searchingAtTop() &&
                                      isSearchServiceLoading()) ||
                                      source.isFetchingNextPage())
                                  }
                                >
                                  <SoupListSkeleton
                                    label={
                                      source.isFetchingNextPage()
                                        ? t('searchResults.loadingMore')
                                        : t('searchResults.searching')
                                    }
                                    count={2}
                                  />
                                </Show>
                                <Show when={endsWithSearchFurther(i())}>
                                  <SearchFurther
                                    onSearchFurther={searchFurther}
                                  />
                                </Show>
                                <Show when={i() === rows().length - 1}>
                                  {/* Desktop-only: mobile clearance comes
                                      from the in-scroll trailing spacer. */}
                                  <div class="h-15 touch:hidden" />
                                </Show>
                              </>
                            );
                          }}
                        </SoupList>
                      </RootLocationProvider>
                    </SwipableRowProvider>
                  </ListLayoutProvider>

                  <Show when={!props.customScrollbarHidden}>
                    <CustomScrollbar
                      scrollContainer={() => {
                        // Find the actual scroll container (VList creates its own scroll container)
                        const listEl = localEntityListRef();
                        if (!listEl) return undefined;
                        const scrollContainer = listEl.querySelector(
                          soupListContainerSelector
                        ) as HTMLElement;
                        return scrollContainer || undefined;
                      }}
                    />
                  </Show>
                </Match>
              </Switch>
            </StaticMarkdownContext>
          </div>
        </SoupViewFileDropzone>
        <Show when={soup.selection.count() > 0}>
          <SoupEntitySelectionToolbar
            selected={soup.selection.selected()}
            onClose={soup.selection.clear}
            onClear={soup.selection.clear}
            list={soupViewRef}
            bottomInset={props.bottomInset}
          />
        </Show>
      </div>
    </MaybeSoupEntityActionDrawerManager>
  );
};

const DEFAULT_OVERSCAN = 5;
const DEFAULT_ITEM_SIZE_ESTIMATE = 40;

interface SoupListProps {
  ref?: (el: HTMLDivElement) => void;
  /** Receives the inner scroll container (the element that owns scrollTop). */
  scrollerRef?: (el: HTMLDivElement) => void;
  virtualizerRef?: (handle: VirtualizerHandle) => void;
  class?: string;
  virtualizerClass?: string;
  itemSize?: number;
  overscan?: number;
  children: (row: SoupRow, index: Accessor<number>) => JSX.Element;
  onScrollOffsetChange?: (offset: number) => void;
  onScrollBottom?: VoidFunction;
  scrollBottomOffset?: number;
  rows: SoupRow[];
  isSticky?: (row: SoupRow) => boolean;
  cache?: CacheSnapshot;
  /** Scrolls above the rows, below the touch inset. */
  start?: JSX.Element;
}

const SoupList = (props: SoupListProps) => {
  const [virtualizerHandle, setVirtualizerHandle] =
    createSignal<VirtualizerHandle>();

  const overscan = createMemo(() => props.overscan ?? DEFAULT_OVERSCAN);

  const [topSpacerRef, setTopSpacerRef] = createSignal<HTMLDivElement>();
  const topSpacerSize = createElementSize(topSpacerRef);
  const [topInsetRef, setTopInsetRef] = createSignal<HTMLDivElement>();
  const topInsetSize = createElementSize(topInsetRef);

  // Full-frame touch devices: rows under-scroll the status bar; this in-scroll
  // spacer is their resting inset (safe-top — list views have no header).
  // Keyed on touch, not width: an iPad is a full-frame native app but is wider
  // than the mobile breakpoint, so a width check would leave it at 0.
  const topInset = () => (isTouchDevice() ? (topInsetSize.height ?? 0) : 0);
  // Rows start below the inset and any leading content.
  const startMargin = () => topSpacerSize.height ?? 0;

  const handleScroll = (offset: number) => {
    const handle = virtualizerHandle();

    if (!handle) return;

    props.onScrollOffsetChange?.(offset);

    // Trigger within a viewport of the bottom so the next page is usually
    // loaded before the user reaches the end. scrollBottomOffset is a floor
    // for tiny viewports.
    const threshold = Math.max(
      props.scrollBottomOffset ?? 100,
      handle.viewportSize
    );

    if (handle.scrollSize - handle.viewportSize - offset <= threshold) {
      props.onScrollBottom?.();
    }
  };

  const registerVirtualizerHandler = (
    handle: VirtualizerHandle | undefined
  ) => {
    setVirtualizerHandle(handle);

    if (handle) props.virtualizerRef?.(handle);
  };

  return (
    <div
      ref={props.ref}
      // `soup-list` scopes the --soup-inbox-* metrics (ListEntity.css) for
      // everything in the list; the row geometry itself travels with the rows
      // and the group headers, which each carry their own family class.
      class={cn(
        'soup-list unified-table-body w-full flex-1 min-h-0 relative',
        props.class
      )}
    >
      {/* Hand-rolled VList (scroller + Virtualizer) so the full-frame mobile
          insets can live inside the scroller: rows rest clear of the chrome
          but still slide beneath it. `startMargin` keeps virtua's scroll
          math correct for the leading spacer. */}
      <div
        ref={props.scrollerRef}
        class={cn('overscroll-none', props.virtualizerClass)}
        style={{
          display: 'block',
          'overflow-y': 'auto',
          contain: 'strict',
          width: '100%',
          height: '100%',
        }}
        {...soupListContainerAttribute}
      >
        <div ref={setTopSpacerRef}>
          <div
            ref={setTopInsetRef}
            aria-hidden
            class="h-0 block touch:h-(--mobile-content-inset-top)"
          />
          {props.start}
        </div>
        <StickyVirtualizer
          cache={props.cache}
          ref={registerVirtualizerHandler}
          startMargin={startMargin()}
          data={props.rows}
          isSticky={props.isSticky}
          stickyInset={topInset()}
          // Leave itemSize unset for heterogeneous lists so Virtua measures
          // larger rows; 40px is only the default overscan estimate.
          itemSize={props.itemSize}
          bufferSize={
            overscan() * (props.itemSize ?? DEFAULT_ITEM_SIZE_ESTIMATE)
          }
          onScroll={handleScroll}
          findKey={soupRowFindKey}
        >
          {(row, i) => props.children(row, i)}
        </StickyVirtualizer>
        <Show when={isTouchDevice()}>
          <div aria-hidden class="h-(--mobile-content-inset-bottom)" />
        </Show>
      </div>
    </div>
  );
};
