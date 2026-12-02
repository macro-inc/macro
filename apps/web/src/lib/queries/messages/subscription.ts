import { useEntitySubscription } from '@service-connection/client';
import type { TrackEntityMessage } from '@service-connection/generated/schemas/trackEntityMessage';
import type { MessageParent } from '@service-storage/messages';
import { type Accessor, createContext, useContext } from 'solid-js';
import { queryClient } from '../client';
import { messageKeys } from './keys';

const UntrackedMessagesContext = createContext(false);

/**
 * With `value` true, the message hooks under it show a parent's messages
 * without tracking the parent. Tracking tells the gateway the reader has the
 * parent open: they join its live viewers, and it counts as an open among
 * their recents. A surface that shows messages before the reader opened their
 * channel or document (a card of the Notifications feed) holds that back. It
 * then gets no live updates either, and reads again with
 * `refreshMessageThreads` when it learns of news.
 */
export const UntrackedMessagesProvider = UntrackedMessagesContext.Provider;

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
 * Read a parent's mounted threads again: the top-level messages a view chose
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
  if (useContext(UntrackedMessagesContext)) return;

  useEntitySubscription(
    () => ({ entity_type: parent().type, entity_id: parent().id }),
    invalidateParent
  );
}
