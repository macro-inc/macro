import type { PreviewBlockTarget } from '@components/app/previewTarget';
import type { UnifiedNotification } from '@notifications/types';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { NotificationsFeedHost } from '../context/notifications-feed-host';
import {
  type InboxFeedSource,
  type NotificationInboxRow,
  type NotificationsInboxContext,
  NotificationsInboxProvider,
} from '../context/notifications-inbox-context';
import type { InboxShownRow } from '../primitives/inbox-selection';
import { NotificationsView } from './notifications-view';

const state = vi.hoisted(() => ({
  /** What the preview guard was asked to claim, in order. */
  claimed: [] as (string | undefined)[],
}));

// jsdom lays nothing out: both virtual lists mount every item.
vi.mock('virtua/solid', async () => {
  const { For } = await import('solid-js');
  return {
    Virtualizer: (props: {
      data: readonly unknown[];
      children: (item: unknown, index: () => number) => JSX.Element;
      ref?: (handle: unknown) => void;
    }) => {
      props.ref?.({ scrollToIndex: () => {} });
      return (
        <For each={props.data}>{(item, i) => props.children(item, i)}</For>
      );
    },
  };
});
vi.mock('@solid-primitives/resize-observer', () => ({
  createResizeObserver: () => {},
  createElementSize: () => ({ width: 1200, height: 800 }),
}));

// The app around the view: its split, its shell and its keys.
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    handle: { setDisplayName: () => {} },
    splitHotkeyScope: 'notifications',
    isPanelActive: () => true,
  }),
}));
vi.mock('@components/app/split-panel', () => {
  const Slot = (props: { children: JSX.Element }) => props.children;
  return { SplitPanel: { Root: Slot, Body: Slot } };
});
vi.mock('@app/components/view-shell', () => {
  const Slot = (props: { children: JSX.Element }) => props.children;
  return {
    ViewShell: { Root: Slot, Aside: Slot, Main: Slot },
    ViewSidebar: { Title: Slot },
    useViewControlHotkeys: () => {},
    useViewTabHotkeys: () => {},
  };
});
vi.mock('@app/components/view-shell/ListHeader', () => ({
  ListHeader: (props: { title: JSX.Element; children?: JSX.Element }) => (
    <header data-testid="feed-header">
      {props.title}
      {props.children}
    </header>
  ),
}));
vi.mock('@app/components/list', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/components/list')>()),
  useListInteractions: () => {},
}));
vi.mock('@core/hotkey/hotkeys', () => ({ registerHotkey: () => {} }));
vi.mock('@app/lib/split-router', async (importOriginal) => {
  const original =
    await importOriginal<typeof import('@app/lib/split-router')>();
  return {
    ...original,
    SplitRouter: {
      ...original.SplitRouter,
      Outlet: (props: { fallback: () => JSX.Element }) => props.fallback(),
    },
    useClaim: () => ({ heldElsewhere: () => undefined }),
  };
});
vi.mock('@queries/undo', () => ({
  useMutationUndoContext: () => ({
    pushUndo: () => ({ undo: async () => {}, dispose: () => {} }),
  }),
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalBlockOrchestrator: () => ({}),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: () => () => {}, failure: () => {}, alert: () => {} },
}));

// The preview: what it claims, and a stand-in for the block it mounts.
vi.mock('@components/app/createPreviewSelectionGuard', () => ({
  createPreviewSelectionGuard: () => {
    const claim = (target: PreviewBlockTarget | undefined) => {
      state.claimed.push(target?.blockId);
      return true;
    };
    return Object.assign(claim, {
      canSelect: () => true,
      bringForward: () => {},
      shownElsewhere: () => false,
    });
  },
}));
vi.mock('@components/app/PreviewPanel', () => ({
  PreviewPanel: (props: { target: PreviewBlockTarget | undefined }) => (
    <div data-testid="preview-panel">
      {props.target?.blockType}:{props.target?.blockId}
    </div>
  ),
}));
vi.mock('./notifications-none-selected', () => ({
  NotificationsNoneSelected: () => <div>No notification selected</div>,
}));

// Parts of the list this test doesn't look at.
vi.mock('../components/inbox-list-header', () => ({
  InboxListHeader: () => null,
  InboxListStatus: (props: { children: JSX.Element }) => props.children,
}));
vi.mock('../components/inbox-filter-menu', () => ({
  InboxFilterMenu: () => null,
}));
vi.mock('../components/inbox-clear-menu', () => ({
  InboxClearMenu: () => null,
}));
vi.mock('../components/inbox-display-menu', () => ({
  InboxDisplayMenu: () => null,
}));
vi.mock('../components/inbox-status-tabs', () => ({
  InboxStatusTabs: () => null,
  InboxStatusPills: () => null,
}));
vi.mock('../components/inbox-filter-drawer', () => ({
  InboxFilterDrawer: () => null,
}));
vi.mock('../components/inbox-clear-drawer', () => ({
  InboxClearDrawer: () => null,
}));
vi.mock('./condensed-notification-row', () => ({
  CondensedNotificationRow: () => null,
}));
vi.mock('@app/features/home/components/HomeDateGroupHeader', () => ({
  HomeDateGroupHeader: () => null,
}));
vi.mock('./inbox-row-avatar', () => ({ InboxRowAvatar: () => null }));
vi.mock('../components/inbox-sender-avatar', () => ({
  InboxSenderAvatar: () => null,
}));
vi.mock(
  '@core/component/LexicalMarkdown/component/core/StaticMarkdown',
  () => ({
    StaticMarkdownContext: (props: { children: JSX.Element }) => props.children,
    StaticMarkdown: (props: { markdown: string }) => props.markdown,
  })
);

const NOW = Date.now();

const dmRow = (id: string, sender: string): NotificationInboxRow => ({
  id,
  type: 'channel_messages',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: NOW,
  actor: { kind: 'user', id: `macro|${sender}@example.test` },
  actions: [],
  unseen: true,
  count: 1,
  content: {
    entity: {
      type: 'channel',
      id: `channel-${id}`,
      name: sender,
      channelType: 'direct_message',
    } as never,
    notifications: [
      {
        id: `${id}-message`,
        entity_type: 'channel',
        entity_id: `channel-${id}`,
        sender_id: `macro|${sender}@example.test`,
        created_at: new Date(NOW).toISOString(),
        notification_metadata: {
          tag: 'channel_message_send',
          content: {
            messageId: `${id}-message`,
            senderDisplayName: sender,
            channelType: 'directMessage',
            channelName: sender,
            messageContent: `Hello from ${sender}`,
          },
        },
      } as unknown as UnifiedNotification,
    ],
  },
});

const commentRow = (id: string): NotificationInboxRow => ({
  id,
  type: 'discussion_messages',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: NOW - 1_000,
  actor: { kind: 'user', id: 'macro|Ana@example.test' },
  actions: [],
  unseen: true,
  count: 1,
  content: {
    entity: {
      type: 'document',
      id: `document-${id}`,
      name: 'Plan',
      fileType: 'md',
    } as never,
    notifications: [
      {
        id: `${id}-comment`,
        entity_type: 'document',
        entity_id: `document-${id}`,
        sender_id: 'macro|Ana@example.test',
        created_at: new Date(NOW - 1_000).toISOString(),
        notification_metadata: {
          tag: 'commented_on_document',
          content: {
            documentName: 'Plan',
            fileType: 'md',
            commentId: 'comment-1',
            threadId: 'comment-1',
            text: 'Looks good',
          },
        },
      } as unknown as UnifiedNotification,
    ],
  },
});

const FEED_HOST: NotificationsFeedHost = {
  ReplyComposer: (props) => <input aria-label={props.placeholder} />,
  MessageThread: (props) => (
    <div data-testid="message-thread">{props.messageId}</div>
  ),
  EmailThread: (props) => (
    <div data-testid="email-thread" data-opened={String(props.opened)}>
      {props.threadId}
    </div>
  ),
  CommentThread: (props) => (
    <div data-testid="comment-thread" data-opened={String(props.opened)}>
      <input aria-label="Send a reply" />
    </div>
  ),
  muteMenu: () => undefined,
  copyLink: async () => true,
  markUnread: () => undefined,
};

const emailRow = (id: string): NotificationInboxRow => ({
  id,
  type: 'email',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: NOW - 2_000,
  actions: [],
  unseen: true,
  count: 1,
  content: {
    entity: {
      type: 'email',
      id: `thread-${id}`,
      name: 'Office visit',
      isRead: false,
    } as never,
    notifications: [
      {
        id: `${id}-mail`,
        entity_type: 'email',
        entity_id: `thread-${id}`,
        created_at: new Date(NOW - 2_000).toISOString(),
        notification_metadata: {
          tag: 'new_email',
          content: { threadId: `thread-${id}`, subject: 'Office visit' },
        },
      } as unknown as UnifiedNotification,
    ],
  },
});

function setup(options: { feed: boolean }) {
  const [rows, setRows] = createSignal<readonly NotificationInboxRow[]>([
    dmRow('dm-ana', 'Ana'),
    dmRow('dm-leo', 'Leo'),
    commentRow('comment'),
    emailRow('mail'),
  ]);
  const markSeen = vi.fn<InboxFeedSource['markSeen']>(async () => {});
  const markDone = vi.fn<InboxFeedSource['markDone']>(async (done) => {
    const ids = done.map((row) => row.id);
    setRows((current) => current.filter((row) => !ids.includes(row.id)));
    return { undo: async () => {} };
  });
  const feed: InboxFeedSource = {
    rows,
    isLoading: () => false,
    error: () => undefined,
    hasMore: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
    refresh: async () => {},
    markDone,
    markNotificationDone: async () => ({ undo: async () => {} }),
    clear: async () => ({ count: 0, complete: true, undo: async () => {} }),
    markSeen,
  };
  const context: NotificationsInboxContext = {
    requests: {
      resolveAccessRequest: async () => {},
      answerJoinRequest: async () => {},
    },
    createFeed: () => feed,
    userName: (id) => id.slice('macro|'.length, id.indexOf('@')),
    senderName: () => undefined,
    openUrl: () => {},
    filterStorage: { read: () => null, write: () => {} },
    displayStorage: { read: () => null, write: () => {} },
  };
  const [shown, setShown] = createSignal<InboxShownRow>({ row: '', item: '' });
  const onOpen = vi.fn();

  render(() => (
    <NotificationsInboxProvider value={context}>
      <NotificationsView
        feed={options.feed ? FEED_HOST : undefined}
        onOpen={onOpen}
        onOpenSettings={() => {}}
        shownRow={{ shown, show: (next) => setShown(next) }}
        calendarPreview={{
          open: () => false,
          isOpen: () => false,
          refocus: () => 0,
        }}
      />
    </NotificationsInboxProvider>
  ));
  return { markSeen, markDone, onOpen, shown };
}

const cards = () =>
  [...document.querySelectorAll('[data-feed-card]')].map((card) =>
    card.getAttribute('data-feed-card')
  );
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
const chooseRow = (rowId: string) => {
  const row = document.getElementById(rowId);
  if (!row) throw new Error(`No row ${rowId}`);
  fireEvent.click(row);
};
/** A press on a card away from its controls, which shows its row. */
const chooseCard = (rowId: string) => fireEvent.click(card(rowId));

beforeEach(() => {
  state.claimed = [];
});
afterEach(cleanup);

describe('NotificationsView', () => {
  it('keeps the single preview pane while the feed’s rollout is off', () => {
    const { markSeen } = setup({ feed: false });

    expect(screen.getByText('No notification selected')).toBeTruthy();
    expect(cards()).toEqual([]);

    chooseRow('dm-leo');

    // The conversation's own block, claimed for this pane.
    expect(screen.getByTestId('preview-panel').textContent).toBe(
      'channel:channel-dm-leo'
    );
    expect(state.claimed.at(-1)).toBe('channel-dm-leo');
    expect(cards()).toEqual([]);
    expect(markSeen).toHaveBeenCalledOnce();
  });

  it('shows the feed alone, with no list beside it, and reads nothing by showing it', () => {
    const { markSeen } = setup({ feed: true });

    expect(cards()).toEqual(['dm-ana', 'dm-leo', 'comment', 'mail']);
    // No list rows, and the view's title heads the feed.
    expect(document.querySelector('[data-notification-row]')).toBeNull();
    expect(
      within(screen.getByTestId('feed-header')).getByText('Notifications')
    ).toBeTruthy();
    expect(screen.queryByText('No notification selected')).toBeNull();
    expect(screen.queryByTestId('preview-panel')).toBeNull();
    expect(markSeen).not.toHaveBeenCalled();
  });

  it('shows a chosen conversation by its card: read, but no block mounted or claimed', () => {
    const { markSeen, shown } = setup({ feed: true });

    chooseCard('dm-leo');

    expect(shown()).toEqual({ row: 'dm-leo', item: '' });
    expect(card('dm-leo').getAttribute('aria-current')).toBe('true');
    expect(card('dm-ana').getAttribute('aria-current')).toBe('false');
    expect(markSeen).toHaveBeenCalledOnce();
    expect(markSeen.mock.calls[0]?.[0].map((row) => row.id)).toEqual([
      'dm-leo',
    ]);
    expect(screen.queryByTestId('preview-panel')).toBeNull();
    expect(state.claimed).not.toContain('channel-dm-leo');
  });

  it('shows a chosen email by its card too: read, with its thread told so, and no block', () => {
    const { markSeen, shown } = setup({ feed: true });
    const thread = () => within(card('mail')).getByTestId('email-thread');
    expect(thread().getAttribute('data-opened')).toBe('false');

    chooseCard('mail');

    expect(shown()).toEqual({ row: 'mail', item: '' });
    expect(thread().getAttribute('data-opened')).toBe('true');
    expect(markSeen).toHaveBeenCalledOnce();
    expect(markSeen.mock.calls[0]?.[0].map((row) => row.id)).toEqual(['mail']);
    expect(screen.queryByTestId('preview-panel')).toBeNull();
    expect(state.claimed).not.toContain('thread-mail');
  });

  it('embeds any other chosen row’s preview in its card, as the pane would show it', () => {
    const { markSeen } = setup({ feed: true });

    chooseCard('comment');

    const preview = within(card('comment')).getByTestId('preview-panel');
    expect(preview.textContent).toBe('md:document-comment');
    expect(screen.getAllByTestId('preview-panel')).toHaveLength(1);
    expect(state.claimed.at(-1)).toBe('document-comment');
    expect(markSeen).toHaveBeenCalledOnce();
  });

  it('marks a comment’s row seen when the reader answers in its card, mounting and claiming nothing', () => {
    const { markSeen, shown } = setup({ feed: true });

    fireEvent.focusIn(
      within(card('comment')).getByRole('textbox', { name: 'Send a reply' })
    );

    expect(markSeen).toHaveBeenCalledOnce();
    expect(markSeen.mock.calls[0]?.[0].map((row) => row.id)).toEqual([
      'comment',
    ]);
    // The row is seen, not shown: its document stays unmounted.
    expect(shown()).toEqual({ row: '', item: '' });
    expect(screen.queryByTestId('preview-panel')).toBeNull();
    expect(state.claimed).not.toContain('document-comment');
  });

  it('marks a row done from its rail, and its card leaves with the row', () => {
    const { markDone } = setup({ feed: true });

    fireEvent.click(
      within(rail('dm-ana')).getByRole('button', { name: 'Mark done' })
    );

    expect(markDone).toHaveBeenCalledOnce();
    expect(markDone.mock.calls[0]?.[0].map((row) => row.id)).toEqual([
      'dm-ana',
    ]);
    expect(cards()).toEqual(['dm-leo', 'comment', 'mail']);
  });

  it('opens a row from its rail’s Open, marking it seen', () => {
    const { onOpen, markSeen } = setup({ feed: true });

    fireEvent.click(
      within(rail('comment')).getByRole('button', { name: 'Open' })
    );

    expect(onOpen).toHaveBeenCalledOnce();
    expect(onOpen.mock.calls[0]?.[0].id).toBe('comment');
    expect(onOpen.mock.calls[0]?.[1]).toEqual({ newSplit: false });
    expect(markSeen).toHaveBeenCalledOnce();
  });
});
