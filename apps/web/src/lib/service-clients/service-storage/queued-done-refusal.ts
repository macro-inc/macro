import type { ClaimedMutation } from '@graphql-cache/protocol';

function inputOf(mutation: Pick<ClaimedMutation, 'variables'>) {
  const input = mutation.variables.input;
  return typeof input === 'object' && input !== null ? input : undefined;
}

/**
 * Whether a refused write replayed from the queue was a Done. Its caller took
 * it as queued and hid the rows, so they come back with nothing else saying
 * why. Other queued writes report their own refusals, or have no notice yet.
 */
export function isRefusedQueuedDone(
  mutation: Pick<ClaimedMutation, 'operationName' | 'variables'>
): boolean {
  const input = inputOf(mutation);
  if (!input) return false;
  switch (mutation.operationName) {
    case 'SetEmailThreadArchived':
    case 'SetEmailThreadsArchived':
      return 'archived' in input && input.archived === true;
    case 'UpdateNotifications':
      return 'operation' in input && input.operation === 'MARK_DONE';
    default:
      return false;
  }
}
