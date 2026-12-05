import type { MessageData } from '@core/messages/types';
import { getDisplayName, tryMacroId } from '@core/user';
import { useLiveBotSender } from '@queries/bots/profiles';
import {
  getBotDisplayName,
  senderFromStorageId,
} from '@queries/messages/message-sender';
import type { MessageSender } from '@service-storage/messages';
import { cn } from '@ui';
import { Show } from 'solid-js';
import { useMessage } from './context';

type SenderNameProps = {
  class?: string;
  hidden?: boolean;
};

export function MessageSenderName(props: SenderNameProps) {
  const message = useMessage();

  return (
    <Show when={!props.hidden}>
      <span
        data-find-text
        class={cn('text-sm font-medium truncate', props.class)}
      >
        <SenderName message={message()} />
      </span>
    </Show>
  );
}

type SenderNameSource = Pick<MessageData, 'sender_id'> &
  Partial<Pick<MessageData, 'guest_name' | 'imported_author' | 'sender'>>;

/**
 * The name a message row's header gives its sender: a guest's name, an
 * imported author's, an agent's, or the person's display name. `botSender`
 * is the agent's live profile, where the caller has read it.
 */
export function messageSenderName(
  message: SenderNameSource,
  botSender: MessageSender | undefined = message.sender ??
    senderFromStorageId(message.sender_id)
): string {
  if (message.guest_name) return `${message.guest_name} (Guest)`;
  const importedName = message.imported_author?.name?.trim();
  if (importedName) return importedName;
  return (
    getBotDisplayName(message.sender_id, botSender) ??
    getDisplayName(tryMacroId(message.sender_id))
  );
}

export function SenderName(props: { message: MessageData }) {
  const sender = useLiveBotSender(
    () => props.message.sender ?? senderFromStorageId(props.message.sender_id)
  );
  return <>{messageSenderName(props.message, sender())}</>;
}
