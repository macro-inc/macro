import '../../../src/index.css';
import { createPriorityCollapseController } from '@app/components/priority-collapse/PriorityCollapseOverflowSensor';
import { ListHeader } from '@app/components/view-shell/ListHeader';
import { MobileFilterDrawer as FilterDrawer } from '@app/components/view-shell/MobileFilterDrawer';
import type { SavedSortEntry } from '@app/features/next-soup/create-sort-state';
import { createSoupState } from '@app/features/next-soup/create-soup-state';
import { createQueryStore } from '@app/features/next-soup/filters/filter-store/query-store';
import { SoupViewContextSort } from '@app/features/next-soup/soup-view/filters-bar/soup-view-context-sort';
import {
  CRM_COMPANY_SORT_OPTIONS,
  CRM_PEOPLE_SORT_OPTIONS,
  isSortOptionActive,
  sortOptionToEntry,
} from '@app/features/next-soup/soup-view/sort-options';
import {
  type createSoupViewState,
  SoupViewStateProvider,
} from '@app/features/next-soup/soup-view/soup-view-context';
import { usePreference } from '@app/preferences/use-preference';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import {
  type SplitFileMenuActionGroups,
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import type {
  SplitHandle,
  SplitId,
} from '@components/app/split-layout/layoutManager';
import { createOwnedSlots } from '@components/app/split-layout/utils/createOwnedSlots';
import {
  type CrmCompanyEntity,
  type CrmContactEntity,
  ListLayoutProvider,
} from '@entity';
import { Button } from '@ui';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { createMutable } from 'solid-js/store';
import { render } from 'solid-js/web';
import {
  type CrmRoute,
  CrmWorkspaceProvider,
} from '../../../src/features/crm/context/workspace-context';
import type { CrmRecordRef } from '../../../src/features/crm/core/record';
import type { CrmViewConfig } from '../../../src/features/crm/core/saved-view';
import { createApplyCrmView } from '../../../src/features/crm/primitives/apply-view';
import { ResponsiveCompanyListHeader } from '../../../src/features/crm/views/company-list-header';
import { ResponsiveContactListHeader } from '../../../src/features/crm/views/contact-list-header';
import { createCrmWorkspaceWithDeps } from '../../../src/features/crm/workspace-adapter';

const COMPANIES: CrmCompanyEntity[] = [
  {
    type: 'crm_company',
    id: 'co-beta',
    teamId: 'team-1',
    domains: [],
    name: 'Beta',
    ownerId: 'team-1',
    hidden: false,
    sortTs: '2026-01-03T00:00:00Z',
    updatedAt: '2026-01-03T00:00:00Z',
  },
  {
    type: 'crm_company',
    id: 'co-zebra',
    teamId: 'team-1',
    domains: [],
    name: 'Zebra',
    ownerId: 'team-1',
    hidden: false,
    sortTs: '2026-01-02T00:00:00Z',
    updatedAt: '2026-01-02T00:00:00Z',
  },
  {
    type: 'crm_company',
    id: 'co-alpha',
    teamId: 'team-1',
    domains: [],
    name: 'Alpha',
    ownerId: 'team-1',
    hidden: false,
    sortTs: '2026-01-01T00:00:00Z',
    updatedAt: '2026-01-01T00:00:00Z',
  },
];

const PEOPLE: CrmContactEntity[] = [
  {
    type: 'crm_contact',
    id: 'ct-bob',
    name: 'Bob',
    ownerId: 'team-1',
    hidden: false,
    sortTs: '2026-01-03T00:00:00Z',
    updatedAt: '2026-01-03T00:00:00Z',
  },
  {
    type: 'crm_contact',
    id: 'ct-zoe',
    name: 'Zoe',
    ownerId: 'team-1',
    hidden: false,
    sortTs: '2026-01-02T00:00:00Z',
    updatedAt: '2026-01-02T00:00:00Z',
  },
  {
    type: 'crm_contact',
    id: 'ct-alice',
    name: 'Alice',
    ownerId: 'team-1',
    hidden: false,
    sortTs: '2026-01-01T00:00:00Z',
    updatedAt: '2026-01-01T00:00:00Z',
  },
];

function createSplitHandle(): SplitHandle {
  const content = { type: 'component', id: 'companies' } as const;
  return {
    id: 'functional-crm-sort' as SplitId,
    content: () => content,
    unregisterContentChangeListener: () => {},
    registerContentChangeListener: () => {},
    replace: () => {},
    adoptContentId: () => {},
    removeFromHistory: () => {},
    toggleSpotlight: () => {},
    setDisplayName: () => {},
    canGoForward: () => false,
    isSpotLight: () => false,
    isPopover: () => false,
    displayName: () => 'Customers',
    canGoBack: () => false,
    isActive: () => true,
    isFirst: () => true,
    goForward: () => {},
    isLast: () => true,
    activate: () => {},
    goBack: () => {},
    goBackTo: () => false,
    close: () => {},
    reset: () => {},
    previousContent: () => null,
    history: () => [content],
    meta: () => ({}),
    updateMeta: () => {},
    referredFrom: () => null,
    lastNavigationSource: () => null,
    lastNavigationCause: () => 'fresh',
    registerEntryStateCaptor: () => () => {},
    captureEntryState: () => {},
    currentEntryState: () => undefined,
    updateCurrentEntry: () => {},
  };
}

function CrmListSortFixture() {
  const params = new URLSearchParams(location.search);
  const initialTab = params.get('tab') ?? 'active';
  const phoneMode = params.get('phone') === '1';
  const [panelRef, setPanelRef] = createSignal<HTMLElement | null>(null);
  const [listRef, setListRef] = createSignal<HTMLElement | undefined>();
  const [offset, setOffset] = createSignal(0);
  const [titleRef, setTitleRef] = createSignal<HTMLDivElement>();
  const [titleTrigger, setTitleTrigger] = createSignal<() => void>();
  const [titleActions, setTitleActions] =
    createSignal<SplitFileMenuActionGroups>();
  const refs = createMutable<SplitPanelContextType['layoutRefs']>({});
  const collapse = createPriorityCollapseController();
  const slots = createOwnedSlots();
  const handle = createSplitHandle();

  const [tab, setTab] = createSignal(initialTab);
  const [records, setRecords] = createSignal<readonly CrmRecordRef[]>([]);
  const route: CrmRoute = {
    tab,
    setTab: (next) => setTab(next),
    records,
    section: () => undefined,
    commentTarget: () => undefined,
    open: (trail) => setRecords(trail),
    openMerged() {},
    setSection() {},
    item: () => undefined,
    openItem: () => false,
    closeItem() {},
    close: () => setRecords([]),
  };

  const soup = createSoupState();
  const sortPref = usePreference<SavedSortEntry[]>(
    'macro:pref:soup:companies:sort',
    { default: [] }
  );
  const queryFilters = createQueryStore();
  const [activeTab, setActiveTab] = createSignal<string | undefined>(undefined);
  const [searchText, setSearchText] = createSignal('');
  type FixtureSoupViewContext = ReturnType<
    typeof createSoupViewState
  >['context'];
  const [searchBindings, setSearchBindings] = createSignal<
    FixtureSoupViewContext['searchBindings'] extends () => infer T ? T : never
  >([]);
  const [searchPaused, setSearchPaused] = createSignal(false);
  const [assigneeFilter, setAssigneeFilter] = createSignal<string[]>([]);
  const [inboxFilter, setInboxFilter] = createSignal<string[] | undefined>();
  const [readFilter, setReadFilter] =
    createSignal<
      FixtureSoupViewContext['readFilter'] extends () => infer T ? T : never
    >('all');

  const soupViewContext: FixtureSoupViewContext = {
    extensions: undefined,
    soup,
    initialize: () => {},
    isKeptSearchRow: () => false,
    source: {
      error: () => null,
      data: () => [],
      deferRowInteractions: () => false,
      cachedMail: () => false,
      hasData: () => true,
      isLoading: () => false,
      isPlaceholderData: () => false,
      isFetching: () => false,
      isFetchingNextPage: () => false,
      hasNextPage: () => false,
      stoppedShort: () => false,
      readingOn: () => false,
      readScope: () => '',
      fetchNextPage: async () => {},
      refresh: async () => {},
    },
    searchText,
    typedSearch: () => false,
    searchAwaitingInput: () => false,
    setSearchText,
    searchBindings,
    setSearchBindings,
    searchPaused,
    setSearchPaused,
    featuredIds: () => [],
    moreChatCount: () => 0,
    shownChatIds: () => [],
    provideOperatorLookup: () => {},
    searchOperatorLookup: () => undefined,
    focusSearchField: () => {},
    provideSearchFieldFocus: () => {},
    showMoreChats: () => '',
    hideMoreChats: () => {},
    items: () => [],
    rows: () => [],
    isSearchServiceLoading: () => false,
    isLocalSearchSettling: () => false,
    queryFilters,
    restorePersistedQueryFilters: () => false,
    restorePersistedPredicates: () => false,
    tagFilter: {
      settled: () => true,
      loading: () => false,
      listedAt: () => 0,
      definitionIds: () => new Set(),
      hasTags: () => false,
      tagSets: () => [],
      options: () => [],
      optionsById: () => new Map(),
      defByOption: () => new Map(),
      activeIds: () => [],
      onChange: () => {},
    },
    filterByTag: () => {},
    assigneeFilter,
    setAssigneeFilter,
    inboxFilter,
    setInboxFilter,
    activeTab,
    setActiveTab,
    clientSort: () => soup.sort.active(),
    getPersistedActiveTab: () => undefined,
    readFilter,
    setReadFilter,
    groupByField: () => undefined,
    fetchNextGroupPage: async () => {},
    isFetchingGroupPage: () => false,
    hasNextGroupPage: () => false,
    groupPageError: () => null,
  };

  const workspace = createCrmWorkspaceWithDeps<FixtureSoupViewContext>(
    {
      userId: () => 'user-1',
      isTeamAdmin: () => () => false,
      createTeamSource: () => ({
        isPending: false,
        isLoading: false,
        isSuccess: true,
        isError: false,
        data: { team: { id: 'team-1', crm_enabled: true }, members: [] },
        refetch: async () => undefined,
      }),
    },
    route,
    undefined,
    {
      soup,
      panel: {
        splitHotkeyScope: 'functional-crm-sort',
        isPanelActive: () => true,
        panelRef,
        handle,
      },
      persistFilters: () => false,
      createSoupView: () => ({ context: soupViewContext, rows: () => [] }),
      sortPref,
      openTeamSettings: () => {},
      openCompany: () => {},
    }
  );

  const applyView = createApplyCrmView({
    setActiveTab: workspace.context.setActiveTab,
    replaceFilters: () => {},
    replacePredicates: () => {},
    setSearchText: () => {},
    setSort: (entries) =>
      soup.sort.setAll(entries as Parameters<typeof soup.sort.setAll>[0]),
  });

  const [savedView, setSavedView] = createSignal<CrmViewConfig | undefined>();
  const [drawerOpen, setDrawerOpen] = createSignal(false);
  const peopleActive = () => workspace.context.activeTab() === 'people';
  const phoneSortOptions = () =>
    peopleActive() ? CRM_PEOPLE_SORT_OPTIONS : CRM_COMPANY_SORT_OPTIONS;

  const sortedNames = createMemo(() => {
    const compare = soup.sort.active()[0]?.fn;
    const rows = peopleActive() ? PEOPLE : COMPANIES;
    return (compare ? [...rows].sort(compare) : rows).map((row) => row.name);
  });

  return (
    <SplitPanelContext.Provider
      value={{
        handle,
        splitHotkeyScope: 'functional-crm-sort',
        isPanelActive: () => true,
        panelRef,
        panelSize: { width: window.innerWidth, height: window.innerHeight },
        contentOffsetTop: offset,
        setContentOffsetTop: setOffset,
        bottomPanel: () => undefined,
        registerBottomPanel: () => () => {},
        layoutRefs: refs,
        mobileHeaderOwner: createSignal<symbol>(),
        titleFileMenuRef: titleRef,
        setTitleFileMenuRef: setTitleRef,
        titleFileMenuTrigger: titleTrigger,
        setTitleFileMenuTrigger: setTitleTrigger,
        titleFileMenuActions: titleActions,
        setTitleFileMenuActions: setTitleActions,
        replaceOwnedSlot: slots.replace,
        headerCollapser: collapse.collapser,
        toolbarCollapser: collapse.collapser,
      }}
    >
      <SoupViewStateProvider state={workspace.state}>
        <CrmWorkspaceProvider value={workspace.context}>
          <main
            ref={setPanelRef}
            class="flex h-screen flex-col bg-surface text-ink"
          >
            <ListHeader
              title={<span>{peopleActive() ? 'People' : 'Companies'}</span>}
            >
              <Show
                when={!phoneMode}
                fallback={
                  <FilterDrawer
                    inline
                    open={drawerOpen()}
                    onOpenChange={setDrawerOpen}
                    activeCount={0}
                    onClear={() => soup.sort.setAll(['updated_at'])}
                  >
                    <MobileDrawer.Label id="sort-section-label">
                      Sort
                    </MobileDrawer.Label>
                    <MobileDrawer.Section
                      role="radiogroup"
                      aria-labelledby="sort-section-label"
                    >
                      <For each={phoneSortOptions()}>
                        {(option) => (
                          <FilterDrawer.Option
                            selectionMode="single"
                            checked={isSortOptionActive(
                              soup.sort.active()[0],
                              option
                            )}
                            onChange={() =>
                              soup.sort.setAll([sortOptionToEntry(option)])
                            }
                            icon={option.icon?.()}
                          >
                            {option.label}
                          </FilterDrawer.Option>
                        )}
                      </For>
                    </MobileDrawer.Section>
                  </FilterDrawer>
                }
              >
                <HeaderActionGroup
                  label={
                    peopleActive()
                      ? 'People view options'
                      : 'Company view options'
                  }
                  size="md"
                >
                  <SoupViewContextSort grouped />
                </HeaderActionGroup>
              </Show>
              <Button
                size="sm"
                variant="ghost"
                onClick={() =>
                  workspace.context.setActiveTab(
                    peopleActive() ? 'active' : 'people'
                  )
                }
              >
                {peopleActive() ? 'Show Companies' : 'Show People'}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() =>
                  setSavedView({
                    kind: 'crm',
                    activeTab: workspace.context.activeTab(),
                    sort: soup.sort.serialize(),
                  })
                }
              >
                Save view
              </Button>
              <Show when={savedView()}>
                {(view) => (
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => applyView(view())}
                  >
                    Apply saved view
                  </Button>
                )}
              </Show>
            </ListHeader>

            <div ref={setListRef} class="flex flex-1 flex-col">
              <ListLayoutProvider ref={listRef}>
                <Show
                  when={peopleActive()}
                  fallback={<ResponsiveCompanyListHeader />}
                >
                  <ResponsiveContactListHeader />
                </Show>
                <ul aria-label="Sorted records" class="flex flex-col gap-1 p-3">
                  <For each={sortedNames()}>
                    {(name) => <li class="text-sm">{name}</li>}
                  </For>
                </ul>
              </ListLayoutProvider>
            </div>
          </main>
        </CrmWorkspaceProvider>
      </SoupViewStateProvider>
    </SplitPanelContext.Provider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <CrmListSortFixture />, root);
