import { NIL_UUID, type TagFacetContext } from '@app/features/soup/filters';
import type { EntityData } from '@entity';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import type { SoupItemsQueryOptions } from '@queries/soup/items';
import { type Accessor, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { DriveSelection } from '../context/drive-source';
import { driveInputCases } from './drive-input-cases.fixtures';
import {
  buildDriveCatalogSearchInput,
  buildDriveSidebarDatabasesInput,
  buildDriveSoupInput,
} from './drive-query';
import {
  createSidebarDatabases,
  type ReadSidebarDatabases,
} from './drive-sidebar-source';

const facetContext: TagFacetContext = {
  tagPropertyDefinitionByOptionId: new Map([['urgent', 'tag-definition']]),
};

const selection: DriveSelection = {
  location: { kind: 'tab', tab: 'owned' },
  scope: 'default',
  sort: 'updated_at',
  search: '',
  facets: {},
};

type Tree = Record<string, unknown>;
const lit = (literal: Record<string, unknown>): Tree => ({ literal });
const and = (...trees: Tree[]) =>
  trees.reduce((left, right) => ({ and: { left, right } }));
const not = (tree: Tree): Tree => ({ not: tree });
const NOT_TASK = not(lit({ subType: 'TASK' }));

function request(
  selected: DriveSelection = selection,
  userId: string | null = 'me'
) {
  return buildDriveSoupInput({
    selection: selected,
    userId: userId ?? undefined,
    facetContext,
  });
}

describe('buildDriveSoupInput', () => {
  it('sends the first page and input key each Drive list sent before, beside its databases and forms', () => {
    const cases = Object.entries(driveInputCases());
    expect(cases.length).toBeGreaterThan(100);
    for (const [name, options] of cases) {
      // The recorded pages predate Drive reading databases and forms from
      // Soup; every other target must still match them.
      const {
        databaseFilter: _databases,
        formFilter: _forms,
        ...filters
      } = buildDriveSoupInput(options).filters ?? {};
      const input = { ...buildDriveSoupInput(options), filters };
      expect(firstPageRecord(input), name).toEqual(recordedFirstPage(name));
    }
  });

  describe('databases and forms', () => {
    const INCLUDE = lit({ include: true });
    const catalog = (
      selected: DriveSelection,
      userId: string | null = 'me'
    ) => {
      const { filters } = request(selected, userId);
      return {
        databases: filters?.databaseFilter,
        forms: filters?.formFilter,
      };
    };

    it("lists the viewer's own in My files and every one under All", () => {
      const owned = and(INCLUDE, lit({ owner: 'me' }));
      expect(catalog(selection)).toEqual({ databases: owned, forms: owned });
      expect(catalog({ ...selection, scope: 'all' })).toEqual({
        databases: INCLUDE,
        forms: INCLUDE,
      });
    });

    it("lists others' in Shared with me and a folder's own in a folder", () => {
      const shared = and(INCLUDE, not(lit({ owner: 'me' })));
      expect(
        catalog({ ...selection, location: { kind: 'tab', tab: 'shared' } })
      ).toEqual({ databases: shared, forms: shared });

      const filed = and(INCLUDE, lit({ projectId: 'folder' }));
      expect(
        catalog({ ...selection, location: { kind: 'folder', id: 'folder' } })
      ).toEqual({ databases: filed, forms: filed });
    });

    it('lists none in Recent, attachments, the root, or signed out', () => {
      const none = { databases: undefined, forms: undefined };
      expect(
        catalog({ ...selection, location: { kind: 'tab', tab: 'recent' } })
      ).toEqual(none);
      expect(catalog({ ...selection, scope: 'attachments' })).toEqual(none);
      expect(
        catalog({ ...selection, location: { kind: 'folder', id: null } })
      ).toEqual(none);
      expect(catalog(selection, null)).toEqual(none);
    });

    it('follows the type and creator facets', () => {
      expect(catalog({ ...selection, facets: { type: ['database'] } })).toEqual(
        { databases: and(INCLUDE, lit({ owner: 'me' })), forms: undefined }
      );
      expect(
        catalog({ ...selection, facets: { type: ['doc-markdown'] } })
      ).toEqual({ databases: undefined, forms: undefined });

      const byCreators = catalog({
        ...selection,
        scope: 'all',
        facets: { 'created-by': ['ann', 'bo'] },
      });
      expect(byCreators.databases).toEqual({
        and: {
          left: INCLUDE,
          right: {
            or: { left: lit({ owner: 'ann' }), right: lit({ owner: 'bo' }) },
          },
        },
      });
    });

    it("reads a location's databases and forms A to Z for search", () => {
      const folder: DriveSelection = {
        ...selection,
        search: 'board',
        location: { kind: 'folder', id: 'folder' },
      };
      const input = buildDriveCatalogSearchInput({
        selection: folder,
        userId: 'me',
        facetContext,
      });
      const filed = and(INCLUDE, lit({ projectId: 'folder' }));
      expect(input?.sortMethod).toBe('NAME');
      expect(input?.limit).toBe(500);
      expect(input?.filters?.databaseFilter).toEqual(filed);
      expect(input?.filters?.formFilter).toEqual(filed);
      expect(input?.filters?.documentFilter).toEqual(lit({ id: NIL_UUID }));
      expect(
        buildDriveCatalogSearchInput({
          selection: { ...selection, location: { kind: 'tab', tab: 'recent' } },
          userId: 'me',
          facetContext,
        })
      ).toBeUndefined();
    });

    it('lists every database A to Z for the sidebar, and nothing else', () => {
      const { filters, ...page } = buildDriveSidebarDatabasesInput();
      expect(page).toEqual({
        limit: 500,
        expand: true,
        sortMethod: 'NAME',
        sortDirection: 'ASC',
      });
      expect(filters?.databaseFilter).toEqual(INCLUDE);
      expect(filters?.formFilter).toBeUndefined();
      expect(filters?.documentFilter).toEqual(lit({ id: NIL_UUID }));
    });
  });

  it('builds the owned/default document scope and page order', () => {
    const { filters, ...page } = request();

    expect(page).toEqual({
      limit: 100,
      expand: true,
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
    });
    expect(filters?.documentFilter).toEqual(
      and(NOT_TASK, lit({ isEmailAttachment: false }), lit({ owner: 'me' }))
    );
    expect(filters?.emailFilter).toEqual({
      tree: lit({ threadId: NIL_UUID }),
    });
    expect(filters?.chatFilter).toEqual(lit({ chatId: NIL_UUID }));
    expect(filters?.projectFilter).toEqual(lit({ projectId: NIL_UUID }));
  });

  it('drops owned scoping outside default and maps attachment scope', () => {
    const all = request({ ...selection, scope: 'all' });
    expect(all.filters?.documentFilter).toEqual(NOT_TASK);

    const attachments = request({ ...selection, scope: 'attachments' });
    expect(attachments.filters?.documentFilter).toEqual(
      and(NOT_TASK, lit({ isEmailAttachment: true }))
    );
  });

  it('keeps shared exclusion when a creator facet is selected', () => {
    const shared = request({
      ...selection,
      location: { kind: 'tab', tab: 'shared' },
      facets: { 'created-by': ['creator-1'] },
    });

    expect(shared.filters?.documentFilter).toEqual(
      and(
        NOT_TASK,
        lit({ isEmailAttachment: false }),
        not(lit({ owner: 'me' })),
        lit({ owner: 'creator-1' })
      )
    );
  });

  it('matches nothing for an owner-dependent tab without a user', () => {
    expect(request(selection, null).filters?.documentFilter).toEqual(
      lit({ id: NIL_UUID })
    );
    const shared = request(
      { ...selection, location: { kind: 'tab', tab: 'shared' } },
      null
    );
    expect(shared.filters?.documentFilter).toEqual(lit({ id: NIL_UUID }));
  });

  it('allows only projects at the Drive root', () => {
    const { filters } = request({
      ...selection,
      location: { kind: 'folder', id: null },
    });

    expect(filters?.projectFilter).toBeUndefined();
    expect(filters?.documentFilter).toEqual(lit({ id: NIL_UUID }));
    expect(filters?.chatFilter).toEqual(lit({ chatId: NIL_UUID }));
    expect(filters?.emailFilter).toEqual({
      tree: lit({ threadId: NIL_UUID }),
    });
  });

  it('scopes every supported folder entity type to its parent', () => {
    const folder = request({
      ...selection,
      location: { kind: 'folder', id: 'folder-1' },
    });
    const { filters } = folder;

    expect(filters?.documentFilter).toEqual(lit({ projectId: 'folder-1' }));
    expect(filters?.chatFilter).toEqual(lit({ projectId: 'folder-1' }));
    expect(filters?.projectFilter).toEqual(lit({ projectId: 'folder-1' }));
    expect(filters?.emailFilter).toEqual({
      tree: lit({ projectId: 'folder-1' }),
    });
    expect(folder.emailView).toBe('ALL');
    expect(filters?.channelFilter).toEqual(lit({ channelId: NIL_UUID }));
  });

  it('excludes task documents from folder listings when excludeTasksInFolder is enabled', () => {
    const folder = buildDriveSoupInput({
      selection: {
        ...selection,
        location: { kind: 'folder', id: 'folder-1' },
      },
      userId: 'me',
      facetContext,
      excludeTasksInFolder: true,
    });

    expect(folder.filters?.documentFilter).toEqual(
      and(lit({ projectId: 'folder-1' }), NOT_TASK)
    );
  });

  it('lists files filed into a folder from email, and only those under Email attachments', () => {
    const folder: DriveSelection = {
      ...selection,
      location: { kind: 'folder', id: 'folder-1' },
    };
    const filed = lit({ projectId: 'folder-1' });

    expect(request(folder).filters?.documentFilter).toEqual(filed);
    expect(
      request({ ...folder, scope: 'all' }).filters?.documentFilter
    ).toEqual(filed);
    expect(
      request({ ...folder, scope: 'attachments' }).filters?.documentFilter
    ).toEqual(and(filed, lit({ isEmailAttachment: true })));
    expect(
      request({ ...selection, location: { kind: 'tab', tab: 'recent' } })
        .filters?.documentFilter
    ).toEqual(and(NOT_TASK, lit({ isEmailAttachment: false })));
  });

  it('combines type and tag facets with the base scope', () => {
    const { filters } = request({
      ...selection,
      facets: { type: ['file-pdf'], tags: ['urgent'] },
    });

    expect(JSON.stringify(filters?.documentFilter)).toContain(
      '"fileType":"pdf"'
    );
    expect(filters?.propertiesFilter).toEqual(
      lit({
        propertyDefinitionId: 'tag-definition',
        value: { selectOption: 'urgent' },
      })
    );
  });

  it('orders names ascending and every other sort newest first', () => {
    expect(request({ ...selection, sort: 'name' })).toMatchObject({
      sortMethod: 'NAME',
      sortDirection: 'ASC',
    });
    expect(request({ ...selection, sort: 'created_at' })).toMatchObject({
      sortMethod: 'CREATED_AT',
      sortDirection: 'DESC',
    });
  });

  it('drops the folder email target a name-sorted page cannot return', () => {
    const folder = {
      ...selection,
      location: { kind: 'folder', id: 'folder' },
    } satisfies DriveSelection;

    expect(request(folder).filters?.emailFilter).toEqual({
      tree: lit({ projectId: 'folder' }),
    });

    const byName = request({ ...folder, sort: 'name' });
    expect(byName.filters?.emailFilter).toBeUndefined();
    expect(byName.emailView).toBeUndefined();
    expect(byName.filters?.projectFilter).toEqual(lit({ projectId: 'folder' }));
    expect(byName.filters?.chatFilter).toEqual(lit({ projectId: 'folder' }));
  });

  it('sorts Recent by touch without email or channel trees', () => {
    const recent = request({
      ...selection,
      location: { kind: 'tab', tab: 'recent' },
      facets: { type: ['file-pdf'] },
    });

    expect(recent.sortMethod).toBe('TOUCHED_BY_ME');
    expect(recent.filters?.emailFilter).toBeUndefined();
    expect(recent.filters?.channelFilter).toBeUndefined();
    expect(JSON.stringify(recent.filters?.documentFilter)).toContain(
      '"fileType":"pdf"'
    );
  });

  it('expands agent creator presets on My files across owners only in the redesign', () => {
    const agentSelection: DriveSelection = {
      ...selection,
      facets: { 'created-by': ['__my_agents__'] },
    };
    const agentContext = {
      ...facetContext,
      userId: 'macro|alice@example.com',
      myAgentIds: ['macro|agent-a@example.com', 'macro|agent-b@example.com'],
    };
    const redesign = buildDriveSoupInput({
      selection: agentSelection,
      userId: 'macro|alice@example.com',
      allowCrossOwnerCreatorFilter: true,
      facetContext: agentContext,
    }).filters;

    for (const tree of [
      redesign?.documentFilter,
      redesign?.databaseFilter,
      redesign?.formFilter,
    ]) {
      const json = JSON.stringify(tree);
      expect(json).toContain('macro|agent-a@example.com');
      expect(json).toContain('macro|agent-b@example.com');
      expect(json).not.toContain('macro|alice@example.com');
    }

    // Legacy Drive keeps My files to the viewer's own items.
    const legacy = buildDriveSoupInput({
      selection: { ...selection, facets: { 'created-by': ['creator-1'] } },
      userId: 'macro|alice@example.com',
      facetContext,
    }).filters;
    for (const tree of [legacy?.documentFilter, legacy?.databaseFilter]) {
      const json = JSON.stringify(tree);
      expect(json).toContain('macro|alice@example.com');
      expect(json).toContain('creator-1');
    }
  });

  it('matches no databases or forms when a creator preset names nobody', () => {
    const { filters } = buildDriveSoupInput({
      selection: { ...selection, facets: { 'created-by': ['__my_agents__'] } },
      userId: 'me',
      allowCrossOwnerCreatorFilter: true,
      facetContext: { ...facetContext, userId: 'me', myAgentIds: [] },
    });

    expect(JSON.stringify(filters?.databaseFilter)).toContain(NIL_UUID);
    expect(JSON.stringify(filters?.formFilter)).toContain(NIL_UUID);
  });

  it('compiles Modified presets into Soup updatedAt ranges', () => {
    const { filters } = buildDriveSoupInput({
      selection: { ...selection, facets: { modified: ['last-7-days'] } },
      userId: 'me',
      facetContext: {
        ...facetContext,
        now: new Date('2026-06-15T00:00:00.000Z'),
      },
    });

    expect(JSON.stringify(filters?.documentFilter)).toContain('"updatedAt":');
  });

  it('lists no databases or forms in Starred or Trash', () => {
    for (const tab of ['starred', 'trash'] as const) {
      const { filters } = request({
        ...selection,
        location: { kind: 'tab', tab },
      });
      expect(filters?.databaseFilter).toBeUndefined();
      expect(filters?.formFilter).toBeUndefined();
    }
  });

  it('narrows Shared with me to a share source on every listed kind', () => {
    const shared = (source?: string) =>
      request({
        ...selection,
        location: { kind: 'tab', tab: 'shared' },
        facets: source ? { 'share-source': [source] } : {},
      }).filters;
    const notMine = not(lit({ owner: 'me' }));

    for (const [source, literal] of [
      ['direct', 'DIRECT'],
      ['team_or_channel', 'TEAM_OR_CHANNEL'],
    ] as const) {
      const filters = shared(source);
      expect(filters?.documentFilter, source).toEqual(
        and(
          NOT_TASK,
          lit({ isEmailAttachment: false }),
          notMine,
          lit({ shareSource: literal })
        )
      );
      // Catalog trees chain to the right: `include & (!mine & source)`.
      const catalog = {
        and: {
          left: lit({ include: true }),
          right: and(notMine, lit({ shareSource: literal })),
        },
      };
      expect(filters?.databaseFilter, source).toEqual(catalog);
      expect(filters?.formFilter, source).toEqual(catalog);
    }

    expect(JSON.stringify(shared())).not.toContain('shareSource');
    expect(JSON.stringify(shared('unknown'))).not.toContain('shareSource');
  });

  it('ignores a share-source facet outside Shared with me', () => {
    const owned = request({
      ...selection,
      facets: { 'share-source': ['direct'] },
    });
    expect(JSON.stringify(owned.filters)).not.toContain('shareSource');
  });
});

describe('buildDriveSoupInput sort direction', () => {
  it('reads names in the redesign direction and timestamps newest first', () => {
    const byName: DriveSelection = { ...selection, sort: 'name' };
    expect(request(byName).sortDirection).toBe('ASC');
    expect(
      buildDriveSoupInput({
        selection: byName,
        userId: 'me',
        facetContext,
        nameSortDirection: 'desc',
      }).sortDirection
    ).toBe('DESC');
    expect(
      buildDriveSoupInput({
        selection,
        userId: 'me',
        facetContext,
        nameSortDirection: 'asc',
      }).sortDirection
    ).toBe('DESC');
  });
});

const database = (id: string): EntityData => ({
  type: 'database',
  id,
  name: id,
  ownerId: 'owner',
  grant: 'edit',
});

/** A database list that answers what a test sets and counts later pages. */
function mount(initiallyListed: boolean) {
  const [listed, setListed] = createSignal(initiallyListed);
  const [entities, setEntities] = createSignal<EntityData[]>();
  const [hasNextPage, setHasNextPage] = createSignal(false);
  let options!: Accessor<SoupItemsQueryOptions>;
  let laterPages = 0;
  const read: ReadSidebarDatabases = (_input, readOptions) => {
    options = readOptions;
    return {
      get data() {
        const answered = entities();
        return answered ? { entities: answered, groups: undefined } : undefined;
      },
      error: null,
      get isPending() {
        return entities() === undefined;
      },
      isPlaceholderData: false,
      isFetching: false,
      isFetchNextPageError: false,
      get hasNextPage() {
        return hasNextPage();
      },
      fetchNextPage: async () => {
        laterPages += 1;
      },
      refresh: async () => {},
    };
  };
  return createRoot((dispose) => {
    const sidebar = createSidebarDatabases(listed, read);
    return {
      dispose,
      sidebar,
      setListed,
      setEntities,
      setHasNextPage,
      enabled: () => options().enabled,
      laterPages: () => laterPages,
    };
  });
}

describe('sidebar databases', () => {
  it('reads every page of databases while the sidebar lists them', () => {
    const view = mount(true);
    expect(view.enabled()).toBe(true);
    view.setEntities([database('a'), database('b')]);
    view.setHasNextPage(true);
    expect(view.laterPages()).toBe(1);
    expect(view.sidebar.databases().map((entity) => entity.id)).toEqual([
      'a',
      'b',
    ]);
    view.dispose();
  });

  // The redesign's sidebar lists no databases.
  it('reads none while the sidebar lists none', () => {
    const view = mount(false);
    expect(view.enabled()).toBe(false);
    view.setEntities([database('a')]);
    view.setHasNextPage(true);
    expect(view.laterPages()).toBe(0);
    expect(view.sidebar.databases()).toEqual([]);
    view.dispose();
  });

  it('stops reading later pages once the sidebar stops listing them', () => {
    const view = mount(true);
    view.setEntities([database('a')]);
    view.setListed(false);
    view.setHasNextPage(true);
    expect(view.enabled()).toBe(false);
    expect(view.laterPages()).toBe(0);
    view.dispose();
  });
});
