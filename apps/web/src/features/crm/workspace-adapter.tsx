import { usePreference } from '@app/preferences/use-preference';
import type { SplitHandle } from '@components/app/split-layout/layoutManager';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { useSettingsState } from '@core/constant/SettingsState';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  createRenderEffect,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import type { SavedSortEntry } from '../next-soup/create-sort-state';
import type { SoupRow, SoupState } from '../next-soup/create-soup-state';
import type { Query } from '../next-soup/filters/filter-store';
import type { SetPredicatesInput } from '../next-soup/filters/filter-store/predicates-store';
import {
  getViewPreset,
  VIEW_TAB_PRESETS,
} from '../next-soup/sidebar/soup-filter-presets';
import { useSoup } from '../next-soup/soup-context';
import { createSoupViewState } from '../next-soup/soup-view/soup-view-context';
import { useSoupFilterPersistence } from '../next-soup/use-soup-filter-persistence';
import { openEntityInSplitFromUnifiedList } from '../next-soup/utils';
import type { CrmContext } from './context/crm-context';
import type { CrmRoute, CrmWorkspace } from './context/workspace-context';
import type { CrmViewConfig } from './core/saved-view';
import {
  createCompanySearch,
  legacySearchFilter,
  refusesCompanySearch,
} from './primitives/company-search';
import {
  bindPeopleVisibility,
  createPeopleVisibility,
} from './primitives/people-visibility';
import { createSettingsPage } from './primitives/settings-page';

export type CrmWorkspaceSoupContext = Pick<
  CrmWorkspace,
  | 'soup'
  | 'source'
  | 'queryFilters'
  | 'searchText'
  | 'setSearchText'
  | 'activeTab'
  | 'setActiveTab'
> &
  Pick<ReturnType<typeof createSoupViewState>['context'], 'initialize'>;

type CrmWorkspaceDeps<TContext extends CrmWorkspaceSoupContext> = {
  soup: SoupState;
  panel: {
    splitHotkeyScope: string;
    isPanelActive: Accessor<boolean>;
    panelRef: Accessor<HTMLElement | null>;
    handle: Pick<
      SplitHandle,
      'currentEntryState' | 'setDisplayName' | 'captureEntryState'
    >;
  };
  persistFilters: Accessor<boolean>;
  createSoupView: (args: {
    filterPersistence: Accessor<boolean>;
    soup: SoupState;
    extensions: {
      filterContext: () => { crmRemovedPeopleTeamId: string | undefined };
    };
  }) => { context: TContext; rows: Accessor<SoupRow[]> };
  sortPref: readonly [
    Accessor<SavedSortEntry[]>,
    (entries: SavedSortEntry[]) => void,
  ];
  openTeamSettings: () => void;
  openCompany: (entity: EntityData, newSplit: boolean) => void;
};

export function createCrmWorkspaceWithDeps<
  TContext extends CrmWorkspaceSoupContext,
>(
  crm: Pick<CrmContext, 'createTeamSource' | 'isTeamAdmin' | 'userId'>,
  route: CrmRoute,
  sharedView: CrmViewConfig | undefined,
  deps: CrmWorkspaceDeps<TContext>
) {
  const { soup, panel } = deps;
  const team = crm.createTeamSource();
  const isAdmin = crm.isTeamAdmin();
  const peopleVisibility = createPeopleVisibility({
    userId: crm.userId,
    teamId: () =>
      !team.isPending && team.data?.team.crm_enabled
        ? team.data.team.id
        : undefined,
    isAdmin,
    activeTab: route.tab,
  });
  const state = deps.createSoupView({
    filterPersistence: deps.persistFilters,
    soup,
    extensions: {
      filterContext: () => ({
        crmRemovedPeopleTeamId: peopleVisibility.removedTeamId(),
      }),
    },
  });
  const soupView = state.context;
  const setSoupActiveTab = soupView.setActiveTab;
  const companySearch = createCompanySearch({
    filters: soupView.queryFilters,
    searchService: soupView.setSearchText,
  });
  createEffect(() => {
    if (refusesCompanySearch(soupView.source.error())) {
      companySearch.fallBackToSearchService();
    }
  });
  const preset = getViewPreset('companies');
  const initialUrlTab = untrack(() => {
    const tab = route.tab();
    return tab !== VIEW_TAB_PRESETS.companies.default ? tab : undefined;
  });
  // A record link names its list; nothing may move it off the record.
  const initialRecordOpen = untrack(
    () => route.records().length > 0 || !!route.item()
  );
  const initialTabPreset =
    initialUrlTab && initialUrlTab in VIEW_TAB_PRESETS.companies.tabs
      ? getViewPreset('companies', initialUrlTab)
      : undefined;
  const entryState = panel.handle.currentEntryState();

  const persistedFilters = entryState?.['search.filters'] as Query | undefined;

  const persistedPredicates = entryState?.['search.predicates'] as
    | SetPredicatesInput<string>
    | undefined;

  const persistedSearchText = entryState?.['search.text'] as string | undefined;

  const persistedActiveTab = entryState?.['soup.tab'] as string | undefined;

  const [sortPref, setSortPref] = deps.sortPref;
  const initialCrmView = sharedView;

  // A default saved view only applies to a fresh Customers entry. Restored
  // entries, share links, record links, and an explicit URL tab keep their own state.
  const applyDefaultCrmView =
    initialCrmView === undefined &&
    initialUrlTab === undefined &&
    !initialRecordOpen &&
    persistedFilters === undefined &&
    persistedPredicates === undefined;

  const fallbackPreset = initialTabPreset ?? preset;
  const initialActiveTab = initialRecordOpen
    ? untrack(route.tab)
    : (initialCrmView?.activeTab ??
      initialUrlTab ??
      persistedActiveTab ??
      VIEW_TAB_PRESETS.companies.default);

  // Restore before child controls mount; shared links take precedence over storage.
  let init = false;
  createRenderEffect(() => {
    if (init) return;
    init = true;
    batch(() => {
      soupView.initialize({
        initialQuery: initialCrmView
          ? (initialCrmView.filters as Query | undefined)
          : (persistedFilters ?? fallbackPreset?.filters),
        initialClientFilters: initialCrmView
          ? (initialCrmView.clientFilters ?? {})
          : (persistedPredicates ?? fallbackPreset?.clientFilters),
        initialSearchText: '',
        preferInitialFilters:
          initialCrmView !== undefined || initialTabPreset !== undefined,
      });
      const legacy = legacySearchFilter(
        initialActiveTab,
        initialCrmView ? initialCrmView.searchText : persistedSearchText
      );
      const include = untrack(() => soupView.queryFilters.state.include);
      if (legacy.crmContactSearch && !include.crmContactSearch) {
        soupView.queryFilters.set({
          include: { crmContactSearch: legacy.crmContactSearch },
        });
      }
      const restoredSearch =
        include.crmCompanySearch ?? legacy.crmCompanySearch;
      if (restoredSearch) companySearch.restore(restoredSearch);

      const storedSort = sortPref();
      const sortEntries =
        initialCrmView?.sort ?? (Array.isArray(storedSort) ? storedSort : []);
      const initialSort = sortEntries.length > 0 ? sortEntries : ['updated_at'];

      soup.sort.setAll(initialSort as Parameters<typeof soup.sort.setAll>[0]);
      if (soup.sort.active().length === 0) {
        soup.sort.setAll(['updated_at']);
      }

      setSoupActiveTab(initialActiveTab);
      if (initialActiveTab !== untrack(route.tab)) {
        route.setTab(initialActiveTab, { replace: true });
      }
    });
  });

  createEffect(
    on(
      route.tab,
      (urlTab) => {
        const target = urlTab || VIEW_TAB_PRESETS.companies.default;
        const current =
          untrack(soupView.activeTab) ?? VIEW_TAB_PRESETS.companies.default;
        if (target === current) return;
        batch(() => {
          setSoupActiveTab(target);
          if (target in VIEW_TAB_PRESETS.companies.tabs) {
            const tabPreset = getViewPreset('companies', target);
            if (tabPreset) {
              soupView.queryFilters.replace(tabPreset.filters);
              soup.predicates.set(tabPreset.clientFilters);
            }
          }
        });
      },
      { defer: true }
    )
  );

  createEffect(() => {
    panel.handle.setDisplayName('Customers');
  });

  // Bridge live soup sort state back to preferences. `defer: true` skips the
  // initial run on mount, so we only write when the user actually changes it.
  createEffect(
    on(
      () => soup.sort.serialize(),
      (entries) => setSortPref(entries),
      { defer: true }
    )
  );

  let replaceNextTab = false;
  const withReplaceHistory = (apply: () => void) => {
    replaceNextTab = true;
    try {
      apply();
    } finally {
      replaceNextTab = false;
    }
  };
  const setActiveTab = (
    next?: string | ((prev: string | undefined) => string | undefined)
  ) => {
    const previous =
      untrack(soupView.activeTab) ?? VIEW_TAB_PRESETS.companies.default;
    const resolved = setSoupActiveTab(next);
    const target =
      (typeof next === 'function' ? resolved : next) ??
      VIEW_TAB_PRESETS.companies.default;
    if (target !== untrack(route.tab)) {
      route.setTab(target, { replace: replaceNextTab || target === previous });
    }
    return resolved;
  };
  // Setter<string | undefined> has a zero-argument overload a wrapper cannot match.
  const wrappedSetActiveTab = setActiveTab as CrmWorkspace['setActiveTab'];
  // Keep SoupViewStateProvider's context separate from soupView so wrapping
  // setActiveTab never overwrites the underlying setter it delegates to.
  const providerState = {
    ...state,
    context: {
      ...soupView,
      setActiveTab: wrappedSetActiveTab,
    },
  };

  const settings = createSettingsPage(() =>
    [
      route.tab(),
      ...route.records().map((record) => `${record.type}:${record.id}`),
      route.section() ?? '',
      route.commentTarget()?.seek ?? '',
    ].join(' ')
  );
  bindPeopleVisibility(peopleVisibility, soupView);
  // Every tab shares one selection, but a selection belongs to the list it was made in.
  // The selection lives on the split and outlasts this view, so it is cleared
  // when the view mounts and when it goes away, too.
  const selectionList = createMemo(
    () =>
      `${soupView.activeTab() ?? VIEW_TAB_PRESETS.companies.default}:${peopleVisibility.showRemoved()}`
  );
  soup.selection.clear();
  onCleanup(() => soup.selection.clear());
  createEffect(
    on(selectionList, () => soup.selection.clear(), { defer: true })
  );
  const context: CrmWorkspace = {
    ...soupView,
    // Companies search through the CRM listing, never the search service.
    searchText: companySearch.text,
    setSearchText: companySearch.set,
    peopleVisibility,
    setActiveTab: wrappedSetActiveTab,
    withReplaceHistory,
    host: {
      scopeId: panel.splitHotkeyScope,
      isActive: panel.isPanelActive,
      focus: () => panel.panelRef()?.focus(),
      captureEntryState: () => panel.handle.captureEntryState(),
      openCompany: deps.openCompany,
      settings: {
        ...settings,
        open: () => {
          // The list unmounts; its entry keeps the scroll position for the return.
          panel.handle.captureEntryState();
          settings.open();
        },
      },
      openTeamSettings: deps.openTeamSettings,
      record: route,
    },
  };
  return {
    state: providerState,
    context,
    applyDefaultCrmView,
    withReplaceHistory,
  };
}

export function createCrmWorkspace(
  crm: CrmContext,
  route: CrmRoute,
  sharedView?: CrmViewConfig
) {
  const soup = useSoup();
  const panel = useSplitPanelOrThrow();
  const [persistFilters] = useSoupFilterPersistence();
  const sortPref = usePreference<SavedSortEntry[]>(
    'macro:pref:soup:companies:sort',
    {
      default: [],
    }
  );
  const { openSettings } = useSettingsState();
  return createCrmWorkspaceWithDeps(crm, route, sharedView, {
    soup,
    panel,
    persistFilters,
    createSoupView: createSoupViewState,
    sortPref,
    openTeamSettings: () => openSettings('Team'),
    openCompany: (entity, newSplit) => {
      fireAndForget(
        openEntityInSplitFromUnifiedList(entity, {
          openInNewSplit: newSplit,
          splitHandle: panel.handle,
          referredFrom: 'companies',
        }),
        'open-entity-in-split'
      );
    },
  });
}
