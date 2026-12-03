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
 * Read one thread again, for a view under `UntrackedEntitiesProvider`, which
 * gets no live updates: its first message as a view chose it by id, and its
 * replies. The parent's other threads and its timeline are left alone. As a
 * view mounts, a read already on its way is left to finish; on news it is
 * started again (`restart`), since a read sent before the news can miss it.
 */
export function refreshMessageThread(
  parent: MessageParent,
  rootId: string,
  options: { restart?: boolean } = {}
) {
  for (const queryKey of [
    messageKeys.messagesByIds(parent, [rootId]).queryKey,
    messageKeys.threadReplies(parent, rootId).queryKey,
  ]) {
    queryClient.invalidateQueries(
      { queryKey },
      { cancelRefetch: options.restart ?? false }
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
