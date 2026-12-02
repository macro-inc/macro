import type { NotificationMuteMenuProps } from '@notifications/components/NotificationMuteMenu';
import type { UnifiedNotification } from '@notifications/types';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@solidjs/testing-library';
import { createSignal, type JSX, onMount, Show } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type {
  FeedReplyComposerProps,
  NotificationsFeedHost,
} from '../context/notifications-feed-host';
import {
  type NotificationInboxRow,
  type NotificationsInboxContext,
  NotificationsInboxProvider,
} from '../context/notifications-inbox-context';
import type { InboxRowType } from '../core/inbox-row';
import {
  NotificationsFeed,
  type NotificationsFeedHandle,
  type NotificationsFeedProps,
} from './notifications-feed';

const virtual = vi.hoisted(() => ({
  scrollToIndex: vi.fn<(index: number, options?: { align?: string }) => void>(),
}));

// jsdom lays nothing out, so the virtualizer would mount no card: every card
// mounts, and the scroll a shown row asks for is recorded.
vi.mock('virtua/solid', async () => {
  const { For } = await import('solid-js');
  return {
    Virtualizer: (props: {
      data: readonly string[];
      children: (rowId: string, index: () => number) => JSX.Element;
      ref?: (handle: unknown) => void;
    }) => {
      props.ref?.({ scrollToIndex: virtual.scrollToIndex });
      return (
        <For each={props.data}>{(rowId, i) => props.children(rowId, i)}</For>
      );
    },
  };
});
vi.mock('@solid-primitives/resize-observer', () => ({
  createElementSize: () => ({ width: 1200, height: 800 }),
}));
vi.mock(
  '@core/component/LexicalMarkdown/component/core/StaticMarkdown',
  () => ({ StaticMarkdown: (props: { markdown: string }) => props.markdown })
);
// Times read today's date; the feed only places them.
vi.mock('@entity/utils/timestamp', () => ({
  formatTimestamp: () => ' 10:00 ',
}));
// Avatars read the app's people and channel pictures.
vi.mock('./inbox-row-avatar', () => ({ InboxRowAvatar: () => null }));
vi.mock('../components/inbox-sender-avatar', () => ({
  InboxSenderAvatar: () => null,
}));

const message = (id: string, sender: string, text: string) =>
  ({
    id,
    entity_type: 'channel',
    entity_id: 'channel',
    sender_id: `macro|${sender.toLowerCase()}@example.test`,
    created_at: '2026-01-01T10:00:00Z',
    notification_metadata: {
      tag: 'channel_message_send',
      content: {
        messageId: id,
        senderDisplayName: sender,
        channelType: 'directMessage',
        channelName: sender,
        messageContent: text,
      },
    },
  }) as unknown as UnifiedNotification;

const dmRow = (
  id: string,
  sender: string,
  texts: readonly string[],
  overrides: Partial<NotificationInboxRow> = {}
): NotificationInboxRow => ({
  id,
  type: 'channel_messages',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: 1,
  actor: { kind: 'user', id: `macro|${sender.toLowerCase()}@example.test` },
  actions: [],
  unseen: true,
  count: texts.length,
  content: {
    entity: { type: 'channel', id: `channel-${id}`, name: sender } as never,
    notifications: texts.map((text, index) =>
      message(`${id}-${index}`, sender, text)
    ),
  },
  ...overrides,
});

const taskRow = (id: string, type: InboxRowType = 'task') =>
  ({
    id,
    type,
    alsoListedAs: [],
    revision: 'rev',
    latestAt: 1,
    actor: { kind: 'user', id: 'macro|ana@example.test' },
    actions: [],
    unseen: false,
    count: 1,
    content: {
      entity: { type: 'task', id: `task-${id}`, name: 'Ship it' } as never,
      notifications: [
        {
          id: `${id}-assigned`,
          entity_type: 'task',
          entity_id: `task-${id}`,
          sender_id: 'macro|ana@example.test',
          created_at: '2026-01-01T10:00:00Z',
          notification_metadata: {
            tag: 'task_assigned',
            content: { taskName: 'Ship it' },
          },
        } as unknown as UnifiedNotification,
      ],
    },
  }) satisfies NotificationInboxRow;

const emailRow = (id: string, isRead: boolean): NotificationInboxRow => ({
  id,
  type: 'email',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: 1,
  actions: [],
  unseen: !isRead,
  count: 1,
  content: {
    entity: {
      type: 'email',
      id: `thread-${id}`,
      name: 'Office visit',
      isRead,
    } as never,
    notifications: [
      {
        id: `${id}-mail`,
        entity_type: 'email',
        entity_id: `thread-${id}`,
        created_at: '2026-01-01T10:00:00Z',
        notification_metadata: {
          tag: 'new_email',
          content: { threadId: `thread-${id}`, subject: 'Office visit' },
        },
      } as unknown as UnifiedNotification,
    ],
  },
});

const comment = (id: string, threadId: string) =>
  ({
    id,
    entity_type: 'document',
    entity_id: 'document-plan',
    sender_id: 'macro|ana@example.test',
    created_at: '2026-01-01T10:00:00Z',
    notification_metadata: {
      tag: 'commented_on_document',
      content: {
        documentName: 'Plan',
        fileType: 'md',
        commentId: id,
        threadId,
        text: 'A day between the two?',
      },
    },
  }) as unknown as UnifiedNotification;

const commentRow = (
  id: string,
  notifications: UnifiedNotification[],
  overrides: Partial<NotificationInboxRow> = {}
): NotificationInboxRow => ({
  id,
  type: 'discussion_messages',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: 1,
  actor: { kind: 'user', id: 'macro|ana@example.test' },
  actions: [],
  unseen: true,
  count: notifications.length,
  content: {
    entity: {
      type: 'document',
      id: 'document-plan',
      name: 'Plan',
      fileType: 'md',
    } as never,
    notifications,
  },
  ...overrides,
});

const CONTEXT = {
  userName: (id: string) => (id.startsWith('macro|ana') ? 'Ana' : 'Leo'),
  senderName: () => undefined,
} as unknown as NotificationsInboxContext;

type Composer = { props: FeedReplyComposerProps; focused: () => boolean };

function setup(
  initialRows: readonly NotificationInboxRow[],
  overrides: Partial<NotificationsFeedProps> = {}
) {
  const [rows, setRows] = createSignal(initialRows);
  const [selectedId, setSelectedId] = createSignal<string>();
  const [focusedId, setFocusedId] = createSignal<string>();
  const [previewId, setPreviewId] = createSignal<string>();
  const [muteable, setMuteable] = createSignal(false);
  // The messages whose thread shows its fallback: unread yet, or unreadable.
  const [unreadable, setUnreadable] = createSignal<readonly string[]>([]);
  const composers: Composer[] = [];
  const copyLink = vi.fn<NotificationsFeedHost['copyLink']>(async () => true);
  const markUnread = vi.fn<(threadId: string) => void>();
  let handle: NotificationsFeedHandle | undefined;

  const host: NotificationsFeedHost = {
    // Stands in for the channel input: its props are the contract under test.
    ReplyComposer: (props) => {
      let input: HTMLInputElement | undefined;
      composers.push({
        props,
        focused: () => document.activeElement === input,
      });
      onMount(() => props.onReady({ focus: () => input?.focus() }));
      return (
        <input
          ref={input}
          aria-label={props.placeholder}
          data-channel={props.channelId}
          data-thread={props.threadId ?? ''}
        />
      );
    },
    // Stand in for the app's own components: what each is asked to show is
    // the contract under test, and each holds a control the reader can use.
    MessageThread: (props) => (
      <div
        data-testid="message-thread"
        data-channel={props.channelId}
        data-message={props.messageId}
        data-revision={props.revision}
        data-expanded={String(props.expanded)}
      >
        <button type="button">React to {props.messageId}</button>
        <Show when={unreadable().includes(props.messageId)}>
          <div data-testid="thread-fallback">{props.fallback}</div>
        </Show>
      </div>
    ),
    EmailThread: (props) => (
      <div
        data-testid="email-thread"
        data-thread={props.threadId}
        data-opened={String(props.opened)}
      >
        <p>The thread’s messages</p>
        <button type="button">Reply all</button>
      </div>
    ),
    CommentThread: (props) => (
      <div
        data-testid="comment-thread"
        data-document={props.document.id}
        data-thread={props.threadId}
        data-opened={String(props.opened)}
      >
        <p>The comment</p>
        <input aria-label="Send a reply" />
        <button type="button">React to comment</button>
      </div>
    ),
    muteMenu: () =>
      muteable()
        ? ({
            label: 'Mute notifications',
            unmuteLabel: 'Unmute notifications',
            muted: false,
            onMute: () => {},
            onSnooze: () => {},
          } satisfies NotificationMuteMenuProps)
        : undefined,
    copyLink,
    markUnread: (entity) =>
      entity.type === 'email' && entity.isRead
        ? () => markUnread(entity.id)
        : undefined,
  };

  const handlers = {
    onSelect: vi.fn<(row: NotificationInboxRow) => void>(),
    onAct: vi.fn<(row: NotificationInboxRow) => void>(),
    onDone: vi.fn<(row: NotificationInboxRow) => void>(),
    onOpen:
      vi.fn<
        (row: NotificationInboxRow, options: { newSplit: boolean }) => void
      >(),
    onAction: vi.fn(),
    onEscapeToList: vi.fn<() => void>(),
    onNearEnd: vi.fn<() => void>(),
  };

  render(() => (
    <NotificationsInboxProvider value={CONTEXT}>
      <NotificationsFeed
        ref={(feed) => {
          handle = feed;
        }}
        rows={rows()}
        host={host}
        selectedId={selectedId()}
        focusedId={focusedId()}
        previewId={previewId()}
        preview={<div data-testid="embedded-preview">The task itself</div>}
        pendingDecision={() => undefined}
        {...handlers}
        {...overrides}
      />
    </NotificationsInboxProvider>
  ));

  return {
    setRows,
    setSelectedId,
    setFocusedId,
    setPreviewId,
    setMuteable,
    setUnreadable,
    composers,
    copyLink,
    markUnread,
    handlers,
    focusReply: (rowId: string) => handle?.focusReply(rowId),
    scroller: () => handle?.scroller(),
  };
}

const cards = () =>
  screen
    .getAllByRole('article')
    .map((card) => card.getAttribute('data-feed-card'));
const card = (rowId: string) => {
  const found = document.querySelector<HTMLElement>(
    `[data-feed-card="${rowId}"]`
  );
  if (!found) throw new Error(`No card for ${rowId}`);
  return found;
};

const rail = (rowId: string) => {
  const found = document.querySelector<HTMLElement>(
    `[data-feed-rail="${rowId}"]`
  );
  if (!found) throw new Error(`No rail for ${rowId}`);
  return found;
};
/** The messages a conversation's card embeds, in order. */
const threads = (rowId: string) =>
  within(card(rowId))
    .queryAllByTestId('message-thread')
    .map((thread) => thread.getAttribute('data-message'));
/** Open a row's More menu from the keyboard, as its trigger opens. */
const openMore = (rowId: string) => {
  const more = within(rail(rowId)).getByRole('button', {
    name: 'More actions',
  });
  more.focus();
  fireEvent.keyDown(more, { key: 'Enter' });
  return screen.getByRole('menu');
};

/** Choose a menu item from the keyboard, as the menu was opened. */
const choose = (item: HTMLElement) => {
  item.focus();
  fireEvent.keyDown(item, { key: 'Enter' });
};

beforeEach(() => {
  virtual.scrollToIndex.mockClear();
  // An opening menu scrolls to its item, which jsdom doesn't implement.
  vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
});
afterEach(cleanup);

describe('NotificationsFeed', () => {
  it('shows one card per row in the list’s order, and follows the list', () => {
    const ana = dmRow('ana', 'Ana', ['Second from Ana', 'First from Ana']);
    const leo = dmRow('leo', 'Leo', ['Hello from Leo']);
    const { setRows } = setup([ana, leo, taskRow('task')]);

    expect(cards()).toEqual(['ana', 'leo', 'task']);
    expect(
      within(card('ana')).getByText('Message · 2 notifications')
    ).toBeTruthy();
    expect(within(card('leo')).getByText('Message')).toBeTruthy();

    // The list's filter leaves one row, then a new row lands above it.
    setRows([leo]);
    expect(cards()).toEqual(['leo']);
    setRows([dmRow('mara', 'Mara', ['Hello from Mara']), leo]);
    expect(cards()).toEqual(['mara', 'leo']);
  });

  it('shows a conversation as its own messages, one per top-level message, oldest first', () => {
    const reply = (id: string, threadId: string) =>
      ({
        id,
        entity_type: 'channel',
        entity_id: 'channel',
        sender_id: 'macro|leo@example.test',
        created_at: '2026-01-01T10:00:00Z',
        notification_metadata: {
          tag: 'channel_mention',
          content: { messageId: id, threadId, messageContent: 'ping' },
        },
      }) as unknown as UnifiedNotification;
    const ana = dmRow('ana', 'Ana', ['Second from Ana', 'First from Ana']);
    const mentions = dmRow('mentions', 'Leo', [], {
      type: 'channel_mention',
      count: 3,
      content: {
        entity: { type: 'channel', id: 'channel-team', name: 'team' } as never,
        // Two replies in one thread, then a top-level mention before them.
        notifications: [
          reply('reply-2', 'root-1'),
          reply('reply-1', 'root-1'),
          reply('top-1', 'top-1'),
        ],
      },
    });
    setup([ana, mentions]);

    // A stack is one card, with each of its messages as the channel shows it.
    expect(threads('ana')).toEqual(['ana-1', 'ana-0']);
    expect(
      within(card('ana'))
        .getAllByTestId('message-thread')
        .map((thread) => thread.getAttribute('data-channel'))
    ).toEqual(['channel-ana', 'channel-ana']);
    // A notification inside a thread stands for the thread, once.
    expect(threads('mentions')).toEqual(['top-1', 'root-1']);
    // No text copy of the messages beside the messages themselves.
    expect(document.querySelector('[data-feed-message]')).toBeNull();
  });

  it('keeps a card, its messages and what is typed in it when its row changes', () => {
    const { setRows, composers } = setup([dmRow('ana', 'Ana', ['One'])]);
    const input = screen.getByRole<HTMLInputElement>('textbox', {
      name: 'Reply to Ana',
    });
    fireEvent.input(input, { target: { value: 'On it' } });
    const [first] = within(card('ana')).getAllByTestId('message-thread');

    // A new message lands on the row: `ana-0` is now the newer of two.
    setRows([
      dmRow('ana', 'Ana', [], {
        count: 2,
        revision: 'rev-2',
        content: {
          entity: {
            type: 'channel',
            id: 'channel-ana',
            name: 'Ana',
          } as never,
          notifications: [
            message('ana-new', 'Ana', 'Two'),
            message('ana-0', 'Ana', 'One'),
          ],
        },
      }),
    ]);

    expect(screen.getByRole('textbox', { name: 'Reply to Ana' })).toBe(input);
    expect(input.value).toBe('On it');
    expect(composers).toHaveLength(1);
    expect(threads('ana')).toEqual(['ana-0', 'ana-new']);
    // Its messages are told the row has news: they read again.
    expect(first.getAttribute('data-revision')).toBe('rev-2');
    // The message already shown is the same one, not a new mount of it.
    expect(within(card('ana')).getAllByTestId('message-thread')[0]).toBe(first);
  });

  it('puts a row’s actions on a rail beside its card: done, open and More', () => {
    const ana = dmRow('ana', 'Ana', ['Hi']);
    const leo = dmRow('leo', 'Leo', ['Hi']);
    const { handlers } = setup([ana, leo]);

    expect(
      within(rail('leo'))
        .getAllByRole('button')
        .map((button) => button.getAttribute('aria-label'))
    ).toEqual(['Mark done', 'Open', 'More actions']);
    // The card itself has no X and no row of buttons under its content.
    expect(
      within(card('leo')).queryByRole('button', { name: 'Mark done' })
    ).toBeNull();
    expect(
      within(card('leo')).queryByRole('button', { name: 'Open' })
    ).toBeNull();
    expect(card('leo').querySelector('[data-slot="card-footer"]')).toBeNull();
    // The rail is beside the card, not inside it.
    expect(card('leo').contains(rail('leo'))).toBe(false);

    fireEvent.click(
      within(rail('leo')).getByRole('button', { name: 'Mark done' })
    );
    expect(handlers.onDone).toHaveBeenCalledExactlyOnceWith(leo);
    // Not a press on the card itself.
    expect(handlers.onSelect).not.toHaveBeenCalled();
  });

  it('outlines the shown row’s card and scrolls it into view', async () => {
    const { setSelectedId } = setup([
      dmRow('ana', 'Ana', ['Hi']),
      dmRow('leo', 'Leo', ['Hi']),
      dmRow('mara', 'Mara', ['Hi']),
    ]);
    expect(virtual.scrollToIndex).not.toHaveBeenCalled();

    setSelectedId('mara');

    await waitFor(() =>
      expect(virtual.scrollToIndex).toHaveBeenLastCalledWith(2, {
        align: 'nearest',
      })
    );
    expect(card('mara').getAttribute('aria-current')).toBe('true');
    expect(card('ana').getAttribute('aria-current')).toBe('false');

    setSelectedId('ana');
    await waitFor(() =>
      expect(virtual.scrollToIndex).toHaveBeenLastCalledWith(0, {
        align: 'nearest',
      })
    );
    expect(card('mara').getAttribute('aria-current')).toBe('false');
  });

  it('marks the card the list’s keys are on and scrolls it into view, without showing it', async () => {
    const { setFocusedId, handlers } = setup([
      dmRow('ana', 'Ana', ['Hi']),
      dmRow('leo', 'Leo', ['Hi']),
    ]);
    expect(card('leo').hasAttribute('data-feed-focused')).toBe(false);

    setFocusedId('leo');

    await waitFor(() =>
      expect(virtual.scrollToIndex).toHaveBeenLastCalledWith(1, {
        align: 'nearest',
      })
    );
    expect(card('leo').hasAttribute('data-feed-focused')).toBe(true);
    expect(card('ana').hasAttribute('data-feed-focused')).toBe(false);
    // The keys being on a card neither shows its row nor reads it.
    expect(card('leo').getAttribute('aria-current')).toBe('false');
    expect(handlers.onSelect).not.toHaveBeenCalled();
  });

  it('asks for the next page as each page lands, with nothing to scroll', async () => {
    const { setRows, handlers } = setup([dmRow('ana', 'Ana', ['Hi'])]);
    // jsdom lays nothing out: the cards end above the fold.
    await waitFor(() => expect(handlers.onNearEnd).toHaveBeenCalledOnce());

    setRows([dmRow('ana', 'Ana', ['Hi']), dmRow('leo', 'Leo', ['Hi'])]);
    await waitFor(() => expect(handlers.onNearEnd).toHaveBeenCalledTimes(2));
  });

  it('hands out its scroller, where the keyboard rests between cards', () => {
    const { scroller } = setup([dmRow('ana', 'Ana', ['Hi'])]);

    expect(scroller()).toBe(screen.getByRole('feed'));
    expect(scroller()?.tabIndex).toBe(-1);
  });

  it('scrolls to a shown row once the list holds it, not on every change', async () => {
    const leo = dmRow('leo', 'Leo', ['Hi']);
    const { setRows, setSelectedId } = setup([dmRow('ana', 'Ana', ['Hi'])]);
    setSelectedId('leo');
    setRows([dmRow('ana', 'Ana', ['Hi']), leo]);
    await waitFor(() =>
      expect(virtual.scrollToIndex).toHaveBeenCalledExactlyOnceWith(1, {
        align: 'nearest',
      })
    );

    // A new row above doesn't pull the reader back to the shown card.
    setRows([dmRow('mara', 'Mara', ['Hi']), dmRow('ana', 'Ana', ['Hi']), leo]);
    await Promise.resolve();
    expect(virtual.scrollToIndex).toHaveBeenCalledOnce();
  });

  it('shows or reads no row by mounting its card, whatever the card embeds', () => {
    const { handlers } = setup([
      dmRow('ana', 'Ana', ['Hi']),
      emailRow('mail', false),
      commentRow('comment', [comment('c-1', 'c-1')]),
      taskRow('task'),
    ]);

    expect(handlers.onSelect).not.toHaveBeenCalled();
    expect(handlers.onAct).not.toHaveBeenCalled();
    // What a card embeds is told its row isn't shown, so it reads nothing.
    expect(screen.getByTestId('email-thread').getAttribute('data-opened')).toBe(
      'false'
    );
    expect(
      screen.getByTestId('comment-thread').getAttribute('data-opened')
    ).toBe('false');
  });

  it('shows a row when its card is pressed, but not when it is already shown', () => {
    const ana = dmRow('ana', 'Ana', ['Hi']);
    const { handlers, setSelectedId } = setup([ana]);

    fireEvent.click(card('ana'));
    expect(handlers.onSelect).toHaveBeenCalledExactlyOnceWith(ana);

    setSelectedId('ana');
    fireEvent.click(card('ana'));
    expect(handlers.onSelect).toHaveBeenCalledOnce();
  });

  it('shows a conversation’s row when the reader reacts or replies in one of its messages', () => {
    const ana = dmRow('ana', 'Ana', ['Hi']);
    const { handlers } = setup([ana]);

    fireEvent.click(
      within(card('ana')).getByRole('button', { name: 'React to ana-0' })
    );

    // Once: the press on a control is the message's, not also the card's.
    expect(handlers.onSelect).toHaveBeenCalledExactlyOnceWith(ana);
  });

  it('keeps the channel input under a conversation’s messages, also for a thread’s row', () => {
    const thread = dmRow('thread', 'Leo', ['A reply'], {
      type: 'channel_thread',
      threadId: 'root-message',
    });
    const { composers } = setup([
      dmRow('ana', 'Ana', ['Hi']),
      thread,
      taskRow('task'),
    ]);

    // A new message to the channel; a thread is answered in its own message.
    expect(
      composers.map(({ props }) => ({
        channelId: props.channelId,
        threadId: props.threadId,
      }))
    ).toEqual([
      { channelId: 'channel-ana', threadId: undefined },
      { channelId: 'channel-thread', threadId: undefined },
    ]);
    expect(threads('thread')).toEqual(['root-message']);
    expect(
      within(card('thread')).getByRole('textbox', { name: 'Reply to Leo' })
    ).toBeTruthy();
    // The input comes after the messages it follows.
    const [message] = within(card('ana')).getAllByTestId('message-thread');
    const input = within(card('ana')).getByRole('textbox');
    expect(
      message.compareDocumentPosition(input) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    // A task has nothing to reply to.
    expect(within(card('task')).queryByRole('textbox')).toBeNull();
  });

  it('shows the row a message is written on, and the message once sent', () => {
    const ana = dmRow('ana', 'Ana', ['Can you look?']);
    const { composers, handlers } = setup([ana]);

    fireEvent.focusIn(screen.getByRole('textbox', { name: 'Reply to Ana' }));
    expect(handlers.onSelect).toHaveBeenCalledExactlyOnceWith(ana);

    // The message the server accepted joins the conversation's own.
    composers[0]?.props.onSent('sent-1');
    expect(threads('ana')).toEqual(['ana-0', 'sent-1']);
  });

  it('puts the keyboard in a row’s channel input, also one mounted later', async () => {
    const { composers, focusReply, setRows, handlers } = setup([
      dmRow('ana', 'Ana', ['Hi']),
    ]);

    focusReply('ana');
    await waitFor(() => expect(composers[0]?.focused()).toBe(true));

    // The card of a row further down mounts after it is asked for, and
    // takes the keyboard once it has been laid out.
    focusReply('leo');
    setRows([dmRow('ana', 'Ana', ['Hi']), dmRow('leo', 'Leo', ['Hi'])]);
    await waitFor(() => expect(composers[1]?.focused()).toBe(true));

    composers[1]?.props.onEscape();
    expect(handlers.onEscapeToList).toHaveBeenCalledOnce();
  });

  it('takes the keyboard back when Esc closes an input inside a card', async () => {
    const { handlers } = setup([
      commentRow('comment', [comment('c-1', 'c-1')]),
    ]);
    const reply = within(card('comment')).getByRole<HTMLInputElement>(
      'textbox',
      { name: 'Send a reply' }
    );

    // Esc with the keyboard still in the card: nothing to take back.
    reply.focus();
    fireEvent.keyDown(reply, { key: 'Escape' });
    await new Promise<void>((resolve) =>
      requestAnimationFrame(() => resolve())
    );
    expect(handlers.onEscapeToList).not.toHaveBeenCalled();

    // The thread closes its reply input on Esc, and the keyboard goes with it.
    fireEvent.keyDown(reply, { key: 'Escape' });
    reply.blur();
    await waitFor(() => expect(handlers.onEscapeToList).toHaveBeenCalledOnce());
  });

  it('shows an email’s row as its thread, held until the reader opens the row', () => {
    const mail = emailRow('mail', false);
    const { handlers, setSelectedId } = setup([mail]);

    const thread = within(card('mail')).getByTestId('email-thread');
    expect(thread.getAttribute('data-thread')).toBe('thread-mail');
    expect(thread.getAttribute('data-opened')).toBe('false');
    // The thread is the card: no text copy, and no channel input.
    expect(card('mail').querySelector('[data-feed-message]')).toBeNull();
    expect(card('mail').querySelector('[data-feed-reply]')).toBeNull();

    setSelectedId('mail');
    expect(thread.getAttribute('data-opened')).toBe('true');
    // The same thread, not a new mount of it.
    expect(within(card('mail')).getByTestId('email-thread')).toBe(thread);
    expect(handlers.onSelect).not.toHaveBeenCalled();
  });

  it('keeps a card’s embeds released once opened, also after another card is chosen', () => {
    const { setSelectedId } = setup([
      emailRow('mail', false),
      emailRow('other', false),
      commentRow('comment', [comment('c-1', 'c-1')]),
    ]);
    const opened = (rowId: string, testId: string) =>
      within(card(rowId)).getByTestId(testId).getAttribute('data-opened');

    setSelectedId('mail');
    expect(opened('mail', 'email-thread')).toBe('true');
    expect(opened('other', 'email-thread')).toBe('false');

    // The reader moves on: the mail they opened keeps its images and its
    // read, and the next one is released in turn.
    setSelectedId('other');
    expect(opened('mail', 'email-thread')).toBe('true');
    expect(opened('other', 'email-thread')).toBe('true');

    setSelectedId('comment');
    expect(opened('comment', 'comment-thread')).toBe('true');
    setSelectedId(undefined);
    expect(opened('comment', 'comment-thread')).toBe('true');
    expect(opened('mail', 'email-thread')).toBe('true');
  });

  it('releases an email’s thread as soon as the reader works in its card', () => {
    const mail = emailRow('mail', false);
    const { handlers } = setup([mail]);

    // Pressing Reply all in the thread is the reader at work in the card:
    // the row is shown, and the thread released at once, selected or not yet.
    fireEvent.click(
      within(card('mail')).getByRole('button', { name: 'Reply all' })
    );
    expect(handlers.onSelect).toHaveBeenCalledExactlyOnceWith(mail);
    expect(
      within(card('mail'))
        .getByTestId('email-thread')
        .getAttribute('data-opened')
    ).toBe('true');
  });

  it('marks a shown row seen again when the reader works in it after news', () => {
    const ana = dmRow('ana', 'Ana', ['Hi']);
    const { handlers, setRows, setSelectedId } = setup([ana]);
    setSelectedId('ana');

    // Shown and still unseen (its mail's read is the mailbox's, or a new
    // message landed): acting in it marks it seen, once.
    fireEvent.click(
      within(card('ana')).getByRole('button', { name: 'React to ana-0' })
    );
    expect(handlers.onAct).toHaveBeenCalledExactlyOnceWith(ana);
    expect(handlers.onSelect).not.toHaveBeenCalled();
    fireEvent.focusIn(screen.getByRole('textbox', { name: 'Reply to Ana' }));
    expect(handlers.onAct).toHaveBeenCalledOnce();

    // Seen, then a new message lands on the shown row.
    setRows([{ ...ana, unseen: false }]);
    fireEvent.focusIn(screen.getByRole('textbox', { name: 'Reply to Ana' }));
    expect(handlers.onAct).toHaveBeenCalledOnce();
    const news = { ...ana, revision: 'rev-2' };
    setRows([news]);
    fireEvent.focusIn(screen.getByRole('textbox', { name: 'Reply to Ana' }));
    expect(handlers.onAct).toHaveBeenLastCalledWith(news);
    expect(handlers.onAct).toHaveBeenCalledTimes(2);
  });

  it('opens a thread’s replies only where the row is about a reply inside it', () => {
    const reply = (id: string, threadId: string) =>
      ({
        id,
        entity_type: 'channel',
        entity_id: 'channel',
        sender_id: 'macro|leo@example.test',
        created_at: '2026-01-01T10:00:00Z',
        notification_metadata: {
          tag: 'channel_mention',
          content: { messageId: id, threadId, messageContent: 'ping' },
        },
      }) as unknown as UnifiedNotification;
    setup([
      dmRow('mentions', 'Leo', [], {
        type: 'channel_mention',
        count: 2,
        content: {
          entity: {
            type: 'channel',
            id: 'channel-team',
            name: 'team',
          } as never,
          notifications: [reply('reply-1', 'root-1'), reply('top-1', 'top-1')],
        },
      }),
      dmRow('thread', 'Leo', ['A reply'], {
        type: 'channel_thread',
        threadId: 'root-message',
      }),
    ]);

    const expanded = (rowId: string) =>
      within(card(rowId))
        .getAllByTestId('message-thread')
        .map((thread) => [
          thread.getAttribute('data-message'),
          thread.getAttribute('data-expanded'),
        ]);
    // A folded thread would hide the reply the row is about.
    expect(expanded('mentions')).toEqual([
      ['top-1', 'false'],
      ['root-1', 'true'],
    ]);
    expect(expanded('thread')).toEqual([['root-message', 'true']]);
    // The messages scroll inside the card, not the card with them.
    expect(
      card('thread').querySelector('[data-feed-threads]')?.className
    ).toContain('overflow-y-auto');
  });

  it('gives each message what its own notifications say, to show while it can’t be shown', () => {
    const { setUnreadable } = setup([
      dmRow('ana', 'Ana', ['Second from Ana', 'First from Ana']),
    ]);
    expect(screen.queryByTestId('thread-fallback')).toBeNull();

    // The older message can't be read: its thread shows the row's text for
    // that message alone, and the other message is untouched.
    setUnreadable(['ana-1']);
    const fallbacks = screen.getAllByTestId('thread-fallback');
    expect(fallbacks).toHaveLength(1);
    expect(
      [...fallbacks[0].querySelectorAll('[data-feed-message]')].map(
        (line) => line.textContent
      )
    ).toEqual(['Ana 10:00 First from Ana']);
  });

  it('shows a document comment’s row as its comment threads, oldest first', () => {
    setup([
      commentRow('comment', [
        comment('c-3', 'c-1'),
        comment('c-2', 'c-2'),
        comment('c-1', 'c-1'),
      ]),
    ]);

    expect(
      within(card('comment'))
        .getAllByTestId('comment-thread')
        .map((thread) => [
          thread.getAttribute('data-document'),
          thread.getAttribute('data-thread'),
        ])
    ).toEqual([
      ['document-plan', 'c-1'],
      ['document-plan', 'c-2'],
    ]);
    expect(card('comment').querySelector('[data-feed-message]')).toBeNull();
  });

  it('marks a comment’s row seen when the reader answers in its card, without showing it', () => {
    const row = commentRow('comment', [comment('c-1', 'c-1')]);
    const { handlers, setRows } = setup([row]);

    fireEvent.focusIn(
      within(card('comment')).getByRole('textbox', { name: 'Send a reply' })
    );
    expect(handlers.onAct).toHaveBeenCalledExactlyOnceWith(row);
    // Showing the row would mount its document under the reply.
    expect(handlers.onSelect).not.toHaveBeenCalled();

    // More of the same answer adds nothing.
    fireEvent.click(
      within(card('comment')).getByRole('button', { name: 'React to comment' })
    );
    expect(handlers.onAct).toHaveBeenCalledOnce();
    // The reader is at work in the thread: it is released, unshown as it is.
    expect(
      within(card('comment'))
        .getByTestId('comment-thread')
        .getAttribute('data-opened')
    ).toBe('true');

    // A new comment on the row is seen by the reader's next act.
    const newer = commentRow('comment', [comment('c-2', 'c-1')], {
      revision: 'rev-2',
    });
    setRows([newer]);
    fireEvent.click(
      within(card('comment')).getByRole('button', { name: 'React to comment' })
    );
    expect(handlers.onAct).toHaveBeenLastCalledWith(newer);
    expect(handlers.onAct).toHaveBeenCalledTimes(2);

    // A press on the comment beside its controls is a press on the card.
    fireEvent.click(within(card('comment')).getByText('The comment'));
    expect(handlers.onSelect).toHaveBeenCalledExactlyOnceWith(newer);
    expect(handlers.onAct).toHaveBeenCalledTimes(2);
  });

  it('keeps every other kind of row as what its notifications say', () => {
    setup([taskRow('task')]);

    const lines = [...card('task').querySelectorAll('[data-feed-message]')];
    expect(lines).toHaveLength(1);
    expect(lines[0]?.textContent).toContain('Ana');
    expect(within(card('task')).queryByTestId('message-thread')).toBeNull();
    expect(within(card('task')).queryByTestId('email-thread')).toBeNull();
    expect(within(card('task')).queryByTestId('comment-thread')).toBeNull();
  });

  it('embeds the view’s preview only in the card of the row it shows', () => {
    const { setPreviewId, setSelectedId } = setup([
      taskRow('task-a'),
      taskRow('task-b'),
    ]);
    expect(screen.queryByTestId('embedded-preview')).toBeNull();

    setSelectedId('task-b');
    setPreviewId('task-b');
    expect(
      within(card('task-b')).getByTestId('embedded-preview').textContent
    ).toBe('The task itself');
    expect(within(card('task-a')).queryByTestId('embedded-preview')).toBeNull();

    setPreviewId(undefined);
    expect(screen.queryByTestId('embedded-preview')).toBeNull();
  });

  it('embeds a shown comment’s document under its comment threads', () => {
    const { setPreviewId, setSelectedId } = setup([
      commentRow('comment', [comment('c-1', 'c-1')]),
    ]);

    setSelectedId('comment');
    setPreviewId('comment');

    const thread = within(card('comment')).getByTestId('comment-thread');
    const preview = within(card('comment')).getByTestId('embedded-preview');
    expect(thread.getAttribute('data-opened')).toBe('true');
    expect(
      thread.compareDocumentPosition(preview) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
  });

  it('opens a row in place of the inbox, or beside it with Shift', () => {
    const task = taskRow('task');
    const { handlers } = setup([task]);
    const open = within(rail('task')).getByRole('button', { name: 'Open' });

    fireEvent.click(open);
    expect(handlers.onOpen).toHaveBeenLastCalledWith(task, { newSplit: false });
    fireEvent.click(open, { shiftKey: true });
    expect(handlers.onOpen).toHaveBeenLastCalledWith(task, { newSplit: true });
    expect(handlers.onSelect).not.toHaveBeenCalled();
  });

  it('copies a row’s link and opens it in a new split from More', async () => {
    const task = taskRow('task');
    const { handlers, copyLink } = setup([task]);

    const menu = openMore('task');
    expect(
      within(menu)
        .getAllByRole('menuitem')
        .map((item) => item.textContent)
    ).toEqual(['Copy Link', 'Open in new split']);

    choose(within(menu).getByRole('menuitem', { name: 'Copy Link' }));
    await waitFor(() =>
      expect(copyLink).toHaveBeenCalledExactlyOnceWith(task.content.entity)
    );

    choose(within(menu).getByRole('menuitem', { name: 'Open in new split' }));
    expect(handlers.onOpen).toHaveBeenCalledExactlyOnceWith(task, {
      newSplit: true,
    });
  });

  it('offers Mute in More only for what the app can mute', () => {
    const { setMuteable } = setup([taskRow('task')]);
    expect(
      within(openMore('task')).queryByRole('menuitem', {
        name: 'Mute notifications',
      })
    ).toBeNull();

    setMuteable(true);
    // The app's shared mute menu, as a submenu of More.
    const mute = within(screen.getByRole('menu')).getByRole('menuitem', {
      name: 'Mute notifications',
    });
    expect(mute.getAttribute('aria-haspopup')).toBeTruthy();
  });

  it('offers Mark Unread in More only where the app’s action applies', () => {
    const { markUnread } = setup([emailRow('read', true), taskRow('task')]);

    expect(
      within(openMore('task')).queryByRole('menuitem', { name: 'Mark Unread' })
    ).toBeNull();
    fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });

    choose(
      within(openMore('read')).getByRole('menuitem', { name: 'Mark Unread' })
    );
    expect(markUnread).toHaveBeenCalledExactlyOnceWith('thread-read');
  });

  it('keeps a row’s own answers in its card, under its content', () => {
    const request: NotificationInboxRow = {
      ...taskRow('request', 'access_requested'),
      actions: [{ kind: 'open' }, { kind: 'answer' }],
    };
    const { handlers } = setup([request, taskRow('task')]);

    // The rail has Open, so the row's own is left out.
    const footer = card('request').querySelector<HTMLElement>(
      '[data-slot="card-footer"]'
    );
    if (!footer) throw new Error('The request’s card has no footer');
    expect(
      within(footer)
        .getAllByRole('button')
        .map((button) => button.textContent)
    ).toEqual(['Answer']);
    fireEvent.click(within(footer).getByRole('button', { name: 'Answer' }));
    expect(handlers.onAction).toHaveBeenCalledExactlyOnceWith(request, {
      kind: 'answer',
    });
    // A row with nothing to answer has no footer.
    expect(card('task').querySelector('[data-slot="card-footer"]')).toBeNull();
  });
});
