import { AgentSession } from '@core/agent-session/AgentSession';
import { publishSessionActivity } from '@core/agent-session/session-activity';
import { noteSessionActivity } from '@core/agent-session/session-turn';
import { WebsocketEvent } from '@macro-inc/collaboration/websocket';
import { handleAgentSessionChanges } from '@queries/agent-session/changes-sync';
import { handleAgentSessionPreview } from '@queries/agent-session/preview';
import { handleAgentSessionQueue } from '@queries/agent-session/queue-sync';
import {
  AGENT_SESSION_ACTIVITY_EVENT,
  AGENT_SESSION_CHANGES_EVENT,
  AGENT_SESSION_LOG_EVENT,
  AGENT_SESSION_QUEUE_EVENT,
  AGENT_SESSION_RENAMED_EVENT,
  AGENT_SESSION_UPDATED_EVENT,
  type AgentSessionActivityEvent,
  type AgentSessionChangesEvent,
  type AgentSessionLogEvent,
  type AgentSessionQueueEvent,
  type AgentSessionRenamedEvent,
  type AgentSessionUpdatedEvent,
} from '@queries/agent-session/realtime-protocol';
import {
  handleAgentSessionRenamed,
  handleAgentSessionUpdated,
  invalidateAgentSessionMetadata,
} from '@queries/agent-session/session-metadata-sync';
import {
  BLOCK_REACTIONS_CHANGED_EVENT,
  handleBlockReactionsChanged,
} from '@queries/block-reactions/sync';
import {
  BOT_PROFILE_CHANGED_EVENT,
  handleBotProfileChanged,
  invalidateBotProfiles,
} from '@queries/bots/profile-sync';
import { handleChannelAccessRequestChanged } from '@queries/channel/access-requests';
import {
  handleChannelPictureChanged,
  invalidateChannelPictures,
} from '@queries/channel/picture';
import { handleContactsInvalidation } from '@queries/contacts/refresh';
import { handleRefreshEmail } from '@queries/email/sync';
import { invalidateFavorites } from '@queries/favorites/favorites';
import {
  handleMessageEvent,
  handleTimelineActivity,
} from '@queries/messages/sync';
import { invalidateAllProperties } from '@queries/properties/tags';
import { invalidateAllSoup } from '@queries/soup/normalized-cache';
import {
  handlePullRequestUpdated,
  invalidatePullRequestMentions,
} from '@queries/storage/pr-mention-sync';
import { handleTaskDuplicateMatchesUpdated } from '@queries/storage/task-duplicates';
import {
  handleSystemStatusMessage,
  invalidateCurrentSystemStatus,
  SYSTEM_STATUS_MESSAGE_TYPE,
} from '@queries/system-status/status';
import { handleRefreshCalendar } from '../calendar/sync';
// Side-effect import: registers the scheduled-action live-update websocket
// listener. Must be imported somewhere that always loads on app start — this
// provider is guaranteed to mount alongside the other sync handlers.
import '@app/features/routines/queries/draft-jobs-sync';
import '@app/features/routines/queries/sync';
import {
  handleSchedulingCalendarRefresh,
  invalidateSchedulingBookings,
} from '@app/features/scheduling/queries/calendar-sync';
import { handleUserPictureChanged } from '@core/signal/profilePicture';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  createConnectionWebsocketEffect,
  parseWebsocketPayload,
  ws,
} from '@service-connection/websocket';
import { type Accessor, onCleanup } from 'solid-js';
import { match } from 'ts-pattern';

function withParsedWebsocketPayload<T>(
  type: string,
  payload: unknown,
  handle: (payload: T) => void
): void {
  const parsedPayload = parseWebsocketPayload<T>(type, payload);
  if (parsedPayload === undefined) return;

  handle(parsedPayload);
}

/** Keeps queries in sync with the connection websocket's updates for `userId`. */
export function useQuerySync(userId: Accessor<string | undefined>): void {
  ws.addEventListener(WebsocketEvent.Open, invalidateChannelPictures);
  onCleanup(() =>
    ws.removeEventListener(WebsocketEvent.Open, invalidateChannelPictures)
  );
  ws.addEventListener(WebsocketEvent.Open, invalidateBotProfiles);
  onCleanup(() =>
    ws.removeEventListener(WebsocketEvent.Open, invalidateBotProfiles)
  );
  // Also cover the first connection: a lookup can finish before the socket opens.
  ws.addEventListener(WebsocketEvent.Open, invalidateAgentSessionMetadata);
  onCleanup(() =>
    ws.removeEventListener(WebsocketEvent.Open, invalidateAgentSessionMetadata)
  );
  ws.addEventListener(WebsocketEvent.Open, invalidatePullRequestMentions);
  onCleanup(() =>
    ws.removeEventListener(WebsocketEvent.Open, invalidatePullRequestMentions)
  );
  ws.addEventListener(WebsocketEvent.Open, invalidateCurrentSystemStatus);
  onCleanup(() =>
    ws.removeEventListener(WebsocketEvent.Open, invalidateCurrentSystemStatus)
  );
  ws.addEventListener(WebsocketEvent.Open, invalidateSchedulingBookings);
  onCleanup(() =>
    ws.removeEventListener(WebsocketEvent.Open, invalidateSchedulingBookings)
  );

  createConnectionWebsocketEffect((data) => {
    match(data)
      .with({ type: 'github_pull_request_updated' }, () => {
        withParsedWebsocketPayload(data.type, data.data, (payload) => {
          fireAndForget(
            handlePullRequestUpdated(payload),
            'websocket-query-sync'
          );
        });
      })
      .with({ type: 'agent_session_preview' }, () => {
        withParsedWebsocketPayload<{ agentSessionId: string }>(
          data.type,
          data.data,
          handleAgentSessionPreview
        );
      })
      .with({ type: 'contacts_invalidation' }, () => {
        handleContactsInvalidation(
          parseWebsocketPayload(data.type, data.data),
          data.trace
        );
      })
      .with({ type: 'timeline_activity' }, () => {
        withParsedWebsocketPayload(
          data.type,
          data.data,
          handleTimelineActivity
        );
      })
      .with({ type: 'message_update' }, () => {
        withParsedWebsocketPayload<Parameters<typeof handleMessageEvent>[0]>(
          data.type,
          data.data,
          (event) => handleMessageEvent(event, userId())
        );
      })
      .with({ type: BLOCK_REACTIONS_CHANGED_EVENT }, () => {
        withParsedWebsocketPayload(
          data.type,
          data.data,
          handleBlockReactionsChanged
        );
      })
      .with({ type: 'comms_channel_picture' }, () => {
        withParsedWebsocketPayload(
          data.type,
          data.data,
          handleChannelPictureChanged
        );
      })
      .with({ type: BOT_PROFILE_CHANGED_EVENT }, () => {
        withParsedWebsocketPayload(
          data.type,
          data.data,
          handleBotProfileChanged
        );
      })
      .with({ type: 'user_picture_changed' }, () => {
        withParsedWebsocketPayload(
          data.type,
          data.data,
          handleUserPictureChanged
        );
      })
      .with({ type: 'channel_access_request_changed' }, () => {
        withParsedWebsocketPayload(
          data.type,
          data.data,
          handleChannelAccessRequestChanged
        );
      })
      // Frames appended to an agent session's log. An open session folds
      // them from its GraphQL log subscription; here they only mark a session
      // nobody has open as moving, so list rows follow its turn.
      .with({ type: AGENT_SESSION_LOG_EVENT }, () => {
        withParsedWebsocketPayload<AgentSessionLogEvent>(
          data.type,
          data.data,
          (event) => {
            if (!AgentSession.get(event.agentSessionId)) {
              noteSessionActivity(event.agentSessionId);
            }
          }
        );
      })
      .with({ type: AGENT_SESSION_UPDATED_EVENT }, () => {
        withParsedWebsocketPayload<AgentSessionUpdatedEvent>(
          data.type,
          data.data,
          handleAgentSessionUpdated
        );
      })
      .with({ type: AGENT_SESSION_ACTIVITY_EVENT }, () => {
        withParsedWebsocketPayload<AgentSessionActivityEvent>(
          data.type,
          data.data,
          (event) => publishSessionActivity(event.agentSessionId, event.text)
        );
      })
      .with({ type: AGENT_SESSION_RENAMED_EVENT }, () => {
        withParsedWebsocketPayload<AgentSessionRenamedEvent>(
          data.type,
          data.data,
          handleAgentSessionRenamed
        );
      })
      // A session's captured changes moved (capture started, landed, or
      // failed). The event carries no body; the changes summary refetches.
      .with({ type: AGENT_SESSION_CHANGES_EVENT }, () => {
        withParsedWebsocketPayload<AgentSessionChangesEvent>(
          data.type,
          data.data,
          (event) => {
            fireAndForget(
              handleAgentSessionChanges(event),
              'websocket-query-sync'
            );
          }
        );
      })
      // A session's whole action queue after a change. Full snapshot every
      // time: once one has arrived on this socket, the socket is the queue's
      // only writer and the last event wins unconditionally.
      .with({ type: AGENT_SESSION_QUEUE_EVENT }, () => {
        withParsedWebsocketPayload<AgentSessionQueueEvent>(
          data.type,
          data.data,
          handleAgentSessionQueue
        );
      })
      .with({ type: 'refresh_email' }, () => {
        withParsedWebsocketPayload(data.type, data.data, handleRefreshEmail);
      })
      .with({ type: 'refresh_calendar' }, () => {
        withParsedWebsocketPayload(data.type, data.data, (payload) => {
          handleRefreshCalendar(payload);
          handleSchedulingCalendarRefresh(payload);
        });
      })
      // Signup seeding is fire-and-forget, so refresh Soup and the provisioned
      // properties and favorites when it finishes.
      .with({ type: 'starter_docs_initialized' }, () => {
        fireAndForget(invalidateFavorites(), 'websocket-query-sync');
        fireAndForget(invalidateAllProperties(), 'websocket-query-sync');
        invalidateAllSoup();
      })
      .with({ type: SYSTEM_STATUS_MESSAGE_TYPE }, () => {
        handleSystemStatusMessage(data.data);
      })
      .with({ type: 'task_duplicate_matches_updated' }, () => {
        withParsedWebsocketPayload(
          data.type,
          data.data,
          handleTaskDuplicateMatchesUpdated
        );
      })
      .otherwise(() => {});
  });
}
