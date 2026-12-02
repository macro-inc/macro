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
import { createSignal, type JSX, onMount } from 'solid-js';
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
  const composers: Composer[] = [];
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
  };

  const handlers = {
    onSelect: vi.fn<(row: NotificationInboxRow) => void>(),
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
    composers,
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

beforeEach(() => {
  virtual.scrollToIndex.mockClear();
});
afterEach(cleanup);

describe('NotificationsFeed', () => {
  it('shows one card per row in the list’s order, and follows the list', () => {
    const ana = dmRow('ana', 'Ana', ['Second from Ana', 'First from Ana']);
    const leo = dmRow('leo', 'Leo', ['Hello from Leo']);
    const { setRows } = setup([ana, leo, taskRow('task')]);

    expect(cards()).toEqual(['ana', 'leo', 'task']);
    // A stack is one card, with its messages oldest first.
    const messages = [
      ...card('ana').querySelectorAll('[data-feed-message]'),
    ].map((line) => line.textContent);
    expect(messages).toEqual([
      'Ana 10:00 First from Ana',
      'Ana 10:00 Second from Ana',
    ]);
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

  it('keeps a card, and what is typed in it, when its row changes', () => {
    const { setRows, composers } = setup([dmRow('ana', 'Ana', ['One'])]);
    const input = screen.getByRole<HTMLInputElement>('textbox', {
      name: 'Reply to Ana',
    });
    fireEvent.input(input, { target: { value: 'On it' } });

    setRows([dmRow('ana', 'Ana', ['Two', 'One'])]);

    expect(screen.getByRole('textbox', { name: 'Reply to Ana' })).toBe(input);
    expect(input.value).toBe('On it');
    expect(composers).toHaveLength(1);
    expect(card('ana').querySelectorAll('[data-feed-message]')).toHaveLength(2);
  });

  it('marks a row done from its card’s X and from Mark done', () => {
    const ana = dmRow('ana', 'Ana', ['Hi']);
    const leo = dmRow('leo', 'Leo', ['Hi']);
    const { handlers } = setup([ana, leo]);

    const [x, markDone] = within(card('leo')).getAllByRole('button', {
      name: 'Mark done',
    });
    fireEvent.click(x);
    expect(handlers.onDone).toHaveBeenLastCalledWith(leo);
    fireEvent.click(markDone);
    expect(handlers.onDone).toHaveBeenCalledTimes(2);
    // Neither is a press on the card itself.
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

  it('shows a row when its card is pressed, but not when it is already shown', () => {
    const ana = dmRow('ana', 'Ana', ['Hi']);
    const { handlers, setSelectedId } = setup([ana]);

    fireEvent.click(within(card('ana')).getByText('Hi'));
    expect(handlers.onSelect).toHaveBeenCalledExactlyOnceWith(ana);

    setSelectedId('ana');
    fireEvent.click(within(card('ana')).getByText('Hi'));
    expect(handlers.onSelect).toHaveBeenCalledOnce();
  });

  it('binds a reply box to the row’s conversation, and to its thread', () => {
    const thread = dmRow('thread', 'Leo', ['A reply'], {
      type: 'channel_thread',
      threadId: 'root-message',
    });
    const { composers } = setup([
      dmRow('ana', 'Ana', ['Hi']),
      thread,
      taskRow('task'),
    ]);

    expect(
      composers.map(({ props }) => ({
        channelId: props.channelId,
        threadId: props.threadId,
      }))
    ).toEqual([
      { channelId: 'channel-ana', threadId: undefined },
      { channelId: 'channel-thread', threadId: 'root-message' },
    ]);
    expect(
      within(card('thread')).getByRole('textbox', { name: 'Reply in thread' })
    ).toBeTruthy();
    // A task has nothing to reply to.
    expect(within(card('task')).queryByRole('textbox')).toBeNull();
  });

  it('shows the row a reply is written on, and the reply once sent', () => {
    const ana = dmRow('ana', 'Ana', ['Can you look?']);
    const { composers, handlers } = setup([ana]);

    fireEvent.focusIn(screen.getByRole('textbox', { name: 'Reply to Ana' }));
    expect(handlers.onSelect).toHaveBeenCalledExactlyOnceWith(ana);

    composers[0]?.props.onSent({ id: 'sent-1', text: 'Looking now' });
    const lines = [...card('ana').querySelectorAll('[data-feed-message]')].map(
      (line) => line.textContent
    );
    expect(lines).toEqual(['Ana 10:00 Can you look?', 'YouLooking now']);
  });

  it('puts the keyboard in a row’s reply box, also one mounted later', async () => {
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

  it('opens a row in place of the inbox, or beside it with Shift', () => {
    const task = taskRow('task');
    const { handlers } = setup([task]);
    const open = within(card('task')).getByRole('button', { name: 'Open' });

    fireEvent.click(open);
    expect(handlers.onOpen).toHaveBeenLastCalledWith(task, { newSplit: false });
    fireEvent.click(open, { shiftKey: true });
    expect(handlers.onOpen).toHaveBeenLastCalledWith(task, { newSplit: true });
    expect(handlers.onSelect).not.toHaveBeenCalled();
  });

  it('offers Mute only for what the app can mute, and a row’s own answers', () => {
    const request: NotificationInboxRow = {
      ...taskRow('request', 'access_requested'),
      actions: [{ kind: 'open' }, { kind: 'answer' }],
    };
    const { setMuteable, handlers } = setup([request]);
    expect(
      within(card('request')).queryByRole('button', { name: 'Mute' })
    ).toBeNull();

    setMuteable(true);
    expect(
      within(card('request')).getByRole('button', { name: 'Mute' })
    ).toBeTruthy();

    // The card has its own Open, so the row's is left out.
    expect(
      within(card('request')).getAllByRole('button', { name: 'Open' })
    ).toHaveLength(1);
    fireEvent.click(
      within(card('request')).getByRole('button', { name: 'Answer' })
    );
    expect(handlers.onAction).toHaveBeenCalledExactlyOnceWith(request, {
      kind: 'answer',
    });
  });
});
