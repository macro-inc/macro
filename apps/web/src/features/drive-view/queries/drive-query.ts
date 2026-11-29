import {
  type BackendAstMap,
  type BackendAstNode,
  combine,
  compileFacets,
  compileGraphqlFacets,
  type FacetFilterTrees,
  graphqlFiltersFromFacetTrees,
  literal,
  mergeAst,
  mergeGraphqlFacetTrees,
  NIL_UUID,
  type TagFacetContext,
} from '@app/features/soup/filters';
import {
  type FilterTree,
  joinTrees,
  literalTree,
  notTree,
} from '@queries/soup/graphql/filter-ast';
import type { SoupAstBody, SoupAstItemsQueryArgs } from '@queries/soup/items';
import type {
  GraphqlDocumentLiteral,
  SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import type { DriveSelection } from '../context/drive-source';
import { DRIVE_FACETS } from '../filters/drive-facets';

export type BuildDriveQueryOptions = {
  selection: DriveSelection;
  userId: string | undefined;
  facetContext: TagFacetContext;
};

type DriveAstBody = BackendAstMap & Pick<SoupAstBody, 'emailView'>;

function excludedEntityTargets(): BackendAstMap {
  return {
    asf: literal('id', NIL_UUID),
    calf: literal('id', NIL_UUID),
    callf: literal('CallId', NIL_UUID),
    ccf: literal('id', NIL_UUID),
    cf: literal('cid', NIL_UUID),
    chanf: literal('ChannelId', NIL_UUID),
    cthf: literal('ChannelId', NIL_UUID),
    df: literal('id', NIL_UUID),
    ef: literal('ThreadId', NIL_UUID),
    fef: literal('id', NIL_UUID),
    pf: literal('pid', NIL_UUID),
  };
}

function attachmentScope(
  selection: DriveSelection
): BackendAstNode | undefined {
  if (selection.scope === 'default') return literal('iea', false);
  if (selection.scope === 'attachments') return literal('iea', true);

  return undefined;
}

function tabDocumentScope(
  selection: DriveSelection,
  userId: string | undefined
): BackendAstNode {
  const nodes: BackendAstNode[] = [{ '!': literal('dst', 'task') }];

  const attachment = attachmentScope(selection);

  if (attachment) nodes.push(attachment);

  const location = selection.location;

  if (location.kind !== 'tab') {
    return combine('&', nodes) ?? literal('id', NIL_UUID);
  }

  if (location.tab === 'owned' && selection.scope === 'default') {
    if (!userId) return literal('id', NIL_UUID);

    nodes.push(literal('o', userId));
  }

  if (location.tab === 'shared') {
    if (!userId) return literal('id', NIL_UUID);

    nodes.push({ '!': literal('o', userId) });
  }

  return combine('&', nodes) ?? literal('id', NIL_UUID);
}

function selectedFolderDocumentScope(
  selection: DriveSelection,
  folderId: string
): BackendAstNode {
  const nodes = [literal('pid', folderId)];

  const attachment = attachmentScope(selection);

  if (attachment) nodes.push(attachment);

  return combine('&', nodes) ?? literal('id', NIL_UUID);
}

function baseBody(
  selection: DriveSelection,
  userId: string | undefined
): DriveAstBody {
  const body: DriveAstBody = excludedEntityTargets();

  const location = selection.location;

  if (location.kind === 'tab') {
    body.df = tabDocumentScope(selection, userId);

    return body;
  }

  if (location.id === null) {
    delete body.pf;

    return body;
  }

  body.df = selectedFolderDocumentScope(selection, location.id);
  body.cf = literal('pid', location.id);
  body.ef = literal('ProjectId', location.id);
  body.pf = literal('pid', location.id);
  body.emailView = 'all';

  return body;
}

function omitUnsupportedRecentTargets(body: DriveAstBody): DriveAstBody {
  const supported = { ...body };

  delete supported.ef;
  delete supported.chanf;

  return supported;
}

/**
 * Soup reads a name-sorted page from one query over its own entities, which
 * email threads are not part of. Drop the folder's email target rather than
 * ask for rows the page cannot return.
 */
function omitUnsupportedNameTargets(body: DriveAstBody): DriveAstBody {
  const supported = { ...body };

  delete supported.ef;
  delete supported.emailView;

  return supported;
}

/** Builds the Soup AST for Drive without relying on legacy query state. */
export function buildDriveQuery(
  options: BuildDriveQueryOptions
): SoupAstItemsQueryArgs {
  const { selection } = options;

  const facets = compileFacets(
    selection.facets,
    DRIVE_FACETS,
    options.facetContext
  );

  let body: DriveAstBody = mergeAst(
    baseBody(selection, options.userId),
    facets
  );

  let sortMethod: DriveSelection['sort'] | 'touched_by_me' = selection.sort;

  const location = selection.location;

  if (location.kind === 'tab' && location.tab === 'recent') {
    sortMethod = 'touched_by_me';
    body = omitUnsupportedRecentTargets(body);
  } else if (sortMethod === 'name') {
    body = omitUnsupportedNameTargets(body);
  }

  return {
    params: {
      expand: true,
      limit: 100,
      sort_method: sortMethod,
      // Names read A to Z; every other Drive sort is newest first.
      sort_direction: sortMethod === 'name' ? 'asc' : 'desc',
    },
    body,
  };
}

type DocumentTree = FilterTree<GraphqlDocumentLiteral>;

type DriveSoupTrees = {
  trees: FacetFilterTrees;
  emailView?: 'ALL';
};

/** `excludedEntityTargets` as GraphQL filter trees. */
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

/** Joins trees left to right, `(a & b) & c`, as `combine` does. */
const andAll = (trees: DocumentTree[]): DocumentTree =>
  trees.reduce((left, right) => joinTrees('and', left, right));

/** `attachmentScope` as a GraphQL document tree. */
function attachmentScopeTree(
  selection: DriveSelection
): DocumentTree | undefined {
  if (selection.scope === 'default')
    return documentTree({ isEmailAttachment: false });
  if (selection.scope === 'attachments')
    return documentTree({ isEmailAttachment: true });

  return undefined;
}

/** `tabDocumentScope` as a GraphQL document tree. */
function tabDocumentScopeTree(
  selection: DriveSelection,
  userId: string | undefined
): DocumentTree {
  const trees: DocumentTree[] = [notTree(documentTree({ subType: 'TASK' }))];

  const attachment = attachmentScopeTree(selection);

  if (attachment) trees.push(attachment);

  const location = selection.location;

  if (location.kind !== 'tab') return andAll(trees);

  if (location.tab === 'owned' && selection.scope === 'default') {
    if (!userId) return documentTree({ id: NIL_UUID });

    trees.push(documentTree({ owner: userId }));
  }

  if (location.tab === 'shared') {
    if (!userId) return documentTree({ id: NIL_UUID });

    trees.push(notTree(documentTree({ owner: userId })));
  }

  return andAll(trees);
}

/** `baseBody` as GraphQL filter trees. */
function baseTrees(
  selection: DriveSelection,
  userId: string | undefined
): DriveSoupTrees {
  const trees = excludedEntityTargetTrees();

  const location = selection.location;

  if (location.kind === 'tab') {
    trees.df = tabDocumentScopeTree(selection, userId);

    return { trees };
  }

  if (location.id === null) {
    delete trees.pf;

    return { trees };
  }

  const folder: DocumentTree[] = [documentTree({ projectId: location.id })];
  const attachment = attachmentScopeTree(selection);
  if (attachment) folder.push(attachment);

  trees.df = andAll(folder);
  trees.cf = literalTree({ projectId: location.id });
  trees.ef = literalTree({ projectId: location.id });
  trees.pf = literalTree({ projectId: location.id });

  return { trees, emailView: 'ALL' };
}

const DRIVE_SORT_METHODS = {
  updated_at: 'UPDATED_AT',
  created_at: 'CREATED_AT',
  viewed_at: 'VIEWED_AT',
  name: 'NAME',
  touched_by_me: 'TOUCHED_BY_ME',
} as const;

/** `buildDriveQuery` as the GraphQL Soup input. */
export function buildDriveSoupInput(options: BuildDriveQueryOptions): {
  initial: SoupInitialInput;
} {
  const { selection } = options;

  const base = baseTrees(selection, options.userId);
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
    delete trees.ef;
    emailView = undefined;
  }

  return {
    initial: {
      limit: 100,
      expand: true,
      sortMethod: DRIVE_SORT_METHODS[sortMethod],
      sortDirection: sortMethod === 'name' ? 'ASC' : 'DESC',
      emailView,
      filters: graphqlFiltersFromFacetTrees(trees),
    },
  };
}
