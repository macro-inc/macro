import { cn } from '@ui';
import { Show } from 'solid-js';
import { Message, type MessageActions } from '../Message';
import { Thread } from '../Thread';
import { buildMessageLink } from '../Thread/utils/message-actions';
import { useStandaloneThread } from './context';

type ParentMessageProps = {
  actions?: MessageActions;
  onClickMessage?: (messageId: string, e: MouseEvent) => void;
  class?: string;
  /**
   * Always show Open in channel, Copy text and Copy link on the message;
   * Open calls this.
   */
  onOpenMessage?: (messageId: string, e: MouseEvent) => void;
};

export function ParentMessage(props: ParentMessageProps) {
  const ctx = useStandaloneThread();

  return (
    <Show when={ctx.parent()}>
      {(parentMsg) => (
        <div class="relative">
          <Thread.RootRail visible={ctx.hasReplies() || ctx.isReplying()} />
          <Message.Root
            message={parentMsg()}
            actions={props.actions}
            onClick={
              props.onClickMessage
                ? (e: MouseEvent) => props.onClickMessage!(parentMsg().id, e)
                : undefined
            }
            class={props.class}
          >
            <Message.Layout class="pt-(--regular-message-padding-t)">
              <Message.Slot placement="icon">
                <Message.SenderIcon />
              </Message.Slot>
              <Message.Slot
                placement="header"
                class="flex flex-col gap-0.5 min-w-0"
              >
                <div
                  class={cn(
                    'flex items-baseline gap-1.5 min-w-0',
                    props.onOpenMessage && 'pr-28'
                  )}
                >
                  <Message.SenderName />
                  <Message.AgentBadge />
                  <Message.Timestamp class="shrink-0" />
                  <Message.EditedIndicator class="shrink-0" />
                  <Message.UnsentIndicator class="shrink-0" />
                </div>
                <Message.FromPill />
              </Message.Slot>
              <Message.Slot placement="content">
                <Message.Content />
              </Message.Slot>
              <Message.Slot placement="footer" class="flex flex-col min-w-0">
                <Message.Attachments />
                <Message.Reactions />
              </Message.Slot>
            </Message.Layout>
            <Show when={props.actions}>
              <Message.ActionMenu />
            </Show>
            <Show when={props.onOpenMessage}>
              {(onOpen) => (
                <Message.PinnedActions
                  link={buildMessageLink(ctx.channelId(), parentMsg().id)}
                  onOpen={(e) => onOpen()(parentMsg().id, e)}
                />
              )}
            </Show>
          </Message.Root>
        </div>
      )}
    </Show>
  );
}
