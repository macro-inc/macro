import { useEntitySubscription } from '@service-connection/client';
import type { TrackEntityMessage } from '@service-connection/generated/schemas/trackEntityMessage';
import type { MessageParent } from '@service-storage/messages';
import type { Accessor } from 'solid-js';
import { queryClient } from '../client';
import { messageKeys } from './keys';

function invalidateParent(
  entity: Pick<TrackEntityMessage, 'entity_id' | 'entity_type'>
) {
  const parent = { type: entity.entity_type, id: entity.entity_id };
  for (const key of [
    messageKeys.messages,
    messageKeys.messagesByIds,
    messageKeys.threadReplies,
  ]) {
    queryClient.invalidateQueries({ queryKey: [...key._def, parent] });
  }
}

/**
 * Read a parent's mounted threads again, for a view under
 * `UntrackedEntitiesProvider`, which gets no live updates: the top-level messages a view chose
 * by id, and every thread's replies. A read already on its way is left to
 * finish. The parent's own timeline is left alone: a view of it tracks the
 * parent, and stays current by itself.
 */
export function refreshMessageThreads(parent: MessageParent) {
  for (const key of [messageKeys.messagesByIds, messageKeys.threadReplies]) {
    queryClient.invalidateQueries(
      { queryKey: [...key._def, parent] },
      { cancelRefetch: false }
    );
  }
}

/** Each view holds a reference to its source parent's tracking subscription. */
export function useMessageSubscription(parent: Accessor<MessageParent>) {
  useEntitySubscription(
    () => ({ entity_type: parent().type, entity_id: parent().id }),
    invalidateParent
  );
}
