// The real Notifications view over a synthetic in-memory feed, on touch (its
// swipe rows) or with a pointer as the device has: its list, stacks and done
// paths, with no network.
import '@app/index.css';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { type PaneId, SplitRouter } from '@app/lib/split-router';
import { SplitRouterProvider } from '@app/lib/split-router/solid/context';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import { SplitHeaderLeft } from '@components/app/split-layout/components/SplitHeader';
import {
  SplitLayoutContext,
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import { createListReturns } from '@components/app/split-layout/list-return';
import { initializeLexical } from '@core/component/LexicalMarkdown/init';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessProvider } from '@core/context/quickAccess/QuickAccessProvider';
import { TeamContextProvider } from '@core/context/team';
import { UserContextProvider } from '@core/context/user';
import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { BlockOrchestrator } from '@core/orchestrator';
import { fireAndForget } from '@core/util/fireAndForget';
import { EntityProvider } from '@entity';
import type { NotificationSource } from '@notifications';
import type { UnifiedNotification } from '@notifications/types';
import { authKeys } from '@queries/auth/keys';
import { staticChannelDirectory } from '@queries/channel/directory';
import { channelKeys } from '@queries/channel/keys';
import { queryClient } from '@queries/client';
import { MutationUndoProvider, useMutationUndoContext } from '@queries/undo';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { DragDropProvider } from '@thisbeyond/solid-dnd';
import { type Accessor, createSignal, type JSX, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { macroLightTheme } from '../../theme/themes/macro-light';
import type { NotificationsFeedHost } from '../context/notifications-feed-host';
import type {
  InboxDoneResult,
  InboxFeedSource,
  InboxScope,
  NotificationInboxRow,
  NotificationsInboxContext,
} from '../context/notifications-inbox-context';
import { NotificationsInboxProvider } from '../context/notifications-inbox-context';
import { withoutDoneNotifications } from '../core/inbox-row';
import type { InboxShownRow } from '../primitives/inbox-selection';
import { NotificationsView } from '../views/notifications-view';

declare global {
  interface Window {
    /** Each done the feed took, in order, with when it took it. */
    __inboxDone: { id: string; at: number }[];
    /** `?reaction`: someone who isn't the teammate reacts, live. */
    __reactFromOutsider: () => void;
    /** Each row the view opened in place of a preview, in order. */
    __inboxOpened: string[];
    /** Each row and notification the view previewed, in order. */
    __inboxShown: InboxShownRow[];
    /** Each row the feed marked seen, in order. */
    __inboxSeen: string[];
    /** Each claim another pane was brought up for, in order. */
    __inboxActivated: string[];
    /** Presses the app rail button of the view the split shows. */
    __pressRail: () => boolean;
  }
}
window.__inboxDone = [];
window.__inboxOpened = [];
window.__inboxShown = [];
window.__inboxSeen = [];
window.__inboxActivated = [];

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: 'macro|viewer@example.test',
  email: 'viewer@example.test',
  authenticated: true,
});

document.documentElement.dataset.touchDevice = String(isTouchDevice());
// `?dark`: the app's dark theme, applied as the app applies a theme.
if (new URLSearchParams(location.search).has('dark')) {
  applyTheme('Macro Dark');
} else {
  document.documentElement.dataset.themeLight = 'true';
  for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
    document.documentElement.style.setProperty(`--color-${token}`, value);
  }
}

const PEOPLE = ['Ana', 'Leo', 'Mara', 'Noor', 'Sam', 'Theo', 'Uma', 'Vic'];
/** `?reaction`'s reactor from outside the team, who isn't the teammate. */
const OUTSIDER = 'Quinn';
const idOf = (name: string) => `macro|${name.toLowerCase()}@example.test`;

// `?feed`: `enable-notifications-feed` is on and the reader chose the feed
// layout, so the feed of cards is the whole desktop view, and the inbox ends
// with other kinds of row. `?feed=list`: the rollout is on, the list chosen.
const FEED = new URLSearchParams(location.search).has('feed');
const FEED_LAYOUT =
  FEED && new URLSearchParams(location.search).get('feed') !== 'list';
// What the feed's cards embed (the channel thread, the email thread view, the
// comment thread) and the data under them load only for that page.
const feedFixture = FEED ? await import('./feed-fixture') : undefined;
feedFixture?.seedPeople(PEOPLE);

// Every row lands in one date section, so a done takes no divider with it.
const NOW = Date.now();
// `?keep=<row id>`: the feed keeps that row through a done, as the real one
// does when the row changed while the done was on its way.
const KEPT = new URLSearchParams(location.search).get('keep');
// `?reaction`: one row of reactions in a channel, in place of the DMs.
const REACTION = new URLSearchParams(location.search).has('reaction');

const message = (id: string, sender: string, at: number, text: string) =>
  ({
    id,
    entity_type: 'channel',
    entity_id: id,
    sender_id: idOf(sender),
    created_at: new Date(at).toISOString(),
    notification_metadata: {
      tag: 'channel_message_send',
      content: {
        // A feed card shows the message itself, which it finds by this id.
        ...(FEED && { messageId: id }),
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
  at: number,
  texts: readonly string[]
): NotificationInboxRow => {
  queryClient.setQueryData(channelKeys.picture(id).queryKey, null);
  texts.forEach((text, index) => {
    feedFixture?.seedChannelMessage(id, {
      id: `${id}-${index + 1}`,
      sender,
      at: at - index,
      text,
    });
  });
  return {
    id,
    type: 'channel_messages',
    alsoListedAs: [],
    revision: 'rev',
    latestAt: at,
    actor: { kind: 'user', id: idOf(sender) },
    actions: [],
    unseen: true,
    count: texts.length,
    content: {
      entity: {
        type: 'channel',
        id,
        name: sender,
        channelType: 'directMessage',
      } as never,
      notifications: texts.map((text, index) =>
        message(`${id}-${index + 1}`, sender, at - index, text)
      ),
    },
  };
};

// `?links`: the list ends with a stack whose messages hold links.
const LINKS = new URLSearchParams(location.search).has('links');
// `?project`: the list ends with a comment on a project's discussion.
const PROJECT = new URLSearchParams(location.search).has('project');
// `?three`: the first stack holds three notifications instead of two.
const THREE = new URLSearchParams(location.search).has('three');
// `?notices`: notices show, a clear hides the rows it takes, and Ctrl+Z
// undoes through the undo stack, as the app's global hotkey does.
const NOTICES = new URLSearchParams(location.search).has('notices');

const PROJECT_ID = '01a1899a-b629-7e50-8e65-079fca623856';

const projectCommentRow = (at: number): NotificationInboxRow => ({
  id: 'project-comment',
  type: 'discussion_messages',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: at,
  actor: { kind: 'user', id: idOf('Ana') },
  actions: [],
  unseen: true,
  count: 1,
  content: {
    entity: {
      type: 'initiative',
      id: PROJECT_ID,
      name: 'Roadmap',
      ownerId: idOf('Leo'),
    },
    notifications: [
      {
        id: 'project-comment-1',
        entity_type: 'initiative',
        entity_id: PROJECT_ID,
        sender_id: idOf('Ana'),
        created_at: new Date(at).toISOString(),
        notification_event_type: 'initiative_discussion',
        notification_metadata: {
          tag: 'initiative_discussion',
          content: {
            projectName: 'Roadmap',
            owner: idOf('Leo'),
            reason: 'owner',
            messageId: '01a1899a-b629-7e50-8e65-079fca623857',
            threadId: '01a1899a-b629-7e50-8e65-079fca623857',
            text: 'Ready for review',
          },
        },
      } as unknown as UnifiedNotification,
    ],
  },
});

const channelMessage = (
  id: string,
  channel: string,
  sender: string,
  at: number,
  text: string,
  thread?: { rootId: string }
) =>
  ({
    id,
    entity_type: 'channel',
    entity_id: channel,
    sender_id: idOf(sender),
    created_at: new Date(at).toISOString(),
    notification_metadata: {
      tag: thread ? 'channel_message_reply' : 'channel_message_send',
      content: {
        messageId: id,
        threadId: thread?.rootId,
        senderDisplayName: sender,
        channelType: 'public',
        channelName: channel,
        messageContent: text,
      },
    },
  }) as unknown as UnifiedNotification;

/** A public channel's messages, or the replies in one of its threads. */
const channelRow = (
  id: string,
  channel: string,
  at: number,
  messages: readonly (readonly [sender: string, text: string])[],
  thread?: { rootId: string }
): NotificationInboxRow => {
  queryClient.setQueryData(channelKeys.picture(channel).queryKey, null);
  const [newest] = messages;
  return {
    id,
    type: thread ? 'channel_thread' : 'channel_messages',
    alsoListedAs: [],
    revision: 'rev',
    latestAt: at,
    threadId: thread?.rootId,
    actor: { kind: 'user', id: idOf(newest?.[0] ?? 'Ana') },
    actions: [],
    unseen: true,
    count: messages.length,
    content: {
      entity: {
        type: 'channel',
        id: channel,
        name: channel,
        channelType: 'public',
      } as never,
      notifications: messages.map(([sender, text], index) =>
        channelMessage(
          `${id}-${index + 1}`,
          channel,
          sender,
          at - index,
          text,
          thread
        )
      ),
    },
  };
};

/** A request to view a document, which its row answers with Approve and Deny. */
const accessRequestRow = (at: number): NotificationInboxRow => ({
  id: 'access-request',
  type: 'access_requested',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: at,
  actor: { kind: 'user', id: idOf('Theo') },
  actions: [
    { kind: 'approve', targetId: 'request-1' },
    { kind: 'deny', targetId: 'request-1' },
  ],
  unseen: false,
  count: 1,
  content: {
    // A team has no inline preview, so its card is all there is to show.
    entity: { type: 'team', id: 'team-1', name: 'Launch plan' } as never,
    notifications: [
      {
        id: 'access-request-1',
        entity_type: 'document',
        entity_id: 'launch-plan',
        sender_id: idOf('Theo'),
        created_at: new Date(at).toISOString(),
        notification_metadata: {
          tag: 'entity_access_requested',
          content: {
            requestId: 'request-1',
            revision: 1,
            accessLevel: 'view',
            entityName: 'Launch plan',
          },
        },
      } as unknown as UnifiedNotification,
    ],
  },
});

const MINUTE = 60_000;

/**
 * The rows only the feed's page ends with: a channel's messages (one with a
 * reaction and a thread), a thread's replies, an email, a comment on a
 * document, a request the row answers, a task, a pull request and an agent
 * session.
 */
const feedRows = (at: number): NotificationInboxRow[] => {
  if (!feedFixture) return [];

  // Newest first, as a row lists its notifications.
  const launch = channelRow('channel-launch', 'launch', at, [
    ['Leo', 'This is the plan, yes. I wrote the steps in the launch doc.'],
    ['Mara', 'The vault covers billing too, so we can ship both this week.'],
  ]);
  feedFixture.seedChannelMessage('launch', {
    id: 'channel-launch-1',
    sender: 'Leo',
    at,
    text: 'This is the plan, yes. I wrote the steps in the launch doc.',
  });
  feedFixture.seedChannelMessage(
    'launch',
    {
      id: 'channel-launch-2',
      sender: 'Mara',
      at: at - 30 * MINUTE,
      text: 'The vault covers billing too, so we can ship both this week.',
      reactions: [{ emoji: '👍', users: [idOf('Leo'), idOf('Noor')] }],
    },
    [
      {
        id: 'channel-launch-2-reply-1',
        sender: 'Noor',
        at: at - 25 * MINUTE,
        text: 'Does that include the invoice export?',
      },
      {
        id: 'channel-launch-2-reply-2',
        sender: 'Mara',
        at: at - 20 * MINUTE,
        text: 'Yes, exports sit behind the same vault key.',
      },
    ]
  );

  const support = channelRow(
    'thread-support',
    'support',
    at - 1_000,
    [['Noor', 'Can I keep the same workspace if we move to the team plan?']],
    { rootId: 'support-root-message' }
  );
  // More replies than a folded thread shows (three senders' worth), the
  // newest being the one the row is about.
  const earlier = [
    ['Uma', 'Does the team plan keep our documents where they are?'],
    ['Sam', 'Yes, nothing moves.'],
    ['Theo', 'And the price per seat?'],
    ['Sam', 'Same as on the pricing page.'],
    ['Vic', 'Can we change plans mid-month?'],
    ['Sam', 'You can, and the difference is prorated.'],
  ] as const;
  feedFixture.seedChannelMessage(
    'support',
    {
      id: 'support-root-message',
      sender: 'Sam',
      at: at - 90 * MINUTE,
      text: 'Questions about the team plan go in this thread.',
    },
    [
      ...earlier.map(([sender, text], index) => ({
        id: `thread-support-earlier-${index + 1}`,
        sender,
        at: at - (80 - index * 10) * MINUTE,
        text,
      })),
      {
        id: 'thread-support-1',
        sender: 'Noor',
        at: at - 1_000,
        text: 'Can I keep the same workspace if we move to the team plan?',
      },
    ]
  );

  // A thread the reader never opened: nothing of it is cached, and its
  // message carries two of its five replies, as the server sends it.
  const design = channelRow(
    'thread-design',
    'design',
    at - 1_500,
    [['Uma', 'Agreed, the darker one reads better.']],
    { rootId: 'design-root-message' }
  );
  feedFixture.seedChannelMessage(
    'design',
    {
      id: 'design-root-message',
      sender: 'Theo',
      at: at - 60 * MINUTE,
      text: 'Which header color do we ship?',
    },
    [
      ...(
        [
          ['Sam', 'The lighter one.'],
          ['Vic', 'The darker one has more contrast.'],
          ['Sam', 'Fair, it does.'],
          ['Theo', 'Darker it is, then?'],
        ] as const
      ).map(([sender, text], index) => ({
        id: `thread-design-earlier-${index + 1}`,
        sender,
        at: at - (50 - index * 10) * MINUTE,
        text,
      })),
      {
        id: 'thread-design-1',
        sender: 'Uma',
        at: at - 1_500,
        text: 'Agreed, the darker one reads better.',
      },
    ],
    // Its replies come a moment after the message, as from a busy server.
    { cached: false, preview: 2, repliesDelayMs: 400 }
  );

  return [
    launch,
    support,
    design,
    feedFixture.emailRow(at - 2_000),
    feedFixture.commentRow(at - 3_000),
    accessRequestRow(at - 4_000),
    feedFixture.taskRow(at - 5_000),
    feedFixture.pullRequestRow(at - 6_000),
    feedFixture.agentSessionRow(at - 7_000),
  ];
};

// A stack first, then one row per person.
const ROWS: NotificationInboxRow[] = [
  dmRow(
    'dm-stack',
    'Ana',
    NOW,
    THREE
      ? ['First of three', 'Second of three', 'Third of three']
      : ['First of two', 'Second of two']
  ),
  ...PEOPLE.map((sender, index) =>
    dmRow(`dm-${sender.toLowerCase()}`, sender, NOW - (index + 1) * 1_000, [
      `Hello from ${sender}`,
    ])
  ),
  ...(LINKS
    ? [
        dmRow('dm-links', 'Ana', NOW - (PEOPLE.length + 1) * 1_000, [
          'Read [the spec](https://example.test/spec) first',
          'Older: https://example.test/older',
        ]),
      ]
    : []),
  ...(PROJECT ? [projectCommentRow(NOW - (PEOPLE.length + 2) * 1_000)] : []),
  ...feedRows(NOW - (PEOPLE.length + 3) * 1_000),
];

const reaction = (
  id: string,
  sender: string,
  at: number,
  emoji: string,
  messageId: string,
  messageContent: string
) =>
  ({
    id,
    entity_type: 'channel',
    entity_id: 'support',
    sender_id: idOf(sender),
    created_at: new Date(at).toISOString(),
    notification_metadata: {
      tag: 'channel_message_reaction',
      content: {
        messageId,
        messageContent,
        emoji,
        channelType: 'public',
        channelName: 'support',
      },
    },
  }) as unknown as UnifiedNotification;

/**
 * #support's row: reactions to the viewer's messages there, one message each,
 * from their teammate Noor. The outsider's reaction to another message joins
 * the row while it is on screen, so the row's newest notification, and so its
 * author, becomes theirs.
 */
const reactionRow = (
  notifications: UnifiedNotification[]
): NotificationInboxRow => ({
  id: 'reactions',
  type: 'channel_messages',
  alsoListedAs: [],
  revision: `rev-${notifications.length}`,
  latestAt: Date.parse(notifications[0]?.created_at ?? ''),
  actor: { kind: 'user', id: notifications[0]?.sender_id ?? '' },
  actions: [],
  unseen: true,
  count: notifications.length,
  content: {
    entity: {
      type: 'channel',
      id: 'support',
      name: 'support',
      channelType: 'public',
    } as never,
    notifications,
  },
});

const TEAMMATE_REACTIONS = [
  reaction('r-2', 'Noor', NOW - 60_000, '👍', 'm-2', 'Found the cause'),
  reaction('r-1', 'Noor', NOW - 120_000, '🎉', 'm-1', 'Looking into it'),
];

const [rows, setRows] = createSignal<NotificationInboxRow[]>(
  REACTION ? [reactionRow(TEAMMATE_REACTIONS)] : ROWS
);

window.__reactFromOutsider = () =>
  setRows([
    reactionRow([
      reaction('r-3', OUTSIDER, NOW, '❤️', 'm-3', 'The fix ships tomorrow'),
      ...TEAMMATE_REACTIONS,
    ]),
  ]);

/** A feed over `rows` that hides done rows at once, as the real one does. */
function createFixtureFeed(scope: Accessor<InboxScope>): InboxFeedSource {
  // Hidden row and notification ids.
  const [hidden, setHidden] = createSignal<readonly string[]>([]);
  // On the feed's page a row marked seen reads as seen, as the real feed
  // shows it at once.
  const [seenRows, setSeenRows] = createSignal<readonly string[]>([]);
  const hide = (ids: readonly string[]): InboxDoneResult => {
    setHidden((current) => [...current, ...ids]);
    return {
      undo: async () => {
        setHidden((current) => current.filter((id) => !ids.includes(id)));
      },
    };
  };
  return {
    rows: () =>
      withoutDoneNotifications(
        rows().filter(
          (row) =>
            !hidden().includes(row.id) &&
            (scope().allKinds ||
              scope().rowTypes.some(
                (type) => type === row.type || row.alsoListedAs.includes(type)
              )) &&
            (!scope().unreadOnly || row.unseen)
        ),
        hidden()
      ).map((row) =>
        seenRows().includes(row.id) ? { ...row, unseen: false } : row
      ),
    isLoading: () => false,
    error: () => undefined,
    hasMore: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
    refresh: async () => {},
    markDone: async (rows) => {
      for (const row of rows) {
        window.__inboxDone.push({ id: row.id, at: performance.now() });
      }
      return hide(rows.map((row) => row.id).filter((id) => id !== KEPT));
    },
    markNotificationDone: async (_row, notification) => {
      window.__inboxDone.push({ id: notification.id, at: performance.now() });
      return hide([notification.id]);
    },
    clear: async (request) => {
      if (!NOTICES) return { count: 0, complete: true, undo: async () => {} };
      const ids = ROWS.filter((row) =>
        request.rowTypes.some((type) => type === row.type)
      ).map((row) => row.id);
      return { count: ids.length, complete: true, ...hide(ids) };
    },
    markSeen: async (rows, options) => {
      for (const row of rows) window.__inboxSeen.push(row.id);
      // Asked to keep the row unread (an email without Mark as read when
      // opened), it is sent as seen and still shows unread, as in the app.
      if (FEED && options?.showSeen !== false) {
        setSeenRows((seen) => [...seen, ...rows.map((row) => row.id)]);
      }
    },
  };
}

const inboxContext: NotificationsInboxContext = {
  requests: {
    resolveAccessRequest: async () => {},
    answerJoinRequest: async () => {},
  },
  createFeed: createFixtureFeed,
  userName: (userId) =>
    [...PEOPLE, OUTSIDER].find((name) => idOf(name) === userId),
  senderName: () => undefined,
  openUrl: () => {},
  filterStorage: {
    read: () => localStorage.getItem('inbox-fixture-filters'),
    write: (value) => localStorage.setItem('inbox-fixture-filters', value),
  },
  displayStorage: { read: () => null, write: () => {} },
  layoutStorage: {
    read: () => (FEED_LAYOUT ? 'feed' : null),
    write: () => {},
  },
};

const NOTIFICATIONS_PANE = 'notifications-pane' as PaneId;

// `?project-held`: another pane shows the fixture's project.
const PROJECT_HELD = new URLSearchParams(location.search).has('project-held');
// Bringing that pane forward makes it the active split, as the split manager
// does, which leaves this one without its keys.
const [panelActive, setPanelActive] = createSignal(true);

const ROUTER = {
  href: () => '',
  panes: () => [],
  entry: () => undefined,
  activatePane: () => {},
  claims: {
    register: () => () => {},
    holderOf: (claim: string) =>
      PROJECT_HELD && claim.endsWith(PROJECT_ID)
        ? {
            owner: 'tasks-pane',
            pane: 'tasks-pane',
            claim,
            activate: () => {
              window.__inboxActivated.push(claim);
              setPanelActive(false);
            },
          }
        : undefined,
  },
} as unknown as SplitRouter;

/**
 * Stands in for the block a row previews: its title in the preview's top bar,
 * as a real block contributes it, and a body naming what it shows.
 */
function StandInBlock(props: { id: string }) {
  return (
    <>
      <SplitHeaderLeft>
        <span class="truncate text-sm font-semibold">{props.id}</span>
      </SplitHeaderLeft>
      <div data-preview-stand-in={props.id} class="p-4 text-sm">
        Preview of {props.id}
      </div>
    </>
  );
}

const ORCHESTRATOR = {
  createBlockInstance: (type: string, id: string) => ({
    key: `${type}:${id}`,
    type,
    id,
    element: () => <StandInBlock id={id} />,
  }),
  getBlockHandle: async () => undefined,
} as unknown as BlockOrchestrator;

function UndoButton() {
  const { undo } = useMutationUndoContext();
  return (
    <button
      type="button"
      class="fixed right-2 bottom-2 z-[100000] rounded bg-ink px-2 py-1 text-surface"
      onClick={() => undo()}
    >
      Undo last done
    </button>
  );
}

function UndoHotkey() {
  const { undo } = useMutationUndoContext();
  registerHotkey({
    hotkeyToken: TOKENS.global.undo,
    hotkey: 'cmd+z',
    scopeId: 'global',
    description: () => t('commands.undo'),
    keyDownHandler: (event) => {
      event?.preventDefault();
      fireAndForget(undo(), 'notifications-inbox');
      return true;
    },
  });
  return null;
}

function Fixture() {
  useHotKeyRoot();
  const [attachSplit, scopeId] = useHotkeyDOMScope('notifications-split');
  const [shown, setShown] = createSignal<InboxShownRow>({ row: '', item: '' });
  // The view reads only these parts of its split.
  const panel = {
    handle: {
      id: 'notifications-split',
      content: () => ({ type: 'component', id: 'unified-list' }),
      setDisplayName: () => {},
      isFirst: () => true,
      isPopover: () => false,
    },
    splitHotkeyScope: scopeId,
    isPanelActive: panelActive,
    contentOffsetTop: () => 0,
    setContentOffsetTop: () => {},
    panelSize: { width: window.innerWidth, height: window.innerHeight },
    layoutRefs: {},
  } as unknown as SplitPanelContextType;
  // The preview guard registers what it shows; the fixture opens nothing.
  const listReturns = createListReturns();
  window.__pressRail = () => listReturns.returnToList('notifications-split');
  const layout = {
    manager: {
      listReturns,
      registerOpenViews: () => () => {},
      findOpenView: () => undefined,
      splits: () => [],
      getVisibleSplitCount: () => 1,
    } as unknown as SplitManager,
  };
  // The feed's host as the app builds it, over the fixture's data. Nothing
  // here is sent; `stayLocal` blocks the network.
  const feed: NotificationsFeedHost | undefined =
    feedFixture?.createFixtureFeedHost();
  return (
    <div
      ref={(element) => attachGlobalDOMScope(element)}
      class="fixed inset-0 bg-panel text-ink"
    >
      <div ref={attachSplit} class="size-full">
        <SplitLayoutContext.Provider value={layout}>
          <SplitPanelContext.Provider value={panel}>
            <NotificationsInboxProvider value={inboxContext}>
              <SplitRouter.Scope pane={NOTIFICATIONS_PANE}>
                <NotificationsView
                  feed={feed}
                  onOpen={(row) => window.__inboxOpened.push(row.id)}
                  onOpenSettings={() => {}}
                  shownRow={{
                    shown,
                    show: (next) => {
                      window.__inboxShown.push(next);
                      setShown(next);
                    },
                  }}
                  calendarPreview={{
                    open: () => false,
                    isOpen: () => false,
                    refocus: () => 0,
                  }}
                />
              </SplitRouter.Scope>
            </NotificationsInboxProvider>
          </SplitPanelContext.Provider>
        </SplitLayoutContext.Provider>
      </div>
      <UndoButton />
      <Show when={NOTICES}>
        <ToastRegion />
        <UndoHotkey />
      </Show>
    </div>
  );
}

// The feed's cards mount the app's editor, which offers mentions from Quick
// Access, and its messages take dropped items and read the team; the other
// pages mount none of them.
if (FEED) initializeLexical();
const FeedProviders = (props: { children: JSX.Element }) => (
  <Show when={FEED} fallback={props.children}>
    <TeamContextProvider>
      <QuickAccessProvider>
        <DragDropProvider>{props.children}</DragDropProvider>
      </QuickAccessProvider>
    </TeamContextProvider>
  </Show>
);

render(
  () => (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          {/* The desktop preview and Condensed rows read these. */}
          <GlobalAppStateProvider
            // Condensed rows are Home's, which read who the viewer muted.
            notificationSource={
              feedFixture?.FIXTURE_NOTIFICATION_SOURCE ??
              ({ mutedEntities: () => [] } as unknown as NotificationSource)
            }
            blockOrchestrator={
              feedFixture?.FIXTURE_ORCHESTRATOR ?? ORCHESTRATOR
            }
          >
            <EntityProvider>
              <UserContextProvider>
                <ChannelDirectoryProvider
                  directory={staticChannelDirectory(() => [])}
                >
                  <EmailLinksContextProvider>
                    <FeedProviders>
                      <MobileSettingsProvider>
                        <MutationUndoProvider>
                          {/* The split header's menu links to the split. */}
                          <SplitRouterProvider router={ROUTER}>
                            <MemoryRouter>
                              <Route path="*" component={Fixture} />
                            </MemoryRouter>
                          </SplitRouterProvider>
                        </MutationUndoProvider>
                      </MobileSettingsProvider>
                    </FeedProviders>
                  </EmailLinksContextProvider>
                </ChannelDirectoryProvider>
              </UserContextProvider>
            </EntityProvider>
          </GlobalAppStateProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  ),
  document.getElementById('root') as HTMLElement
);
