import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import { literalTree } from '@queries/soup/graphql/filter-ast';
import type { FacetFilterTrees } from '../../soup';

/**
 * Every Soup target but email pinned to an id that cannot exist, as GraphQL
 * filter trees: the CRM lists' `NO_*` REST bodies without `ef`.
 */
export const NO_OTHER_TARGET_TREES = {
  calf: literalTree({ id: NIL_UUID }),
  df: literalTree({ id: NIL_UUID }),
  chanf: literalTree({ channelId: NIL_UUID }),
  cthf: literalTree({ threadId: NIL_UUID }),
  cf: literalTree({ chatId: NIL_UUID }),
  pf: literalTree({ projectId: NIL_UUID }),
  callf: literalTree({ callId: NIL_UUID }),
  ccf: literalTree({ id: NIL_UUID }),
  fef: literalTree({ id: NIL_UUID }),
} satisfies FacetFilterTrees;

/** The email target pinned to a thread that cannot exist. */
export const NO_EMAIL_TREE = literalTree({ threadId: NIL_UUID });

/** Every target above, email included: a list that matches nothing. */
export const NO_MATCH_TREES = {
  ...NO_OTHER_TARGET_TREES,
  ef: NO_EMAIL_TREE,
} satisfies FacetFilterTrees;
