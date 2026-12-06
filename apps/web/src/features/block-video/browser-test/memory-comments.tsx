/**
 * Comments kept in memory for the browser fixture: the `VideoCommentStore`
 * contract the app fulfils with Macro comments. Threads render with the
 * app's shared message thread and the composer is the app's channel
 * composer, so the fixture looks as the app does; only where the comments
 * are kept differs. `follow` opens a thread as a comment link does.
 */

import { t } from '@app/lib/i18n';
import { ChannelInput } from '@channel/Input';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { MessageThread } from '@core/messages/MessageThread';
import { MessageTransportProvider } from '@core/messages/message-transport';
import { senderFromStorageId } from '@queries/messages/message-sender';
import type { MessageListItem } from '@service-storage/messages';
import { createMemo, createSignal, Show } from 'solid-js';
import type { VideoCommentStore } from '../context/video-comments';
import type { VideoCommentAnchor } from '../core/comments';
import { newVideoAnchor, videoThread } from '../queries/video-comments';

export const FIXTURE_ME = 'macro|alex@example.com';
const FIXTURE_REVIEWER = 'macro|blair@example.com';

const NAMES: Record<string, string> = {
  [FIXTURE_ME]: 'Alex Morgan',
  [FIXTURE_REVIEWER]: 'Blair Chen',
};

const PARENT = { type: 'document' as const, id: 'fixture-video' };

export function createMemoryComments(options: { canComment: boolean }) {
  const [roots, setRoots] = createSignal<MessageListItem[]>([]);
  const [linked, setLinked] = createSignal<{ threadId: string }>();
  let next = 0;

  const start = (
    senderId: string,
    content: string,
    anchor: VideoCommentAnchor | null
  ) => {
    next += 1;
    const id = `00000000-0000-7000-8000-${String(next).padStart(12, '0')}`;
    // Seconds apart, so threads on the whole video keep the order they came.
    const at = new Date(Date.UTC(2026, 9, 5, 12, 0, next)).toISOString();

    setRoots((list) => [
      ...list,
      {
        id,
        parent: PARENT,
        sender: senderFromStorageId(senderId),
        sender_id: senderId,
        content,
        mentions: [],
        attachments: [],
        reactions: [],
        created_at: at,
        updated_at: at,
        state: {
          root_id: id,
          user_id: senderId,
          resolved: false,
          anchor: anchor ? newVideoAnchor(anchor) : null,
          created_at: at,
          updated_at: at,
        },
        thread: { reply_count: 0, preview: [], latest_reply_at: null },
      },
    ]);
    return id;
  };

  const change = (
    id: string,
    patch: (item: MessageListItem) => MessageListItem
  ) =>
    setRoots((list) =>
      list.map((item) => (item.id === id ? patch(item) : item))
    );

  const threads = createMemo(() =>
    roots().flatMap(
      (item) => videoThread(item, (userId) => NAMES[userId] ?? userId) ?? []
    )
  );

  const store: VideoCommentStore = {
    threads,
    loading: () => false,
    failed: () => false,
    retry: () => {},
    canComment: () => options.canComment,
    async setResolved(threadId, resolved) {
      change(threadId, (item) => ({
        ...item,
        state: { ...item.state, resolved },
      }));
    },
    Thread: (props) => (
      <StaticMarkdownContext>
        {/* Edits and deletes land in memory instead of the message service. */}
        <MessageTransportProvider
          value={{
            async patch(input) {
              change(input.id, (item) => ({ ...item, content: input.content }));
            },
            async remove(input) {
              setRoots((list) => list.filter((item) => item.id !== input.id));
            },
            async react() {},
          }}
        >
          <Show when={roots().find((item) => item.id === props.threadId)}>
            {(root) => (
              <MessageThread
                data={root()}
                canWrite={options.canComment}
                hideReplyInput
                monorail
              />
            )}
          </Show>
        </MessageTransportProvider>
      </StaticMarkdownContext>
    ),
    Composer: (props) => (
      <StaticMarkdownContext>
        <ChannelInput
          input={{
            mode: 'channel',
            placeholder: t('video.commentPlaceholder'),
          }}
          autofocus={false}
          participants={() => []}
          bots={() => []}
          onStartTyping={props.onStartTyping}
          onSend={(snapshot) =>
            props.onPosted(start(FIXTURE_ME, snapshot.value, props.anchor()))
          }
        />
      </StaticMarkdownContext>
    ),
    linked,
  };

  return {
    store,
    threads,
    /** Someone else comments, as a live update would bring it. */
    arrive: (text: string, anchor: VideoCommentAnchor | null) =>
      start(FIXTURE_REVIEWER, text, anchor),
    /** Follows a comment link to a thread. */
    follow: (threadId: string) => setLinked({ threadId }),
  };
}
