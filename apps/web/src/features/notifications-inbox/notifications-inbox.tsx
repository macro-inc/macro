import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { enablePasswords } from '@core/constant/featureFlags';
import { useSettingsState } from '@core/constant/SettingsState';
import { useUserId } from '@core/context/user';
import { getDisplayNameParts, tryMacroId } from '@core/user';
import { getShownEmailFor } from '@core/user/displayName';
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
import { Show } from 'solid-js';
import {
  type NotificationsInboxContext,
  NotificationsInboxProvider,
} from './context/notifications-inbox-context';
import { createAppRowMenu } from './create-app-row-menu';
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
import { NotificationsView } from './views/notifications-view';

const filterStorage = createUserScopedStorage('macro:notifications:filters:v1');
const displayStorage = createUserScopedStorage(
  'macro:notifications:condensed:v1'
);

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
    createRowMenu: createAppRowMenu,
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
    memberEmail: getShownEmailFor,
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
            calendarPreview={{
              open: (entity, { shown, replace }) =>
                calendarPreview.open(entity, {
                  search: inboxSearchFor(shown),
                  replace,
                }),
              isOpen: calendarPreview.isOpen,
              refocus: calendarPreview.refocus,
            }}
            onOpen={(row, { newSplit, newTab, forceInApp, notification }) =>
              openNotificationInSplit(row, {
                newSplit,
                newTab,
                forceInApp,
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
