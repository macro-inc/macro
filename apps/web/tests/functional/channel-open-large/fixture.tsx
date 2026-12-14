import '../../../src/index.css';
import { ThreadList } from '@app/features/channel/Channel/ThreadList';
import { ChannelMessage } from '@app/features/channel/Message/ChannelMessage';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { UserContextProvider } from '@core/context/user';
import type { MessageActions, MessageData } from '@core/messages/types';
import { EntityProvider } from '@entity';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';

/** What opening the channel did, for assertions and for profiling. */
type OpenMetrics = {
  /** Milliseconds of the click's task: rendering and its measurement microtasks. */
  task: number;
  /** Milliseconds from the click to the list's first layout. */
  ready: number | undefined;
  /** Message rows in the DOM when the click's task ended. */
  taskRows: number;
  /** Of those, the rows inside the viewport. */
  visibleRows: number;
  /** Message rows in the DOM half a second later. */
  settledRows: number;
  /** Whether the message the list opened on is inside the viewport. */
  openedOnScreen: boolean;
};

declare global {
  interface Window {
    openMetrics?: OpenMetrics;
  }
}

const params = new URLSearchParams(location.search);
/** Messages loaded in the channel: a long channel's first pages. */
const COUNT = Number(params.get('messages') ?? 400);
/** A linked message to open on, like a notification's; latest otherwise. */
const TARGET = params.get('target') ?? undefined;
const SENDERS = ['ada', 'grace', 'alan', 'edsger'].map(
  (name) => `macro|${name}@example.com`
);
const EMOJI = ['👍', '❤️', '😂', '🎉', '👀'];
const TEXT = [
  'Shipping the build now.',
  'Can you take a look at the **migration** before lunch? It touches the `messages` table and the reaction index.',
  'Sounds good to me.',
  'Here is the plan:\n\n- read the trace\n- find the long task\n- fix it\n\nThen we measure again.',
  'Ok',
  'The profile shows most of the time in rendering rows nobody can see yet. Let me check with a longer channel and come back with numbers.',
];

/** Three messages per sender run; every other message has reactions. */
function messages(): MessageData[] {
  const start = Date.parse('2026-12-01T09:00:00Z');
  return Array.from({ length: COUNT }, (_, index) => {
    const at = new Date(start + index * 60_000).toISOString();
    return {
      id: `message-${String(index).padStart(5, '0')}`,
      parent: { type: 'channel', id: 'channel-1' },
      content: `${TEXT[index % TEXT.length]} (${index})`,
      sender_id: SENDERS[Math.floor(index / 3) % SENDERS.length] ?? '',
      created_at: at,
      updated_at: at,
      attachments: [],
      reactions:
        index % 2 === 0
          ? EMOJI.slice(0, 1 + (index % 4)).map((emoji, position) => ({
              emoji,
              users: SENDERS.slice(0, 1 + ((index + position) % 3)),
            }))
          : [],
    };
  });
}

const ACTIONS: MessageActions = {
  onReply: () => undefined,
  onReact: () => undefined,
  onCopyLink: () => undefined,
  onCopyMessageText: () => undefined,
};

function ChannelOpenFixture() {
  const all = messages();
  const byId = new Map(all.map((message) => [message.id, message]));
  const keys = all.map((message) => message.id);
  const opensOn = TARGET ?? keys.at(-1);
  const [open, setOpen] = createSignal(false);
  let list: HTMLDivElement | undefined;
  let clickedAt = 0;
  let readyAt: number | undefined;

  const rows = () => [...(list?.querySelectorAll('[data-message-id]') ?? [])];
  const onScreen = (element: Element | null | undefined) => {
    const viewport = list?.getBoundingClientRect();
    const rect = element?.getBoundingClientRect();
    return (
      !!viewport &&
      !!rect &&
      rect.bottom > viewport.top &&
      rect.top < viewport.bottom
    );
  };

  const openChannel = () => {
    clickedAt = performance.now();
    setOpen(true);
    // Runs once the click's task and its microtasks are done, before paint.
    const taskEnd = new MessageChannel();
    taskEnd.port1.onmessage = () => {
      const task = performance.now() - clickedAt;
      const taskRows = rows();
      const visibleRows = taskRows.filter(onScreen).length;
      setTimeout(() => {
        window.openMetrics = {
          task,
          ready: readyAt === undefined ? undefined : readyAt - clickedAt,
          taskRows: taskRows.length,
          visibleRows,
          settledRows: rows().length,
          openedOnScreen: onScreen(
            list?.querySelector(`[data-message-id="${opensOn}"]`)
          ),
        };
      }, 500);
    };
    taskEnd.port2.postMessage(undefined);
  };

  return (
    <div class="flex h-screen flex-col">
      <button type="button" onClick={openChannel}>
        Open channel
      </button>
      <Show when={open()}>
        <div ref={list} class="relative min-h-0 flex-1">
          <ThreadList
            keys={() => keys}
            targetId={TARGET}
            initialPosition={
              TARGET ? { type: 'element', id: TARGET } : { type: 'latest' }
            }
            onReady={(navigation) => {
              readyAt ??= performance.now();
              if (TARGET) navigation.scrollToMessage(TARGET);
            }}
          >
            {(item) => {
              const message = byId.get(item.id);
              const index = keys.indexOf(item.id);
              const previous = index > 0 ? all[index - 1] : undefined;
              return (
                <Show when={message}>
                  {(row) => (
                    <ChannelMessage
                      message={row()}
                      actions={ACTIONS}
                      parent={{ type: 'channel', id: 'channel-1' }}
                      listMeta={{
                        index,
                        isNewMessage: false,
                        isFirstNewMessage: false,
                        previousTopLevelCreatedAt: previous?.created_at,
                        isGroupedWithPrevious:
                          previous?.sender_id === row().sender_id,
                      }}
                    />
                  )}
                </Show>
              );
            }}
          </ThreadList>
        </div>
      </Show>
    </div>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(
  () => (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <EntityProvider>
            <UserContextProvider>
              <EmailLinksContextProvider>
                <ChannelOpenFixture />
              </EmailLinksContextProvider>
            </UserContextProvider>
          </EntityProvider>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  ),
  root
);
