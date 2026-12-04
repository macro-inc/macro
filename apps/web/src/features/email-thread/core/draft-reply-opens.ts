import type { DraftReplyOrigin } from '@service-email/generated/schemas';

/** What a thread view knows when a saved reply draft might open by itself. */
export interface DraftOpensInput {
  /** Whether the Draft reply flag is still loading. */
  flagLoading: boolean;
  /** Whether Draft reply is available in this thread. */
  available: boolean;
  /** The thread's origins read: its state and when its data last arrived. */
  origins: {
    isError: boolean;
    isPending: boolean;
    isFetching: boolean;
    dataUpdatedAt: number;
  };
  /** The draft's origin, when the origins read lists it. */
  origin: Pick<DraftReplyOrigin, 'trigger' | 'opened'> | undefined;
  /** When this view first saw the draft. */
  seenAt: number;
}

/**
 * Whether a saved reply draft opens its touch composer by itself: `true` or
 * `false` once known, `undefined` while not, and `'stale'` when the origins
 * read predates the draft and must be read again before deciding.
 *
 * Only a draft Macro wrote ahead of time that the person hasn't opened stays
 * closed, behind Draft ready. Origins read before the draft appeared may not
 * list it yet, so a draft they don't list opens only once a read after it
 * confirms Macro didn't write it.
 */
export function draftOpensItself(
  input: DraftOpensInput
): boolean | undefined | 'stale' {
  if (input.flagLoading) return undefined;
  if (!input.available || input.origins.isError) return true;
  if (input.origins.isPending) return undefined;

  if (input.origin)
    return !(input.origin.trigger === 'ahead' && !input.origin.opened);

  if (input.origins.isFetching) return undefined;
  if (input.origins.dataUpdatedAt < input.seenAt) return 'stale';
  return true;
}
