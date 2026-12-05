import { openReferencedChannelMessage } from '@block-channel/utils/link';
import type { EntityIconSelector } from '@core/component/EntityIcon';
import { useItemPreviewData } from '@core/component/ItemPreview';
import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { unifiedListMarkdownTheme } from '@core/component/LexicalMarkdown/theme';
import { getDisplayName, tryMacroId } from '@core/user';
import { formatDate } from '@core/util/date';
import { Match, Switch } from 'solid-js';
import { type MessageRow, messageRow } from '../core/message-row';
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
  return (
    <ChannelMessageRowView
      row={messageRow(data.item(), props.messageId, userName)}
      icon={data.targetType()}
      onOpen={(threadId, event) => {
        openReferencedChannelMessage({
          channelId: props.channelId,
          messageId: props.messageId,
          threadId,
          shiftKey: event.shiftKey,
          surface: 'dynamic-ui-list-channel-message',
        });
      }}
    />
  );
}

/** A {@link MessageRow} as a list row, in each of its states. */
export function ChannelMessageRowView(props: {
  row: MessageRow;
  /** The channel's own icon, once it loads. */
  icon: EntityIconSelector;
  onOpen: (threadId: string | undefined, event: MouseEvent) => void;
}) {
  const ready = () => (props.row.state === 'ready' ? props.row : undefined);
  return (
    <Switch
      fallback={<PlainRow icon="channel" title="Message" meta={KIND} muted />}
    >
      <Match when={props.row.state === 'no_access'}>
        <PlainRow
          icon="channel"
          title="Message"
          meta={`${KIND} · You don't have access`}
          muted
        />
      </Match>
      <Match when={props.row.state === 'deleted'}>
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
                  icon={props.icon}
                  title={message().author}
                  label={`Open message from ${message().author} in ${channel().channelName}`}
                  body={
                    message().snippet ? (
                      <StaticMarkdown
                        inert
                        singleLine
                        markdown={message().snippet}
                        theme={unifiedListMarkdownTheme}
                      />
                    ) : undefined
                  }
                  meta={`${channel().channelName} · ${formatDate(message().createdAt)}`}
                  onOpen={(event) => props.onOpen(message().threadId, event)}
                />
              )}
            </Match>
            <Match when={!channel().message}>
              <PlainRow
                icon={props.icon}
                title={channel().channelName}
                meta={KIND}
                onOpen={(event) => props.onOpen(undefined, event)}
              />
            </Match>
          </Switch>
        )}
      </Match>
    </Switch>
  );
}
