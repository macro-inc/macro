import { analytics } from '@app/lib/analytics';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  type ResultError,
  ThrownResultError,
  throwOnErr,
} from '@core/util/result';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import { queryClient } from '../client';
import { refreshActiveGraphqlPreviewQueries } from '../preview/active-queries';
import { previewKeys } from '../preview/keys';
import { invalidateAllSoup } from '../soup/cache';
import {
  forgetMissingEntity,
  type OnSoupDeletion,
} from '../storage/entity-mutations';
import { agentSessionKeys } from './keys';
import { handleAgentSessionRenamed } from './session-metadata-sync';

function refreshSessionEntity(id: string) {
  fireAndForget(refreshActiveGraphqlPreviewQueries(id), 'agent-session-lists');
  invalidateAllSoup();
  queryClient.invalidateQueries({ queryKey: agentSessionKeys._def });
  queryClient.invalidateQueries({
    queryKey: previewKeys.item(id).queryKey,
  });
}

// Agent sessions report as `agent`, as BlockLoader reports their opens.
export async function renameAgentSession(id: string, name: string) {
  await throwOnErr(() => agentHarnessServiceClient.rename(id, name));
  analytics.track('update_entity', {
    entityType: 'agent',
    entityId: id,
    property: 'name',
  });
  handleAgentSessionRenamed({ agentSessionId: id, name });
  refreshSessionEntity(id);
}

export async function setAgentSessionArchived(id: string, archived: boolean) {
  await throwOnErr(() => agentHarnessServiceClient.setArchived(id, archived));
  refreshSessionEntity(id);
}

const REFUSED_DELETE_CODES = new Set(['NOT_FOUND', 'FORBIDDEN']);

/** A session this account can no longer read is gone for it, as opening one
 * that is refused forgets it. One it still reads keeps the refusal. */
async function refusedSessionIsGone(id: string, errors: ResultError[]) {
  if (!errors.some((error) => REFUSED_DELETE_CODES.has(error.code)))
    return false;
  const session = await agentHarnessServiceClient.get(id);
  return (
    session.isErr() &&
    session.error.some((error) => REFUSED_DELETE_CODES.has(error.code))
  );
}

export async function deleteAgentSession(
  id: string,
  onDeletion?: OnSoupDeletion
) {
  const generation = cacheSessionGeneration.capture();
  const deleted = await agentHarnessServiceClient.delete(id);
  if (deleted.isErr()) {
    if (!(await refusedSessionIsGone(id, deleted.error)))
      throw new ThrownResultError(deleted.error);
  } else {
    analytics.track('delete_entity', { entityType: 'agent', entityId: id });
  }
  // The harness answers with no cache tombstone, and the realtime deletion
  // reaches only connected clients: drop this device's copy, or a reload
  // lists the session again. The delete does not wait for the drop (a cache
  // still opening has no deadline); the overlay waits for it instead.
  const dropped = forgetMissingEntity(
    { type: 'AGENT_SESSION', id },
    undefined,
    generation
  );
  if (onDeletion) onDeletion.onAcknowledged(dropped);
  else fireAndForget(dropped, 'agent-session-delete');
  refreshSessionEntity(id);
}
