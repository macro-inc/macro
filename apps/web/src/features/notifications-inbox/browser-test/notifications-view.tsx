// The real Notifications view over a synthetic in-memory feed, on touch (its
// swipe rows) or with a pointer as the device has: its list, stacks and done
// paths, with no network.
import '@app/index.css';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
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
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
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
import { type Accessor, createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { macroLightTheme } from '../../theme/themes/macro-light';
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
    /** Each place sent to a view that already shows its item, in order. */
    __inboxLocated: { id: string; params: Record<string, unknown> }[];
    /** Each open a row's menu asked for, in order. */
    __inboxMenuOpened: { id: string; newSplit: boolean; newTab: boolean }[];
    /** The notification each Copy Link copied, in order. */
    __inboxCopied: string[];
    /** Presses the app rail button of the view the split shows. */
    __pressRail: () => boolean;
  }
}
window.__inboxDone = [];
window.__inboxOpened = [];
window.__inboxShown = [];
window.__inboxSeen = [];
window.__inboxActivated = [];
window.__inboxLocated = [];
window.__inboxMenuOpened = [];
window.__inboxCopied = [];

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: 'macro|viewer@example.test',
  email: 'viewer@example.test',
  authenticated: true,
});

document.documentElement.dataset.touchDevice = String(isTouchDevice());
document.documentElement.dataset.themeLight = 'true';
for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}

const PEOPLE = ['Ana', 'Leo', 'Mara', 'Noor', 'Sam', 'Theo', 'Uma', 'Vic'];
/** `?reaction`'s reactor from outside the team, who isn't the teammate. */
const OUTSIDER = 'Quinn';
const idOf = (name: string) => `macro|${name.toLowerCase()}@example.test`;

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
// `?sharing`: the list ends with a notice that the viewer's CRM email sharing
// changed, which has no inline preview.
const SHARING = new URLSearchParams(location.search).has('sharing');
// `?three`: the first stack holds three notifications instead of two.
const THREE = new URLSearchParams(location.search).has('three');
// `?notices`: notices show, a clear hides the rows it takes, and Ctrl+Z
// undoes through the undo stack, as the app's global hotkey does.
const NOTICES = new URLSearchParams(location.search).has('notices');

// `?previews`: the list starts with messages whose preview has more than text
// to show: quotes of the message they answer, in a direct message, a group
// chat and a reaction, and messages of only attachments: an image, images in a
// group chat, a video, a file, and one stored before notifications said what
// a message attached.
const PREVIEWS = new URLSearchParams(location.search).has('previews');

/** The quote a reply starts with, as the composer writes it. */
const REPLY_TARGET = `<m-reply-target>${JSON.stringify({
  parent: { type: 'channel', id: 'previews' },
  targetMessageId: 'quoted',
  targetThreadId: 'quoted',
  displayText: 'Can someone check the deploy?',
  senderId: idOf('Theo'),
})}</m-reply-target>`;
const QUOTING_REPLY = `${REPLY_TARGET}\n\nOn it, rolling back now`;

/** One notification's row in a channel of `channelType`. */
const previewRow = (
  id: string,
  sender: string,
  at: number,
  channel: { channelType: string; name: string },
  metadata: { tag: string; content: Record<string, unknown> }
): NotificationInboxRow => {
  queryClient.setQueryData(channelKeys.picture(id).queryKey, null);
  return {
    id,
    type: 'channel_messages',
    alsoListedAs: [],
    revision: 'rev',
    latestAt: at,
    actor: { kind: 'user', id: idOf(sender) },
    actions: [],
    unseen: true,
    count: 1,
    content: {
      entity: { type: 'channel', id, ...channel } as never,
      notifications: [
        {
          id: `${id}-1`,
          entity_type: 'channel',
          entity_id: id,
          sender_id: idOf(sender),
          created_at: new Date(at).toISOString(),
          notification_metadata: {
            tag: metadata.tag,
            content: {
              senderDisplayName: sender,
              channelType: channel.channelType,
              channelName: channel.name,
              messageId: `${id}-message`,
              ...metadata.content,
            },
          },
        } as unknown as UnifiedNotification,
      ],
    },
  };
};

const DM = (name: string) => ({ channelType: 'directMessage', name });
const PREVIEW_ROWS: NotificationInboxRow[] = PREVIEWS
  ? [
      previewRow('dm-reply', 'Mara', NOW + 8_000, DM('Mara'), {
        tag: 'channel_message_send',
        content: { messageContent: QUOTING_REPLY },
      }),
      previewRow(
        'group-reply',
        'Mara',
        NOW + 7_000,
        { channelType: 'private', name: 'Release crew' },
        {
          tag: 'channel_message_send',
          content: { messageContent: QUOTING_REPLY },
        }
      ),
      previewRow('reaction-reply', 'Leo', NOW + 6_000, DM('Leo'), {
        tag: 'channel_message_reaction',
        content: { messageContent: QUOTING_REPLY, emoji: '👍' },
      }),
      previewRow('dm-image', 'Sam', NOW + 5_000, DM('Sam'), {
        tag: 'channel_message_send',
        content: {
          messageContent: '',
          hasAttachments: true,
          attachmentKinds: ['image'],
        },
      }),
      previewRow(
        'group-images',
        'Noor',
        NOW + 4_000,
        { channelType: 'private', name: 'Release crew' },
        {
          tag: 'channel_message_send',
          content: {
            messageContent: '',
            hasAttachments: true,
            attachmentKinds: ['image', 'image', 'image'],
          },
        }
      ),
      previewRow('dm-video', 'Uma', NOW + 3_000, DM('Uma'), {
        tag: 'channel_message_send',
        content: {
          messageContent: '',
          hasAttachments: true,
          attachmentKinds: ['video'],
        },
      }),
      previewRow('dm-file', 'Vic', NOW + 2_000, DM('Vic'), {
        tag: 'channel_message_send',
        content: {
          messageContent: '',
          hasAttachments: true,
          attachmentKinds: ['file'],
        },
      }),
      // Stored before notifications recorded attachments at all.
      previewRow('dm-old-image', 'Ana', NOW + 1_000, DM('Ana'), {
        tag: 'channel_message_send',
        content: { messageContent: '' },
      }),
    ]
  : [];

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

const SHARING_TEAM = 'team-1';

const sharingRow = (at: number): NotificationInboxRow => ({
  id: 'crm-sharing',
  type: 'email_sharing_changed',
  alsoListedAs: ['email'],
  revision: 'rev',
  latestAt: at,
  actions: [{ kind: 'open' }],
  unseen: true,
  count: 1,
  content: {
    entity: {
      type: 'team',
      id: SHARING_TEAM,
      name: 'Example team',
      ownerId: idOf('Leo'),
    },
    notifications: [
      {
        id: 'crm-sharing-1',
        entity_type: 'team',
        entity_id: SHARING_TEAM,
        created_at: new Date(at).toISOString(),
        notification_event_type: 'crm_email_sharing_changed',
        notification_metadata: {
          tag: 'crm_email_sharing_changed',
          content: {
            teamId: SHARING_TEAM,
            reason: 'stopped_by_admin',
            trashedContacts: 1,
          },
        },
      } as unknown as UnifiedNotification,
    ],
  },
});

// A stack first, then one row per person.
const ROWS: NotificationInboxRow[] = [
  ...PREVIEW_ROWS,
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
  ...(SHARING ? [sharingRow(NOW - (PEOPLE.length + 3) * 1_000)] : []),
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
    markSeen: async (rows) => {
      for (const row of rows) window.__inboxSeen.push(row.id);
    },
  };
}

const inboxContext: NotificationsInboxContext = {
  requests: {
    resolveAccessRequest: async () => {},
    answerJoinRequest: async () => {},
  },
  createFeed: createFixtureFeed,
  createRowMenu: () => ({
    canAppendSplit: () => true,
    isOpenInSplit: () => false,
    canOpenInNewTab: () => true,
    hasLink: () => true,
    copyLink: async (notification) => {
      window.__inboxCopied.push(notification.id);
      return true;
    },
    markEmailRead: async () => {},
    notificationItems: () => [],
  }),
  userName: (userId) =>
    [...PEOPLE, OUTSIDER].find((name) => idOf(name) === userId),
  senderName: () => undefined,
  openUrl: () => {},
  filterStorage: {
    read: () => localStorage.getItem('inbox-fixture-filters'),
    write: (value) => localStorage.setItem('inbox-fixture-filters', value),
  },
  displayStorage: { read: () => null, write: () => {} },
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
      returnFocus: () => {},
      getOrchestrator: () => ({
        hasBlockHandle: () => true,
        getBlockHandle: async (id: string) => ({
          goToLocationFromParams: async (params: Record<string, unknown>) => {
            window.__inboxLocated.push({ id, params });
          },
        }),
      }),
      splits: () => [],
      getVisibleSplitCount: () => 1,
    } as unknown as SplitManager,
  };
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
                  onOpen={(row, { newSplit, newTab, notification }) => {
                    window.__inboxOpened.push(row.id);
                    window.__inboxMenuOpened.push({
                      id: notification?.id ?? row.id,
                      newSplit,
                      newTab: newTab === true,
                    });
                  }}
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

render(
  () => (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          {/* The desktop preview and Condensed rows read these. */}
          <GlobalAppStateProvider
            // Condensed rows are Home's, which read who the viewer muted.
            notificationSource={
              { mutedEntities: () => [] } as unknown as NotificationSource
            }
            blockOrchestrator={ORCHESTRATOR}
          >
            <EntityProvider>
              <UserContextProvider>
                <ChannelDirectoryProvider
                  directory={staticChannelDirectory(() => [])}
                >
                  <EmailLinksContextProvider>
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
