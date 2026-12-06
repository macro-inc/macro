import { NIL_UUID } from '@app/features/soup/filters/facets';
import {
  type GraphqlTargetTrees,
  graphqlTargetFilters,
  joinTrees,
  literalTree,
} from '@queries/soup/graphql/filter-ast';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';

/** Every target but documents matches the nil ID, so only tasks list. */
const NON_TASK_TREES: GraphqlTargetTrees = {
  calf: literalTree({ id: NIL_UUID }),
  callf: literalTree({ callId: NIL_UUID }),
  ccf: literalTree({ id: NIL_UUID }),
  cf: literalTree({ chatId: NIL_UUID }),
  chanf: literalTree({ channelId: NIL_UUID }),
  cthf: literalTree({ threadId: NIL_UUID }),
  ef: literalTree({ threadId: NIL_UUID }),
  fef: literalTree({ id: NIL_UUID }),
  pf: literalTree({ projectId: NIL_UUID }),
};

/**
 * The tasks a document's checklist mentions, by ID, newest update first.
 * With none, the list matches nothing.
 */
export function taskListSoupInput(
  taskIds: readonly string[]
): SoupInitialInput {
  const ids = taskIds.length > 0 ? taskIds : [NIL_UUID];
  return {
    limit: 200,
    expand: true,
    sortMethod: 'UPDATED_AT',
    sortDirection: 'DESC',
    filters: graphqlTargetFilters({
      ...NON_TASK_TREES,
      // Joined left to right, `(a | b) | c`.
      df: ids
        .map((id) => literalTree({ id }))
        .reduce((left, right) => joinTrees('or', left, right)),
    }),
  };
}
