import { createQueryKeys } from '@lukemorales/query-key-factory';

/** Ephemeral client state, outside the `soup` query namespace. */
export const graphqlSoupKeys = createQueryKeys('graphql-soup', {
  retainedDeletions: null,
  doneSession: null,
  pendingDone: (viewerId: string, session: string) => ({
    queryKey: [viewerId, session],
  }),
});
