import type { EntityData } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { SavedSortEntry } from '../next-soup/create-sort-state';
import {
  createSoupState,
  type SoupState,
} from '../next-soup/create-soup-state';
import { createQueryStore } from '../next-soup/filters/filter-store/query-store';
import { getViewPreset } from '../next-soup/sidebar/soup-filter-presets';
import type { CrmRoute } from './context/workspace-context';
import { pipelineTab } from './core/navigation';
import type { CrmRecordRef } from './core/record';
import type { CrmViewConfig } from './core/saved-view';
import { createApplyCrmView } from './primitives/apply-view';
import {
  type CrmWorkspaceSoupContext,
  createCrmWorkspaceWithDeps,
} from './workspace-adapter';

function createWorkspaceHarness(
  initialTab = 'active',
  options: {
    initialSortPref?: SavedSortEntry[];
    sharedView?: CrmViewConfig;
    soup?: SoupState;
    isAdmin?: boolean;
  } = {}
) {
  const [tab, setTabSignal] = createSignal(initialTab);
  const [records, setRecords] = createSignal<readonly CrmRecordRef[]>([]);
  const tabHistory: Array<{ tab: string; replace?: boolean }> = [];
  const route: CrmRoute = {
    tab,
    setTab(next, options) {
      tabHistory.push({ tab: next, replace: options?.replace });
      setTabSignal(next);
    },
    records,
    section: () => undefined,
    commentTarget: () => undefined,
    open(trail) {
      setRecords(trail);
    },
    openMerged() {},
    setSection() {},
    item: () => undefined,
    openItem: () => false,
    closeItem() {},
    close() {
      setRecords([]);
    },
  };

  let dispose!: () => void;
  let underlyingContext!: CrmWorkspaceSoupContext;
  let readSortPref!: () => SavedSortEntry[];
  const result = createRoot((d) => {
    dispose = d;
    const soup = options.soup ?? createSoupState();
    const [sortPref, setSortPref] = createSignal<SavedSortEntry[]>(
      options.initialSortPref ?? []
    );
    readSortPref = sortPref;
    const workspace = createCrmWorkspaceWithDeps(
      {
        userId: () => 'user-1',
        isTeamAdmin: () => () => options.isAdmin ?? false,
        createTeamSource: () => ({
          isPending: false,
          isLoading: false,
          isSuccess: true,
          isError: false,
          data: {
            team: {
              id: 'team-1',
              crm_enabled: true,
            },
            members: [],
          },
          refetch: async () => undefined,
        }),
      },
      route,
      options.sharedView,
      {
        soup,
        panel: {
          splitHotkeyScope: 'split-0',
          isPanelActive: () => true,
          panelRef: () => null,
          handle: {
            currentEntryState: () => undefined,
            setDisplayName: () => {},
            captureEntryState: () => {},
          },
        },
        persistFilters: () => false,
        createSoupView: ({ soup: viewSoup }) => {
          const queryFilters = createQueryStore();
          const [activeTab, setActiveTab] = createSignal<string | undefined>(
            undefined
          );
          const [searchText, setSearchText] = createSignal('');
          const context: CrmWorkspaceSoupContext = {
            soup: viewSoup,
            source: {
              error: () => null,
              data: () => [],
              isLoading: () => false,
              isFetching: () => false,
              hasNextPage: () => false,
              fetchNextPage: async () => {},
            },
            queryFilters,
            searchText,
            setSearchText,
            activeTab,
            setActiveTab,
            initialize: (options) => {
              if (options?.initialQuery) {
                queryFilters.replace(options.initialQuery);
              }
              if (options?.initialClientFilters) {
                viewSoup.predicates.set(options.initialClientFilters);
              }
            },
          };
          underlyingContext = context;
          return { context, rows: () => [] };
        },
        sortPref: [sortPref, setSortPref],
        openTeamSettings: () => {},
        openCompany: () => {},
      }
    );
    return workspace;
  });

  return {
    workspace: result,
    underlyingContext,
    route,
    setTabSignal,
    tabHistory,
    sortPref: readSortPref,
    dispose,
  };
}

describe('createCrmWorkspace tab switching', () => {
  it('switches between Companies, People, and pipelines after a fresh load', () => {
    const { workspace, route, tabHistory, dispose } =
      createWorkspaceHarness('active');
    try {
      expect(workspace.context.activeTab()).toBe('active');
      expect(route.tab()).toBe('active');

      const apply = createApplyCrmView({
        setActiveTab: workspace.context.setActiveTab,
        replaceFilters: (filters) =>
          workspace.context.queryFilters.replace(filters ?? null),
        replacePredicates: workspace.context.soup.predicates.set,
        setSearchText: workspace.context.setSearchText,
        setSort: (ids) =>
          workspace.context.soup.sort.setAll(
            ids as Parameters<typeof workspace.context.soup.sort.setAll>[0]
          ),
      });

      // Sidebar switch: Companies -> People
      const peoplePreset = getViewPreset('companies', 'people');
      apply(
        {
          kind: 'crm',
          activeTab: 'people',
          filters: peoplePreset?.filters,
          clientFilters: peoplePreset?.clientFilters,
        },
        { keepSort: true }
      );
      expect(workspace.context.activeTab()).toBe('people');
      expect(route.tab()).toBe('people');

      // Sidebar switch: People -> Pipeline A -> Pipeline B -> Companies
      const salesPipeline = pipelineTab('sales');
      const partnersPipeline = pipelineTab('partners');
      workspace.context.setActiveTab(salesPipeline);
      expect(workspace.context.activeTab()).toBe(salesPipeline);
      expect(route.tab()).toBe(salesPipeline);

      workspace.context.setActiveTab(partnersPipeline);
      expect(workspace.context.activeTab()).toBe(partnersPipeline);
      expect(route.tab()).toBe(partnersPipeline);

      workspace.context.setActiveTab('active');
      expect(workspace.context.activeTab()).toBe('active');
      expect(route.tab()).toBe('active');

      expect(tabHistory).toEqual([
        { tab: 'people', replace: false },
        { tab: salesPipeline, replace: false },
        { tab: partnersPipeline, replace: false },
        { tab: 'active', replace: false },
      ]);
    } finally {
      dispose();
    }
  });

  it('keeps SoupViewStateProvider context separate from the underlying setter', () => {
    const { workspace, underlyingContext, route, tabHistory, dispose } =
      createWorkspaceHarness('active');
    try {
      expect(workspace.state.context).not.toBe(underlyingContext);
      expect(workspace.state.context.setActiveTab).not.toBe(
        underlyingContext.setActiveTab
      );

      // Switching via the SoupViewStateProvider context also syncs the route without recursing.
      workspace.state.context.setActiveTab('people');
      expect(workspace.context.activeTab()).toBe('people');
      expect(route.tab()).toBe('people');

      workspace.withReplaceHistory(() => {
        workspace.state.context.setActiveTab(pipelineTab('deals'));
      });
      expect(workspace.context.activeTab()).toBe(pipelineTab('deals'));
      expect(route.tab()).toBe(pipelineTab('deals'));

      workspace.context.setActiveTab((prev) =>
        prev === pipelineTab('deals') ? 'active' : 'people'
      );
      expect(workspace.context.activeTab()).toBe('active');
      expect(route.tab()).toBe('active');
      expect(tabHistory).toEqual([
        { tab: 'people', replace: false },
        { tab: pipelineTab('deals'), replace: true },
        { tab: 'active', replace: false },
      ]);
    } finally {
      dispose();
    }
  });

  it('syncs route-driven tab transitions without recursing', () => {
    const { workspace, setTabSignal, tabHistory, dispose } =
      createWorkspaceHarness('active');
    try {
      // Navigating from Companies to a newly created contact updates route.tab to "people".
      setTabSignal('people');
      expect(workspace.context.activeTab()).toBe('people');
      expect(
        workspace.context.queryFilters.state.include.crmContactHidden
      ).toBe(false);

      // Navigating to a pipeline route and back to Companies (e.g. creating a company from People).
      setTabSignal(pipelineTab('sales'));
      expect(workspace.context.activeTab()).toBe(pipelineTab('sales'));

      setTabSignal('active');
      expect(workspace.context.activeTab()).toBe('active');
      expect(
        workspace.context.queryFilters.state.include.crmCompanyHidden
      ).toBe(false);

      // Route-driven sync updates Soup locally without pushing route.setTab back (which closes records).
      expect(tabHistory).toEqual([]);
    } finally {
      dispose();
    }
  });
});

const company = (id: string): EntityData => ({
  id,
  type: 'document',
  name: `Company ${id}`,
  ownerId: 'user-1',
  updatedAt: new Date(),
});

describe('createCrmWorkspace selection', () => {
  it('clears the selection when Customers is left and when it mounts again', () => {
    const soup = createRoot(() => createSoupState());
    const first = createWorkspaceHarness('people', { soup, isAdmin: true });
    first.workspace.context.peopleVisibility.setShowRemoved(true);
    soup.selection.set([company('archived-person')]);
    first.dispose();
    expect(soup.selection.count()).toBe(0);

    soup.selection.set([company('from-another-view')]);
    const second = createWorkspaceHarness('people', { soup, isAdmin: true });
    expect(soup.selection.count()).toBe(0);
    second.dispose();
  });

  it('keeps the selection while its list stays and clears it when the tab or Visible/Archived changes', () => {
    const soup = createRoot(() => createSoupState());
    const harness = createWorkspaceHarness('active', { soup, isAdmin: true });
    const { context } = harness.workspace;
    soup.selection.set([company('a'), company('b')]);

    harness.route.open([{ type: 'company', id: 'a', name: 'Company a' }]);
    harness.route.close();
    expect(soup.selection.count()).toBe(2);

    context.peopleVisibility.setShowRemoved(true);
    expect(soup.selection.count()).toBe(0);

    soup.selection.set([company('c')]);
    context.setActiveTab('people');
    expect(soup.selection.count()).toBe(0);
    harness.dispose();
  });
});

describe('createCrmWorkspace sort persistence', () => {
  it('saves and restores reversed sort direction across reloads', () => {
    const first = createWorkspaceHarness('active');
    let savedPref: SavedSortEntry[];
    try {
      first.workspace.context.soup.sort.setAll(['name']);
      first.workspace.context.soup.sort.flip('name');
      savedPref = first.sortPref();
      expect(savedPref).toEqual([{ id: 'name', reversed: true }]);
    } finally {
      first.dispose();
    }

    const reloaded = createWorkspaceHarness('active', {
      initialSortPref: savedPref,
    });
    try {
      expect(
        reloaded.workspace.context.soup.sort
          .active()
          .map(({ id, reversed }) => ({ id, reversed: reversed === true }))
      ).toEqual([{ id: 'name', reversed: true }]);
    } finally {
      reloaded.dispose();
    }
  });

  it('restores legacy ids-only sort preferences in natural order', () => {
    const legacy = createWorkspaceHarness('active', {
      initialSortPref: ['name'],
    });
    try {
      expect(
        legacy.workspace.context.soup.sort
          .active()
          .map(({ id, reversed }) => ({ id, reversed: reversed === true }))
      ).toEqual([{ id: 'name', reversed: false }]);
    } finally {
      legacy.dispose();
    }

    const unknown = createWorkspaceHarness('active', {
      initialSortPref: ['obsolete'],
    });
    try {
      expect(
        unknown.workspace.context.soup.sort
          .active()
          .map(({ id, reversed }) => ({ id, reversed: reversed === true }))
      ).toEqual([{ id: 'updated_at', reversed: false }]);
    } finally {
      unknown.dispose();
    }
  });

  it('restores sort direction from a shared view, including legacy ids-only views', () => {
    const reversedShared = createWorkspaceHarness('active', {
      sharedView: {
        kind: 'crm',
        sort: [{ id: 'name', reversed: true }],
      },
    });
    try {
      expect(
        reversedShared.workspace.context.soup.sort
          .active()
          .map(({ id, reversed }) => ({ id, reversed: reversed === true }))
      ).toEqual([{ id: 'name', reversed: true }]);
    } finally {
      reversedShared.dispose();
    }

    const legacyShared = createWorkspaceHarness('active', {
      sharedView: {
        kind: 'crm',
        sort: ['name'],
      },
    });
    try {
      expect(
        legacyShared.workspace.context.soup.sort
          .active()
          .map(({ id, reversed }) => ({ id, reversed: reversed === true }))
      ).toEqual([{ id: 'name', reversed: false }]);
    } finally {
      legacyShared.dispose();
    }
  });
});
