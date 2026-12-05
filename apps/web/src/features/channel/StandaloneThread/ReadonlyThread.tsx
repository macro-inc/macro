import type { MessageListItem } from '@service-storage/messages';
import { StandaloneThread } from './StandaloneThread';

type ReadonlyThreadProps = {
  channelId: string;
  messageId: string;
  data?: MessageListItem;
  onClickMessage?: (messageId: string, e: MouseEvent) => void;
  /**
   * Always show Open in channel, Copy text and Copy link on every message;
   * Open calls this.
   */
  onOpenMessage?: (messageId: string, e: MouseEvent) => void;
};

export function ReadonlyThread(props: ReadonlyThreadProps) {
  return (
    <StandaloneThread.Root
      channelId={props.channelId}
      messageId={props.messageId}
      data={props.data}
    >
      <StandaloneThread.ParentMessage
        onClickMessage={props.onClickMessage}
        onOpenMessage={props.onOpenMessage}
        class={props.onClickMessage ? 'hover:bg-hover' : undefined}
      />
      <StandaloneThread.Replies
        onClickMessage={props.onClickMessage}
        onOpenMessage={props.onOpenMessage}
        class={props.onClickMessage ? 'hover:bg-hover' : undefined}
      />
    </StandaloneThread.Root>
  );
}
