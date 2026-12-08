import {
  compileGraphqlFacets,
  type FacetFilterTrees,
  graphqlFiltersFromFacetTrees,
  mergeGraphqlFacetTrees,
  NIL_UUID,
} from '@app/features/soup/filters';
import {
  chainTrees,
  type FilterTree,
  type GraphqlTargetTrees,
  graphqlTargetFilters,
  joinTrees,
  literalTree,
  notTree,
} from '@queries/soup/graphql/filter-ast';
import type {
  GraphqlDatabaseLiteral,
  GraphqlDocumentLiteral,
  GraphqlFormLiteral,
  GraphqlShareSource,
  SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import type { DriveSelection } from '../context/drive-source';
import { resolveCreatorOptionIds } from '../core/drive-filters';
import {
  DRIVE_SHARE_SOURCE_FACET_ID,
  isDriveShareSourceFilter,
} from '../core/drive-share-provenance';
import type { DriveSortDirection } from '../core/drive-view-mode';
import { DRIVE_FACETS, type DriveFacetContext } from '../filters/drive-facets';

export type BuildDriveQueryOptions = {
  selection: DriveSelection;
  userId: string | undefined;
  facetContext: DriveFacetContext;
  /**
   * The redesign lets a creator filter on My files reach other owners' items
   * (agents, teammates); legacy Drive keeps My files to the viewer's own.
   */
  allowCrossOwnerCreatorFilter?: boolean;
  /**
   * The redesign's direction for a name sort; A to Z when unset. Soup orders
   * timestamp sorts newest first only.
   */
  nameSortDirection?: DriveSortDirection;
  /**
   * Exclude task documents (`subType: 'TASK'`) from folder listings so a
   * project's backing folder lists only files and subfolders.
   */
  excludeTasksInFolder?: boolean;
};

/** Whether a creator filter replaces My files' owner restriction. */
function hasExplicitCreatorFilter(
  selection: DriveSelection,
  allowCrossOwnerCreatorFilter: boolean
): boolean {
  return (
    allowCrossOwnerCreatorFilter &&
    (selection.facets['created-by']?.length ?? 0) > 0
  );
}

type DocumentTree = FilterTree<GraphqlDocumentLiteral>;

/**
 * Shared with me's share-source filter as Soup's literal, or none when every
 * share is listed. Soup decides it from the viewer's grants on each item.
 */
function shareSourceFilter(
  selection: DriveSelection
): GraphqlShareSource | undefined {
  const value = selection.facets[DRIVE_SHARE_SOURCE_FACET_ID]?.[0];
  if (!isDriveShareSourceFilter(value)) return undefined;
  return value === 'direct' ? 'DIRECT' : 'TEAM_OR_CHANNEL';
}

type DriveSoupTrees = {
  trees: FacetFilterTrees;
  emailView?: 'ALL';
};

/** Every target Drive does not list matches nothing. */
function excludedEntityTargetTrees(): FacetFilterTrees {
  return {
    asf: literalTree({ id: NIL_UUID }),
    calf: literalTree({ id: NIL_UUID }),
    callf: literalTree({ callId: NIL_UUID }),
    ccf: literalTree({ id: NIL_UUID }),
    cf: literalTree({ chatId: NIL_UUID }),
    chanf: literalTree({ channelId: NIL_UUID }),
    cthf: literalTree({ channelId: NIL_UUID }),
    df: literalTree({ id: NIL_UUID }),
    ef: literalTree({ threadId: NIL_UUID }),
    fef: literalTree({ id: NIL_UUID }),
    pf: literalTree({ projectId: NIL_UUID }),
  };
}

const documentTree = (literal: GraphqlDocumentLiteral): DocumentTree =>
  literalTree(literal);

/** Joins trees left to right, `(a & b) & c`. */
const andAll = (trees: DocumentTree[]): DocumentTree =>
  trees.reduce((left, right) => joinTrees('and', left, right));

/** Whether a scope lists email attachments, files, or both. */
function attachmentScopeTree(
  selection: DriveSelection
): DocumentTree | undefined {
  if (selection.scope === 'default')
    return documentTree({ isEmailAttachment: false });
  if (selection.scope === 'attachments')
    return documentTree({ isEmailAttachment: true });

  return undefined;
}

/** The documents a Drive tab lists. */
function tabDocumentScopeTree(
  selection: DriveSelection,
  userId: string | undefined,
  allowCrossOwnerCreatorFilter: boolean
): DocumentTree {
  const trees: DocumentTree[] = [notTree(documentTree({ subType: 'TASK' }))];

  const attachment = attachmentScopeTree(selection);

  if (attachment) trees.push(attachment);

  const location = selection.location;

  if (location.kind !== 'tab') return andAll(trees);

  if (
    location.tab === 'owned' &&
    selection.scope === 'default' &&
    !hasExplicitCreatorFilter(selection, allowCrossOwnerCreatorFilter)
  ) {
    if (!userId) return documentTree({ id: NIL_UUID });

    trees.push(documentTree({ owner: userId }));
  }

  if (location.tab === 'shared') {
    if (!userId) return documentTree({ id: NIL_UUID });

    trees.push(notTree(documentTree({ owner: userId })));

    const shareSource = shareSourceFilter(selection);
    if (shareSource) trees.push(documentTree({ shareSource }));
  }

  return andAll(trees);
}

/** The entities a Drive location lists. */
function baseTrees(
  selection: DriveSelection,
  userId: string | undefined,
  allowCrossOwnerCreatorFilter: boolean,
  excludeTasksInFolder: boolean
): DriveSoupTrees {
  const trees = excludedEntityTargetTrees();

  const location = selection.location;

  if (location.kind === 'tab') {
    trees.df = tabDocumentScopeTree(
      selection,
      userId,
      allowCrossOwnerCreatorFilter
    );

    return { trees };
  }

  if (location.id === null) {
    delete trees.pf;

    return { trees };
  }

  const folder: DocumentTree[] = [documentTree({ projectId: location.id })];
  if (excludeTasksInFolder)
    folder.push(notTree(documentTree({ subType: 'TASK' })));
  const attachment = attachmentScopeTree(selection);
  if (attachment) folder.push(attachment);

  trees.df = andAll(folder);
  trees.cf = literalTree({ projectId: location.id });
  trees.ef = literalTree({ projectId: location.id });
  trees.pf = literalTree({ projectId: location.id });

  return { trees, emailView: 'ALL' };
}

/** The database and form filters take the same literals. */
type CatalogLiteral = GraphqlDatabaseLiteral & GraphqlFormLiteral;
type CatalogTree = FilterTree<CatalogLiteral>;
type CatalogTrees = Pick<GraphqlTargetTrees, 'dbf' | 'formf'>;

/**
 * The databases and forms a Drive location lists. Both are opt-in Soup kinds:
 * a request without these filters gets none. They have no view history and no
 * attachments, so Recent and the attachments scope leave them out, and the
 * root lists only folders. Soup itself keeps trashed ones and those kept out
 * of Drive (a poll's form and its database) out of these listings.
 */
function catalogTrees(options: BuildDriveQueryOptions): CatalogTrees {
  const { selection, userId, facetContext } = options;
  const { location, scope, facets } = selection;

  if (!userId || scope === 'attachments') return {};
  // Starred and Trash read their own sources, not this listing.
  if (
    location.kind === 'tab' &&
    (location.tab === 'recent' ||
      location.tab === 'starred' ||
      location.tab === 'trash')
  )
    return {};
  if (location.kind === 'folder' && !location.id) return {};

  const trees: CatalogTree[] = [literalTree({ include: true })];

  if (location.kind === 'folder' && location.id)
    trees.push(literalTree({ projectId: location.id }));
  else if (location.kind === 'tab' && location.tab === 'shared') {
    trees.push(notTree(literalTree({ owner: userId })));
    const shareSource = shareSourceFilter(selection);
    if (shareSource) trees.push(literalTree<CatalogLiteral>({ shareSource }));
  } else if (
    location.kind === 'tab' &&
    location.tab === 'owned' &&
    scope === 'default' &&
    !hasExplicitCreatorFilter(
      selection,
      Boolean(options.allowCrossOwnerCreatorFilter)
    )
  )
    trees.push(literalTree({ owner: userId }));

  // The type and creator facets' clauses name document, chat and folder
  // fields only; apply their meaning to these kinds here. Tags have none to
  // match, which Soup's properties filter already decides for them. Creator
  // presets (me, my agents, team agents) expand to their owners; one that
  // names nobody matches nothing.
  const selectedCreators = facets['created-by'] ?? [];
  if (selectedCreators.length > 0) {
    const owners = [
      ...new Set(
        selectedCreators.flatMap((id) =>
          resolveCreatorOptionIds(id, facetContext)
        )
      ),
    ];
    trees.push(
      owners.length > 0
        ? chainTrees(
            'or',
            owners.map((owner) => literalTree<CatalogLiteral>({ owner }))
          )
        : literalTree<CatalogLiteral>({ id: NIL_UUID })
    );
  }

  const tree = chainTrees('and', trees);
  const types = facets.type ?? [];
  const lists = (type: 'database' | 'form') =>
    types.length === 0 || types.includes(type);

  return {
    ...(lists('database') ? { dbf: tree } : {}),
    ...(lists('form') ? { formf: tree } : {}),
  };
}

/**
 * Whether a Drive list holds rows the on-device cache does not index (a
 * folder's mail, or databases and forms): the cache evaluates the rest and
 * server pages supply these.
 */
export function driveListsUnindexedRows(
  options: BuildDriveQueryOptions
): boolean {
  const { location } = options.selection;
  if (location.kind === 'folder' && location.id) return true;
  const catalog = catalogTrees(options);
  return Boolean(catalog.dbf || catalog.formf);
}

const DRIVE_SORT_METHODS = {
  updated_at: 'UPDATED_AT',
  created_at: 'CREATED_AT',
  viewed_at: 'VIEWED_AT',
  name: 'NAME',
  touched_by_me: 'TOUCHED_BY_ME',
} as const;

/** The Soup input of a Drive list. */
export function buildDriveSoupInput(
  options: BuildDriveQueryOptions
): SoupInitialInput {
  const { selection } = options;

  const base = baseTrees(
    selection,
    options.userId,
    Boolean(options.allowCrossOwnerCreatorFilter),
    Boolean(options.excludeTasksInFolder)
  );
  const trees = mergeGraphqlFacetTrees(
    base.trees,
    compileGraphqlFacets(selection.facets, DRIVE_FACETS, options.facetContext)
  );
  let emailView = base.emailView;

  let sortMethod: DriveSelection['sort'] | 'touched_by_me' = selection.sort;

  const location = selection.location;

  if (location.kind === 'tab' && location.tab === 'recent') {
    sortMethod = 'touched_by_me';
    delete trees.ef;
    delete trees.chanf;
  } else if (sortMethod === 'name') {
    // Soup reads a name-sorted page from one query over its own entities,
    // which email threads are not part of. Drop the folder's email target
    // rather than ask for rows the page cannot return.
    delete trees.ef;
    emailView = undefined;
  }

  return {
    limit: 100,
    expand: true,
    sortMethod: DRIVE_SORT_METHODS[sortMethod],
    // Names read A to Z unless the redesign reverses them; every other Drive
    // sort is newest first.
    sortDirection:
      sortMethod !== 'name'
        ? 'DESC'
        : options.nameSortDirection === 'desc'
          ? 'DESC'
          : 'ASC',
    emailView,
    filters: {
      ...graphqlFiltersFromFacetTrees(trees),
      ...graphqlTargetFilters(catalogTrees(options)),
    },
  };
}

/**
 * The databases and forms a Drive location lists, A to Z, for matching a
 * search by name: Drive's search index has neither kind, and Soup's catalog
 * filters take no name literal. Undefined where the location lists neither.
 */
export function buildDriveCatalogSearchInput(
  options: BuildDriveQueryOptions
): SoupInitialInput | undefined {
  const catalog = catalogTrees(options);
  if (!catalog.dbf && !catalog.formf) return undefined;

  return {
    limit: DRIVE_CATALOG_PAGE,
    expand: true,
    sortMethod: 'NAME',
    sortDirection: 'ASC',
    filters: {
      ...graphqlFiltersFromFacetTrees(excludedEntityTargetTrees()),
      ...graphqlTargetFilters(catalog),
    },
  };
}

/**
 * The sidebar's databases: every one the viewer can open, owned or shared,
 * A to Z. Soup leaves out trashed ones and those behind a form kept out of
 * Drive.
 */
export function buildDriveSidebarDatabasesInput(): SoupInitialInput {
  return {
    limit: DRIVE_CATALOG_PAGE,
    expand: true,
    sortMethod: 'NAME',
    sortDirection: 'ASC',
    filters: {
      ...graphqlFiltersFromFacetTrees(excludedEntityTargetTrees()),
      ...graphqlTargetFilters({ dbf: literalTree({ include: true }) }),
    },
  };
}

/** Soup's page cap for client requests. */
const DRIVE_CATALOG_PAGE = 500;
