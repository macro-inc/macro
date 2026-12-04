import type { PreviewItem } from '@queries/preview';
import type { MessageContext } from '@queries/preview/types';
import { createSignal, For } from 'solid-js';
import { CollectionCard } from '../../agent-cards/components/collection';
import { messageRow } from '../core/message-row';
import { ChannelMessageRowView } from '../widgets/ChannelMessageRow';

/** Made-up support replies, each in the state its channel preview gives it. */
function message(
  id: string,
  content: string,
  overrides: Partial<MessageContext> = {}
): MessageContext {
  return {
    id,
    attachments: [],
    content,
    created_at: '2026-12-03T15:00:00Z',
    mentions: [],
    parent: { type: 'channel', id: 'channel-1' },
    reactions: [],
    sender_id: 'macro|ada@example.com',
    updated_at: '2026-12-03T15:00:00Z',
    ...overrides,
  };
}

function channel(name: string, context?: MessageContext): PreviewItem {
  return {
    id: 'channel-1',
    type: 'channel',
    access: 'access',
    loading: false,
    rawName: name,
    name,
    messageContext: context,
  };
}

const AUTHORS: Record<string, string> = {
  'macro|ada@example.com': 'Ada Lovelace',
  'macro|long@example.com':
    'AnAuthorWithAnUnbrokenNameThatIsFarTooLongForANarrowPhoneRow',
};
const userName = (senderId: string) => AUTHORS[senderId] ?? senderId;

const GROUPS: { title: string; rows: [string, PreviewItem][] }[] = [
  {
    title: 'Acme support',
    rows: [
      [
        'message-1',
        channel(
          'Acme support',
          message(
            'message-1',
            'Agent instructions can’t be edited yet. Until they can, a **routine** that posts the reminder every morning does the same job, and I linked the feature task so you can follow it: https://example.com/a/very/long/link/that/would/otherwise/overflow/the/row'
          )
        ),
      ],
      [
        'message-2',
        channel(
          'Acme support',
          message('message-2', 'Sorry about that, taking a look.', {
            thread_id: 'message-1',
          })
        ),
      ],
      ['message-3', channel('Acme support')],
      [
        'message-4',
        {
          id: 'channel-2',
          type: 'channel',
          loading: false,
          access: 'no_access',
        },
      ],
    ],
  },
  {
    title: 'Globex support',
    rows: [
      [
        'message-5',
        channel(
          'Globex support',
          message(
            'message-5',
            'We swapped the transcription model; tell us how it sounds.',
            { sender_id: 'macro|long@example.com' }
          )
        ),
      ],
      [
        'message-6',
        channel(
          'Globex support',
          message('message-6', '', {
            attachments: [
              {
                id: 'attachment-1',
                created_at: '2026-12-03T15:00:00Z',
                entity_id: 'doc-1',
                entity_type: 'document',
              },
            ],
          })
        ),
      ],
      [
        'message-7',
        channel(
          'Globex support',
          message('message-7', 'Gone', { deleted_at: '2026-12-03T16:00:00Z' })
        ),
      ],
      ['message-8', { id: 'channel-3', type: 'channel', loading: true }],
    ],
  },
];

export function Messages() {
  const [opened, setOpened] = createSignal('');
  return (
    <>
      <div id="results" class="flex w-full flex-col gap-3">
        <For each={GROUPS}>
          {(group) => (
            <CollectionCard
              title={group.title}
              count={group.rows.length}
              icon="channel"
              state="ready"
            >
              <For each={group.rows}>
                {([id, preview]) => (
                  <ChannelMessageRowView
                    row={messageRow(preview, id, userName)}
                    icon="channel"
                    onOpen={(threadId) =>
                      setOpened(threadId ? `${id} in ${threadId}` : id)
                    }
                  />
                )}
              </For>
            </CollectionCard>
          )}
        </For>
      </div>
      <output aria-label="Opened message" class="sr-only">
        {opened()}
      </output>
    </>
  );
}
