import {
  compileGraphqlFacets,
  type FacetFilterTrees,
  graphqlFiltersFromFacetTrees,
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

type DocumentTree = FilterTree<GraphqlDocumentLiteral>;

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

/** The entities a Drive location lists. */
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

/** The Soup input of a Drive list. */
export function buildDriveSoupInput(
  options: BuildDriveQueryOptions
): SoupInitialInput {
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
    // Names read A to Z; every other Drive sort is newest first.
    sortDirection: sortMethod === 'name' ? 'ASC' : 'DESC',
    emailView,
    filters: graphqlFiltersFromFacetTrees(trees),
  };
}
