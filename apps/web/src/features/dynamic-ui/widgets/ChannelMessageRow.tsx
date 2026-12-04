import { openReferencedChannelMessage } from '@block-channel/utils/link';
import { useItemPreviewData } from '@core/component/ItemPreview';
import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { unifiedListMarkdownTheme } from '@core/component/LexicalMarkdown/theme';
import { getDisplayName, tryMacroId } from '@core/user';
import { formatDate } from '@core/util/date';
import { Match, Switch } from 'solid-js';
import { messageRow } from '../core/message-row';
import { PlainRow } from './PlainRow';

const KIND = 'Channel message';

function userName(senderId: string): string {
  return getDisplayName(tryMacroId(senderId)) || senderId.replace('macro|', '');
}

/**
 * A channel message (or a thread, by its root message) in an items list: who
 * wrote it, its words, its channel and when, opening the channel at the
 * message. Loaded through its channel's preview with the viewer's own access,
 * so a viewer who cannot open the channel sees none of it.
 */
export function ChannelMessageRow(props: {
  channelId: string;
  messageId: string;
}) {
  const data = useItemPreviewData(() => ({
    type: 'channel',
    id: props.channelId,
    messageId: props.messageId,
  }));
  const row = () => messageRow(data.item(), props.messageId, userName);
  const ready = () => {
    const current = row();
    return current.state === 'ready' ? current : undefined;
  };
  const open =
    (threadId: string | undefined) =>
    (event: MouseEvent): void => {
      openReferencedChannelMessage({
        channelId: props.channelId,
        messageId: props.messageId,
        threadId,
        shiftKey: event.shiftKey,
        surface: 'dynamic-ui-list-channel-message',
      });
    };
  return (
    <Switch
      fallback={<PlainRow icon="channel" title="Message" meta={KIND} muted />}
    >
      <Match when={row().state === 'no_access'}>
        <PlainRow
          icon="channel"
          title="Message"
          meta={`${KIND} · You don't have access`}
          muted
        />
      </Match>
      <Match when={row().state === 'deleted'}>
        <PlainRow
          icon="channel"
          title="Message"
          meta={`${KIND} · Deleted`}
          muted
          deleted
        />
      </Match>
      <Match when={ready()}>
        {(channel) => (
          <Switch>
            <Match when={channel().message}>
              {(message) => (
                <PlainRow
                  icon={data.targetType()}
                  title={message().author}
                  label={`Open message from ${message().author} in ${channel().channelName}`}
                  body={
                    <StaticMarkdown
                      inert
                      singleLine
                      markdown={message().snippet}
                      theme={unifiedListMarkdownTheme}
                    />
                  }
                  meta={`${channel().channelName} · ${formatDate(message().createdAt)}`}
                  onOpen={open(message().threadId)}
                />
              )}
            </Match>
            <Match when={!channel().message}>
              <PlainRow
                icon={data.targetType()}
                title={channel().channelName}
                meta={KIND}
                onOpen={open(undefined)}
              />
            </Match>
          </Switch>
        )}
      </Match>
    </Switch>
  );
}
