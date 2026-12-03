import { makeCopyLinkAction } from '@app/features/next-soup/actions/make-copy-link-action';
import { makeMarkUnreadAction } from '@app/features/next-soup/actions/make-mark-unread-action';
import { makeMuteAction } from '@app/features/next-soup/actions/make-mute-action';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { enablePasswords } from '@core/constant/featureFlags';
import { useSettingsState } from '@core/constant/SettingsState';
import { useUserId } from '@core/context/user';
import { getDisplayNameParts, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import { openExternalUrl } from '@core/util/url';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import {
  getGithubSenderLogin,
  isGithubNotificationType,
} from '@entity/extractors-notification/notification-description-helpers';
import { setDoneOverride } from '@notifications/notification-source';
import type { UnifiedNotification } from '@notifications/types';
import { useRespondToCalendarJoinRequestMutation } from '@queries/calendar/join-requests';
import { revalidateNotificationReaders } from '@queries/notification/revalidation';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { createConnectionWebsocketEffect } from '@service-connection/websocket';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
  subscribeGraphqlSoupReconnected,
} from '@service-storage/graphql-soup';
import { createMemo, Show } from 'solid-js';
import type { NotificationsFeedHost } from './context/notifications-feed-host';
import {
  type NotificationsInboxContext,
  NotificationsInboxProvider,
} from './context/notifications-inbox-context';
import { inboxSearchFor, useInboxShownRowLocation } from './inbox-location';
import { useNotificationsCalendarPreview } from './notifications-calendar-preview';
import {
  isVisibleInboxRow,
  openNotificationInSplit,
} from './open-notification-in-split';
import {
  INBOX_CLEAR_UPDATED,
  parseInboxClearUpdate,
} from './queries/inbox-clear-update';
import { createNotificationInboxSource } from './queries/notification-inbox-source';
import { resolveAccessRequest } from './queries/row-actions';
import { useNotificationsFeedFlag } from './use-notifications-feed-flag';
import { NotificationsView } from './views/notifications-view';

// What the feed's cards embed loads with the first card that shows it, so the
// list, which every reader without the feed's rollout has, loads none of it.
const InboxReplyComposer = lazyNamed(
  () => import('./inbox-reply-composer'),
  'InboxReplyComposer'
);
const InboxMessageThread = lazyNamed(
  () => import('./inbox-message-thread'),
  'InboxMessageThread'
);
const InboxEmailThread = lazyNamed(
  () => import('./inbox-email-thread'),
  'InboxEmailThread'
);
const InboxCommentThread = lazyNamed(
  () => import('./inbox-comment-thread'),
  'InboxCommentThread'
);
const InboxPullRequest = lazyNamed(
  () => import('./inbox-pull-request'),
  'InboxPullRequest'
);
const InboxAgentSession = lazyNamed(
  () => import('./inbox-agent-session'),
  'InboxAgentSession'
);
const InboxDocument = lazyNamed(
  () => import('./inbox-document'),
  'InboxDocument'
);

const filterStorage = createUserScopedStorage('macro:notifications:filters:v1');
const displayStorage = createUserScopedStorage(
  'macro:notifications:condensed:v1'
);
const layoutStorage = createUserScopedStorage('macro:notifications:layout:v1');

function userName(userId: string): string | undefined {
  const parts = getDisplayNameParts(tryMacroId(userId), {
    emailFallback: 'local-part',
  });
  return parts.firstName || parts.fullName || undefined;
}

function senderName(notification: UnifiedNotification): string | undefined {
  const metadata = notification.notification_metadata;
  // Bots and agents have no user id; they name themselves in the metadata.
  if (
    'senderDisplayName' in metadata.content &&
    metadata.content.senderDisplayName
  ) {
    return metadata.content.senderDisplayName;
  }
  // GitHub senders keep their GitHub login, even when linked to Macro.
  if (isGithubNotificationType(metadata.tag)) {
    return getGithubSenderLogin(notification);
  }
  return undefined;
}

function createAppNotificationsInboxContext(
  userId: string,
  answerJoinRequest: NotificationsInboxContext['requests']['answerJoinRequest'],
  includeRow: (row: Parameters<typeof isVisibleInboxRow>[0]) => boolean
): NotificationsInboxContext {
  return {
    requests: { resolveAccessRequest, answerJoinRequest },
    createFeed: (scope) =>
      createNotificationInboxSource({
        client: getGraphqlSoupClient,
        cacheHost: getGraphqlCacheHost,
        scope,
        enabled: () => true,
        includeRow,
        onReconnected: subscribeGraphqlSoupReconnected,
        onClearUpdated: (listener) =>
          createConnectionWebsocketEffect((message) => {
            if (message.type !== INBOX_CLEAR_UPDATED) return;
            const clearId = parseInboxClearUpdate(message.data);
            if (clearId) listener(clearId);
          }),
        overrideNotificationsDone: (ids) => setDoneOverride(ids, true),
        revalidateNotifications: revalidateNotificationReaders,
      }),
    userName,
    senderName,
    openUrl: openExternalUrl,
    filterStorage: {
      read: () => filterStorage.read(userId),
      write: (value) => filterStorage.write(userId, value),
    },
    displayStorage: {
      read: () => displayStorage.read(userId),
      write: (value) => displayStorage.write(userId, value),
    },
    layoutStorage: {
      read: () => layoutStorage.read(userId),
      write: (value) => layoutStorage.write(userId, value),
    },
  };
}

/**
 * What the desktop feed of cards takes from the app: on a conversation's card
 * the channel's own messages (the standalone thread, which marks nothing read,
 * untracked) and its composer, on an email's its thread view, on a document
 * comment's its comment thread, on a PR's its status and whole page, on an
 * agent session's its transcript and composer, on a document's or task's the
 * document, and for a row's More menu the app's own mute menu, copy link and
 * Mark Unread.
 */
function createFeedHost(): NotificationsFeedHost {
  const notificationSource = useGlobalNotificationSource();
  const mute = makeMuteAction({ notificationSource: () => notificationSource });
  // The menu's own check says the link was copied.
  const copyLink = makeCopyLinkAction({ silent: true });
  const markUnread = makeMarkUnreadAction();
  return {
    ReplyComposer: InboxReplyComposer,
    MessageThread: InboxMessageThread,
    EmailThread: InboxEmailThread,
    CommentThread: InboxCommentThread,
    PullRequest: InboxPullRequest,
    AgentSession: InboxAgentSession,
    Document: InboxDocument,
    muteMenu: (entity) =>
      mute.canExecute(entity) ? mute.menu([entity]) : undefined,
    copyLink: async (entity) => (await copyLink.execute([entity])) === true,
    markUnread: (entity) =>
      markUnread.canExecute(entity)
        ? () =>
            fireAndForget(markUnread.execute([entity]), 'notifications-inbox')
        : undefined,
  };
}

/** The Notifications view with the app's feed, notification state and navigation. */
export function NotificationsInbox() {
  const panel = useSplitPanelOrThrow();
  const flag = useFeatureFlag(enablePasswords);
  const enabled = () => !flag().loading && flag().enabled;
  const team = useCurrentTeamQuery(enabled);
  const passwords = {
    enabled,
    teamId: () => (team.isSuccess ? team.data?.team.id : undefined),
  };
  const userId = useUserId();
  const { openSettings } = useSettingsState();
  const respondToJoinRequest = useRespondToCalendarJoinRequestMutation();
  const calendarPreview = useNotificationsCalendarPreview();
  const shownRow = useInboxShownRowLocation(calendarPreview);
  // Built only while the feed's rollout is on, so off mounts nothing new.
  const feedEnabled = useNotificationsFeedFlag();
  const feed = createMemo(() => (feedEnabled() ? createFeedHost() : undefined));
  const answerJoinRequest: NotificationsInboxContext['requests']['answerJoinRequest'] =
    async (request, accept) => {
      await respondToJoinRequest.mutateAsync({
        request: { id: request.requestId, eventId: request.eventId },
        decision: accept ? 'accept' : 'decline',
      });
    };
  return (
    <Show when={userId()} keyed>
      {(id) => (
        <NotificationsInboxProvider
          value={createAppNotificationsInboxContext(
            id,
            answerJoinRequest,
            (row) => isVisibleInboxRow(row, passwords)
          )}
        >
          <NotificationsView
            onOpenSettings={() => openSettings('Notifications')}
            shownRow={shownRow}
            feed={feed()}
            calendarPreview={{
              open: (entity, { shown, replace }) =>
                calendarPreview.open(entity, {
                  search: inboxSearchFor(shown),
                  replace,
                }),
              isOpen: calendarPreview.isOpen,
              refocus: calendarPreview.refocus,
            }}
            onOpen={(row, { newSplit, notification }) =>
              openNotificationInSplit(row, {
                newSplit,
                notification,
                splitHandle: panel.handle,
                passwords,
              })
            }
          />
        </NotificationsInboxProvider>
      )}
    </Show>
  );
}
