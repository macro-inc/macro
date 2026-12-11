import { fireAndForget } from '@core/util/fireAndForget';
import { accountManagerKeys } from '@queries/account-managers/keys';
import { calendarKeys } from '@queries/calendar/keys';
import { queryClient } from '@queries/client';
import { computerKeys } from '@queries/computers/keys';
import { invalidateEmailLinks } from '@queries/email/link';
import { harnessKeys } from '@queries/harnesses/keys';
import { messageKeys } from '@queries/messages/keys';
import { invalidateEntityNotifications } from '@queries/notification/user-notifications';
import { refreshEmailFollowup } from '@queries/reminders/email-refresh';
import { teamKeys } from '@queries/team/keys';
import { invalidateTeam } from '@queries/team/teams';
import { onCleanup } from 'solid-js';
import { match, P } from 'ts-pattern';
import { invalidateAgentAccessStates } from '../passwords/queries/agent-requests';
import { scheduledActionKeys } from '../routines/queries/keys';
import type { NotificationSource } from './notification-source';
import type { UnifiedNotification } from './types';

function refreshEntityNotifications(entityId: string) {
  fireAndForget(invalidateEntityNotifications(entityId), 'notifications');
}

function refreshChannel(
  notification: UnifiedNotification,
  threadId?: string | null
) {
  refreshEntityNotifications(notification.entity_id);
  if (threadId) refreshEntityNotifications(threadId);
}

async function refreshDeliveredEmailReminder(threadId: string) {
  try {
    await refreshEmailFollowup(threadId);
  } catch (error) {
    console.warn('Failed to refresh delivered email reminder', error);
  }
}

/**
 * Applies domain cache updates for a connection-gateway notification.
 *
 * Known notification types are handled explicitly. Unknown types are ignored
 * so a newer backend cannot break clients that have not added support yet.
 */
export function handleNotificationUpdate(notification: UnifiedNotification) {
  match(notification.notification_metadata)
    // The access_requests_changed push sent with each of these refreshes
    // what it changed (`useAccessRequestInvalidations`).
    .with(
      { tag: P.union('entity_access_requested', 'entity_access_granted') },
      () => {}
    )
    .with(
      { tag: 'channel_mention' },
      { tag: 'channel_message_reaction' },
      ({ content }) => {
        refreshChannel(
          notification,
          (content.threadId ?? content.messageId)?.toString()
        );
      }
    )
    .with({ tag: 'document_mention' }, ({ content }) => {
      refreshChannel(notification, content.threadId?.toString());
    })
    .with({ tag: 'mentioned_in_document_comment' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    .with({ tag: 'replied_to_document_comment_thread' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    .with({ tag: 'initiative_discussion' }, () => {
      const parent = { type: 'initiative', id: notification.entity_id };
      for (const key of [
        messageKeys.messages,
        messageKeys.messagesByIds,
        messageKeys.threadReplies,
      ]) {
        queryClient.invalidateQueries({ queryKey: [...key._def, parent] });
      }
      fireAndForget(
        invalidateEntityNotifications(notification.entity_id),
        'notifications'
      );
    })
    .with({ tag: 'commented_on_document' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    // An open event's details list the new request.
    .with({ tag: 'calendar_event_join_request' }, ({ content }) => {
      queryClient.invalidateQueries({
        queryKey: calendarKeys.joinRequests(content.eventId).queryKey,
      });
    })
    // An open item's pane and the agent's teammate sidebar list the new request.
    .with({ tag: 'password_access_requested' }, () => {
      fireAndForget(
        invalidateAgentAccessStates(queryClient),
        'notifications.password-access-requested'
      );
    })
    .with({ tag: 'crm_discussion' }, () => {
      const parent = {
        type: notification.entity_type,
        id: notification.entity_id,
      };
      for (const key of [
        messageKeys.messages,
        messageKeys.messagesByIds,
        messageKeys.threadReplies,
      ]) {
        queryClient.invalidateQueries({ queryKey: [...key._def, parent] });
      }
      fireAndForget(
        invalidateEntityNotifications(notification.entity_id),
        'notifications'
      );
    })
    .with(
      { tag: 'channel_invite' },
      { tag: 'channel_access_requested' },
      () => {
        refreshChannel(notification);
      }
    )
    .with({ tag: 'channel_message_send' }, () => {
      refreshChannel(notification);
    })
    .with({ tag: 'channel_message_reply' }, ({ content }) => {
      refreshChannel(notification, content.threadId?.toString());
    })
    .with({ tag: 'call_started' }, () => {
      refreshChannel(notification);
    })
    // DSS's `external_chat_changed` push already refreshes what an open page shows.
    .with({ tag: 'external_chat_message' }, () => {})
    // No query this handler refreshes holds email threads.
    .with({ tag: 'new_email' }, () => {})
    .with({ tag: 'reminder' }, () => {
      if (notification.entity_type !== 'email_thread') return;
      fireAndForget(
        refreshDeliveredEmailReminder(notification.entity_id),
        'notifications'
      );
    })
    .with({ tag: 'inbox_reauth_required' }, () => {
      invalidateEmailLinks();
    })
    .with({ tag: 'routine_run_finished' }, () => {
      queryClient.invalidateQueries({
        queryKey: scheduledActionKeys.list.queryKey,
      });
    })
    // Settings → Account Managers, the managed indicator and the agent's
    // Access row all read the grant this notice is about.
    .with({ tag: 'account_manager_notice' }, (metadata) => {
      queryClient.invalidateQueries({
        queryKey: accountManagerKeys.list.queryKey,
      });
      queryClient.invalidateQueries({
        queryKey: accountManagerKeys.history.queryKey,
      });
      queryClient.invalidateQueries({
        queryKey: accountManagerKeys.grant(metadata.content.grantId).queryKey,
      });
      queryClient.invalidateQueries({
        queryKey: accountManagerKeys.pair._def,
      });
    })
    // The computer's row in Runtimes shows its Claude account.
    .with({ tag: 'agent_sign_in_expiry' }, () => {
      queryClient.invalidateQueries({ queryKey: harnessKeys.list.queryKey });
    })
    // The computer's row and the setup dialog show its setup state.
    .with({ tag: 'computer_setup' }, (metadata) => {
      queryClient.invalidateQueries({ queryKey: computerKeys.list.queryKey });
      queryClient.invalidateQueries({ queryKey: harnessKeys.list.queryKey });
      // Loaded on demand: the notice pulls in the settings UI.
      fireAndForget(
        import('./computer-setup-toast').then(({ showComputerSetupToast }) =>
          showComputerSetupToast(metadata.content)
        ),
        'notifications'
      );
    })
    .with({ tag: 'team_member_joined' }, ({ content }) => {
      fireAndForget(invalidateTeam(content.teamId), 'notifications');
    })
    .with({ tag: 'invite_to_team' }, () => {
      queryClient.invalidateQueries({
        queryKey: teamKeys.userInvites.queryKey,
      });
    })
    .with({ tag: 'task_assigned' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    .with({ tag: 'ai_response' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    .with({ tag: 'github_pr_status_changed' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    .with({ tag: 'github_pr_check_run' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    .with({ tag: 'github_review_requested' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    .with({ tag: 'github_pr_comment' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    .with({ tag: 'github_pr_mention' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    .with({ tag: 'github_pr_review' }, () => {
      refreshEntityNotifications(notification.entity_id);
    })
    .with(
      {
        tag: P.union(
          'agent_session_settled',
          'agent_session_waiting_for_input',
          'agent_session_mentioned'
        ),
      },
      () => {
        refreshEntityNotifications(notification.entity_id);
      }
    )
    .otherwise(() => {
      // Ignore notification types introduced by a newer backend.
    });
}

/** Subscribe globally to notification-driven domain cache updates. */
export function useNotificationUpdates(notificationSource: NotificationSource) {
  const unsubscribe = notificationSource.subscribe(handleNotificationUpdate);
  onCleanup(unsubscribe);
}
