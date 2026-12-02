import { ChannelInput, createInputAttachmentTracker } from '@channel/Input';
import { buildPostMessageSendPayload } from '@channel/Input/message-payload';
import type { InputSnapshot } from '@channel/Input/types';
import {
  makeAttachmentTrackerPersistenceKey,
  makeInputValuePersistenceKey,
} from '@channel/Input/utils/persistence';
import { useUserId } from '@core/context/user';
import { Telemetry } from '@macro-inc/observability';
import {
  newMessageId,
  useSendMessageMutation,
} from '@queries/messages/mutations';
import { usePostTypingUpdateMutation } from '@queries/messages/typing';
import type { MessageParent } from '@service-storage/messages';
import type { FeedReplyComposerProps } from './context/notifications-feed-host';

/**
 * The channel input on a card of the Notifications feed, bound to the card's
 * conversation, or to its thread. It is the channel's own composer over the
 * channel's own draft: text left on a card is in the channel's (or the
 * thread's) reply box when the conversation opens, and the other way round. A
 * failed send says so and puts the draft back, as in the channel.
 */
export function InboxReplyComposer(props: FeedReplyComposerProps) {
  // A card remounts its composer when its conversation changes, so the
  // conversation is fixed for this composer's life.
  const { channelId, threadId } = props;
  const parent: MessageParent = { type: 'channel', id: channelId };
  // A thread's draft is kept as the channel's own thread reply box keeps it.
  const draft = threadId
    ? { channelId: `${parent.type}:${parent.id}`, threadId }
    : { channelId };

  const userId = useUserId();
  const sendMessage = useSendMessageMutation();
  const typing = usePostTypingUpdateMutation();
  const attachmentTracker = createInputAttachmentTracker({
    persistenceKey: makeAttachmentTrackerPersistenceKey(draft),
  });

  const send = async (snapshot: InputSnapshot) => {
    const senderId = userId();
    if (!senderId) throw new Error('A reply needs a signed-in sender');

    const optimisticId = newMessageId();
    // The channel's own send span, so a reply from the inbox is found with
    // the channel's sends, by its message and channel.
    await Telemetry.span('channel.send', async (span) => {
      span.setAttr('message.id', optimisticId);
      span.setAttr('channel.id', channelId);
      span.setAttr('composer.surface', 'notifications_feed');
      try {
        await sendMessage.mutateAsync({
          parentSpan: span,
          parent,
          senderId,
          optimisticId,
          ...buildPostMessageSendPayload({ snapshot, threadId }),
        });
        span.setAttr('composer.outcome', 'succeeded');
      } catch (error) {
        span.error('Channel send failed');
        throw error;
      }
    });
    props.onSent({ id: optimisticId, text: snapshot.value });
  };

  return (
    <ChannelInput
      parent={parent}
      input={{
        mode: 'channel',
        id: `inbox-reply-${channelId}-${threadId ?? 'channel'}`,
        placeholder: props.placeholder,
      }}
      // Opening a row moves the keyboard here; mounting a card never does.
      autofocus={false}
      features={{ voiceMemos: true }}
      attachmentTracker={attachmentTracker}
      persistenceKey={makeInputValuePersistenceKey(draft)}
      markdownNamespace={`inbox-reply-${channelId}-${threadId ?? 'channel'}`}
      onReady={(handle) => props.onReady({ focus: () => handle.focus() })}
      onSend={send}
      // The mutation reports the failure and the input restores the draft.
      onSendError={() => {}}
      onEscape={props.onEscape}
      onStartTyping={() => typing.mutate({ parent, action: 'start', threadId })}
      onStopTyping={() => typing.mutate({ parent, action: 'stop', threadId })}
    />
  );
}
