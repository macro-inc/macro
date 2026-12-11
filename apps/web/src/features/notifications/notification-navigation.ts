import { openCalendarView } from '@app/features/calendar-view/calendar-navigation';
import { createCalendarRange } from '@app/features/calendar-view/calendar-range';
import { crmRecordContent } from '@app/features/crm/crm-hosted-content';
import { requestComputerSetup } from '@app/features/settings/computers/primitives/setup-request';
import { requestRuntimeShare } from '@app/features/settings/runtimeSettingsState';
import { analytics } from '@app/lib/analytics';
import { tryOpenGithubPullRequestExternally } from '@app/preferences/github-pull-request-open';
import { paneRoute } from '@app/routes/app-route';
import {
  channelFallbackNameState,
  getChannelParams,
  navigateToChannelMessage,
} from '@block-channel/utils/link';
import { markdownCommentRoute } from '@block-md/markdown-route';
import { prefetchChannelTarget } from '@channel/queries/prefetch-channel-target';
import { contentReference } from '@components/app/split-layout/content-reference';
import type {
  EntryState,
  SplitContent,
  SplitHandle,
  SplitManager,
} from '@components/app/split-layout/layoutManager';
import type { BlockAlias, BlockName } from '@core/block';
import { getPermissions } from '@core/component/SharePermissions';
import { toast } from '@core/component/Toast/Toast';
import { itemToBlockName, resolveBlockAlias } from '@core/constant/allBlocks';
import {
  enableAgentTeammates,
  enablePasswords,
  enableWhatsappLinked,
  isFeatureEnabled,
  USE_MACRO_PR_SUMMARY_BLOCK,
} from '@core/constant/featureFlags';
import { COMMENT_LINK_PARAM } from '@core/messages/comment-link';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { NotificationType } from '@core/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { catchToResult } from '@core/util/result';
import { openExternalUrl } from '@core/util/url';
import { Telemetry } from '@macro-inc/observability';
import { getNotificationById } from '@queries/notification/user-notifications';
import type { PushNotificationNavigation } from '@service-notification/generated/schemas/pushNotificationNavigation';
import { errAsync, ResultAsync } from 'neverthrow';
import { match, P } from 'ts-pattern';
import { shareEntity } from '../access-requests/core/types';
import { externalChatContent } from '../external-view/hosted-content';
import { projectRouteId } from '../projects/core/route';
import { projectHostedContent } from '../projects/project-content';
import { routineContent } from '../routines/routine-navigation';
import {
  getDocumentCommentLocation,
  type NotificationEntityOverride,
} from './document-comment-location';
import { GITHUB_EVENT_TYPES } from './github-event-types';
import { isChannelNotification } from './notification-helpers';
import { getNotificationChannelName } from './notification-metadata';
import type { NotificationSource } from './notification-source';
import { CHANNEL_EVENT_TYPES } from './notification-source';
import {
  getMostRecentNotification,
  stackNotifications,
} from './notification-stacking';
import { joinedTeamId } from './team-member-joined';
import type { UnifiedNotification } from './types';

/**
 * Go to location via global block orchestrator.
 */
async function goToLocationInSplit(
  layoutManager: SplitManager,
  type: BlockName | BlockAlias,
  id: string,
  params: Record<string, unknown>
) {
  const orchestrator = layoutManager.getOrchestrator();
  if (!orchestrator) return;
  const handle = await orchestrator.getBlockHandle(id, resolveBlockAlias(type));
  await handle?.goToLocationFromParams(params);
}

/** Opens or activates the requested content from the source split. */
type OpenOptions = {
  newSplit?: boolean;
  sourceHandle?: SplitHandle;
  onApplied?: VoidFunction;
};

/** Opens `content` and returns the layout's result, for callers that act on reuse. */
function openContentWithResult(
  layoutManager: SplitManager,
  content: SplitContent,
  options: OpenOptions
) {
  let onApplied = options.onApplied;
  const reportApplied = () => {
    const callback = onApplied;
    onApplied = undefined;
    callback?.();
  };
  const result = layoutManager.openWithSplit(content, {
    activate: true,
    referredFrom: null,
    preferNewSplit: options.newSplit,
    handle: options.sourceHandle,
    ...(options.onApplied ? { onApplied: reportApplied } : {}),
  });
  if (result?.status === 'opened' || result?.status === 'reused')
    reportApplied();
  return result;
}

function openContent(
  layoutManager: SplitManager,
  content: SplitContent,
  options: OpenOptions
): void {
  openContentWithResult(layoutManager, content, options);
}

/** Chats open in External's main pane; the chat's route claim reuses an open one. */
function openExternalChat(
  layoutManager: SplitManager,
  chatId: string,
  options: OpenOptions
) {
  openContent(layoutManager, externalChatContent(chatId), options);
}

function openSplitIfNotOpen(
  layoutManager: SplitManager,
  type: BlockName | BlockAlias | 'component',
  id: string,
  options: OpenOptions & {
    params?: Record<string, unknown>;
    state?: EntryState;
  } = {}
) {
  const existing = layoutManager.getSplitByContent(type, id);
  if (existing) {
    existing.activate();
    options.onApplied?.();
  } else {
    let content = contentReference(type, id);
    if (options.state) content = { ...content, state: options.state };
    // A touch page takes a markdown document's comment from its route; it has
    // no handle to send the comment to yet.
    const commentRoute = isTouchDevice()
      ? markdownCommentRoute({ type, id, params: options.params })
      : undefined;
    if (commentRoute) {
      openContent(
        layoutManager,
        { ...content, entryMetadata: { search: commentRoute } },
        options
      );
      return;
    }
    openContent(layoutManager, content, options);
  }
  if (options.params && type !== 'component') {
    goToLocationInSplit(layoutManager, type, id, options.params).catch(
      (error) => Telemetry.error(error, { surface: 'notification-navigation' })
    );
  }
}

/**
 * Open a company or contact, scrolled to `commentId` in its Discussion when
 * one is given. Desktop shows records in Customers, which takes the comment
 * from its route.
 */
function openCrmRecord(
  layoutManager: SplitManager,
  record: { type: 'company' | 'contact'; id: string },
  commentId: string | undefined,
  options: OpenOptions
) {
  if (isTouchDevice()) {
    openSplitIfNotOpen(layoutManager, record.type, record.id, {
      ...options,
      params: commentId ? { [COMMENT_LINK_PARAM]: commentId } : undefined,
    });
    return;
  }
  let pending = options.onApplied;
  const reportApplied = () => {
    const callback = pending;
    pending = undefined;
    callback?.();
  };
  const result = layoutManager.openWithSplit(
    crmRecordContent(record, commentId),
    {
      activate: true,
      referredFrom: null,
      preferNewSplit: options.newSplit,
      handle: options.sourceHandle,
      allowDuplicate: true,
      ...(options.onApplied ? { onApplied: reportApplied } : {}),
    }
  );
  if (result.status === 'opened' || result.status === 'reused') reportApplied();
}

/** The channel message a ping is about, when it names one. */
function pingMessage(notification: UnifiedNotification) {
  const meta = notification.notification_metadata;
  if (meta.tag !== 'ping' || notification.entity_type !== 'channel') return;
  const message = meta.content.message;
  if (!message) return;
  return {
    messageId: message.messageId,
    threadId: message.threadId ?? undefined,
  };
}

/** A ping opens the entity its sender linked. */
function openPingLink(
  notification: UnifiedNotification,
  sourceHandle?: SplitHandle,
  onApplied?: VoidFunction
): ((layoutManager: SplitManager, newSplit?: boolean) => Promise<void>) | null {
  const id = notification.entity_id;
  const message = pingMessage(notification);
  const channelName = getNotificationChannelName(notification);
  if (message) {
    return async (lm: SplitManager, newSplit = false) => {
      await navigateToChannelMessage(
        lm.getOrchestrator(),
        id,
        message.messageId,
        message.threadId,
        {
          splitManager: lm,
          preferNewSplit: newSplit,
          sourceHandle,
          fallbackName: channelName,
          ...(onApplied ? { onApplied } : {}),
        }
      );
    };
  }

  const block = match(notification.entity_type)
    .with('chat', () => 'chat' as const)
    .with('channel', () => 'channel' as const)
    .with('project', () => 'project' as const)
    .with('email_thread', () => 'email' as const)
    .with('agent_session', () => 'agent' as const)
    .with(
      'document',
      'initiative',
      'calendar_event',
      'crm_company',
      'crm_contact',
      () => undefined
    )
    .otherwise(() => null);
  if (block === null) return null;

  return async (lm: SplitManager, newSplit = false) => {
    const options = { newSplit, sourceHandle, onApplied };
    if (block) {
      openSplitIfNotOpen(lm, block, id, {
        ...options,
        state: channelFallbackNameState(channelName),
      });
      return;
    }

    if (notification.entity_type === 'initiative') {
      // The project's Tasks-hosted identity, so the router hands it to a
      // split already showing the project; the legacy route id matches none.
      openContent(lm, projectHostedContent(id, 'overview'), options);
      return;
    }

    if (notification.entity_type === 'calendar_event') {
      openCalendarView(
        { eventId: id },
        {
          manager: lm,
          handle: sourceHandle,
          openInNewSplit: newSplit,
          ...(onApplied ? { onApplied } : {}),
        }
      );
      return;
    }

    if (
      notification.entity_type === 'crm_company' ||
      notification.entity_type === 'crm_contact'
    ) {
      const type =
        notification.entity_type === 'crm_contact' ? 'contact' : 'company';
      openCrmRecord(lm, { type, id }, undefined, options);
      return;
    }

    // Tasks, pings and files are all documents; their block comes from the
    // document itself, or plain document routing when it can't be loaded.
    const metadata = await catchToResult(async () =>
      (
        await import('@queries/storage/document-metadata')
      ).fetchDocumentMetadata(id)
    );
    if (metadata.isErr()) {
      Telemetry.error(metadata.error, { surface: 'notification-navigation' });
    }
    const document = metadata.isOk() ? metadata.value : undefined;
    openSplitIfNotOpen(
      lm,
      itemToBlockName({
        type: 'document',
        fileType: document?.fileType ?? undefined,
        subType:
          document?.subType && document.subType !== 'initiative_description'
            ? { type: document.subType }
            : undefined,
      }),
      id,
      options
    );
  };
}

export function getChannelNotificationParams(
  notification: UnifiedNotification
): { messageId?: string; threadId?: string; params?: Record<string, string> } {
  // A ping about a message points at it as a mention would.
  const noted = pingMessage(notification);
  if (noted) {
    return {
      ...noted,
      params: getChannelParams(noted.messageId, noted.threadId),
    };
  }
  if (!isChannelNotification(notification)) return {};

  const meta = notification.notification_metadata;
  const { messageId, threadId } = match(meta)
    .with({ tag: 'channel_mention' }, (m) => ({
      messageId: m.content.messageId,
      threadId: m.content.threadId ?? undefined,
    }))
    .with({ tag: 'channel_message_send' }, (m) => ({
      messageId: m.content.messageId,
      threadId: m.content.messageId,
    }))
    .with({ tag: 'channel_message_reaction' }, (m) => ({
      messageId: m.content.messageId,
      threadId: m.content.threadId ?? undefined,
    }))
    .with({ tag: 'channel_message_reply' }, (m) => ({
      messageId: m.content.messageId,
      threadId: m.content.threadId,
    }))
    .with({ tag: 'document_mention' }, (m) => ({
      messageId: m.content.messageId,
      threadId: m.content.threadId ?? undefined,
    }))
    .exhaustive();

  const params = messageId ? getChannelParams(messageId, threadId) : undefined;
  return { messageId, threadId, params };
}

/**
 * Opens a channel notification.
 */
async function openChannelNotification(
  notification: UnifiedNotification,
  layoutManager: SplitManager,
  newSplit: boolean = false,
  sourceHandle?: SplitHandle,
  onApplied?: VoidFunction
) {
  const channelId = notification.entity_id;
  const { messageId, threadId } = getChannelNotificationParams(notification);
  const channelName = getNotificationChannelName(notification);

  if (!messageId) {
    openSplitIfNotOpen(layoutManager, 'channel', channelId, {
      newSplit,
      sourceHandle,
      onApplied,
      state: channelFallbackNameState(channelName),
    });
    return;
  }

  const orchestrator = layoutManager.getOrchestrator();
  await navigateToChannelMessage(orchestrator, channelId, messageId, threadId, {
    splitManager: layoutManager,
    preferNewSplit: newSplit,
    sourceHandle,
    fallbackName: channelName,
    ...(onApplied ? { onApplied } : {}),
  });
}

type NotSupportedError = {
  tag: 'NotSupportedError';
  notificationType: NotificationType;
};

type NotFoundError = {
  tag: 'NotFoundError';
  notificationId: string;
};

type NavigationDeferredError = {
  tag: 'NavigationDeferredError';
  notificationId: string;
};

type NavigationFailedError = {
  tag: 'NavigationFailedError';
  cause: unknown;
};

type OpenNotificationFromIdError =
  | NotSupportedError
  | NotFoundError
  | NavigationDeferredError
  | NavigationFailedError;

/**
 * GitHub URLs carried by a GitHub pull request notification: for check runs,
 * `primary` prefers the check run URL and `fallback` keeps the PR URL.
 */
export function githubNotificationUrls(
  notification: UnifiedNotification | undefined
): { primary?: string; fallback?: string } {
  const meta = notification?.notification_metadata;
  if (!meta) return {};
  if (
    meta.tag !== 'github_pr_status_changed' &&
    meta.tag !== 'github_review_requested' &&
    meta.tag !== 'github_pr_comment' &&
    meta.tag !== 'github_pr_mention' &&
    meta.tag !== 'github_pr_review' &&
    meta.tag !== 'github_pr_check_run'
  ) {
    return {};
  }
  if (meta.tag === 'github_pr_check_run') {
    return {
      primary: meta.content.checkUrl || meta.content.url,
      fallback: meta.content.url,
    };
  }
  return { primary: meta.content.url };
}

function getSupportedHandler(
  notification: UnifiedNotification,
  entity?: NotificationEntityOverride,
  sourceHandle?: SplitHandle,
  onApplied?: VoidFunction,
  forceInApp?: boolean
): ((layoutManager: SplitManager, newSplit?: boolean) => Promise<void>) | null {
  const tag = notification.notification_metadata.tag as NotificationType;

  return (
    match(tag)
      .with(
        P.union(...CHANNEL_EVENT_TYPES),
        () =>
          (lm: SplitManager, newSplit: boolean = false) =>
            openChannelNotification(
              notification,
              lm,
              newSplit,
              sourceHandle,
              onApplied
            )
      )
      .with(
        'ai_response',
        () =>
          async (lm: SplitManager, newSplit: boolean = false) =>
            openSplitIfNotOpen(lm, 'chat', notification.entity_id, {
              newSplit,
              sourceHandle,
              onApplied,
            })
      )
      .with('external_chat_message', () => {
        if (!isFeatureEnabled(enableWhatsappLinked)) return null;
        return async (lm: SplitManager, newSplit: boolean = false) =>
          openExternalChat(lm, notification.entity_id, {
            newSplit,
            sourceHandle,
            onApplied,
          });
      })
      .with('new_email', () => {
        const meta = notification.notification_metadata;
        if (meta.tag !== 'new_email') return null;
        return async (lm: SplitManager, newSplit: boolean = false) => {
          openSplitIfNotOpen(lm, 'email', meta.content.threadId, {
            newSplit,
            sourceHandle,
            onApplied,
          });
        };
      })
      .with(
        'channel_invite',
        'channel_access_requested',
        () =>
          async (lm: SplitManager, newSplit: boolean = false) =>
            openSplitIfNotOpen(lm, 'channel', notification.entity_id, {
              newSplit,
              sourceHandle,
              onApplied,
              state: channelFallbackNameState(
                getNotificationChannelName(notification)
              ),
            })
      )
      .with('entity_access_requested', 'entity_access_granted', () => {
        const meta = notification.notification_metadata;
        if (
          meta.tag !== 'entity_access_requested' &&
          meta.tag !== 'entity_access_granted'
        )
          return null;
        const target = shareEntity(
          notification.entity_type,
          notification.entity_id
        );
        if (
          !target ||
          (target.entityType === 'external_chat' &&
            !isFeatureEnabled(enableWhatsappLinked))
        )
          return null;
        // A runtime has no page of its own: its requests wait in its Share menu.
        if (target.entityType === 'harness') {
          const harnessId = target.entityId;
          return async (lm: SplitManager, newSplit = false) =>
            Telemetry.span(
              'access_requests.notification.open',
              async (span) => {
                span.setAttr('entity.id', harnessId);
                span.setAttr('entity.type', 'harness');
                span.setAttr('notification.id', notification.id);
                span.setAttr('notification.type', meta.tag);
                span.setAttr('access_request.id', meta.content.requestId);
                requestRuntimeShare(
                  harnessId,
                  meta.tag === 'entity_access_requested'
                );
                openRuntimesSettings(lm, { newSplit, sourceHandle, onApplied });
              }
            );
        }
        const sharedEntityType = target.entityType;
        return async (lm: SplitManager, newSplit = false) =>
          Telemetry.span('access_requests.notification.open', async (span) => {
            span.setAttr('entity.id', target.entityId);
            span.setAttr('entity.type', target.entityType);
            span.setAttr('notification.id', notification.id);
            span.setAttr('notification.type', meta.tag);
            span.setAttr('access_request.id', meta.content.requestId);
            try {
              const [{ fetchAccessRequestState }, { openShareModal }] =
                await Promise.all([
                  import('@queries/access-requests/requests'),
                  import('@core/component/TopBar/shareModal'),
                ]);
              const state = await span.span(
                'access_requests.notification.state',
                async (phase) => {
                  try {
                    const state = await fetchAccessRequestState(target);
                    phase.setAttr('access_requests.outcome', 'loaded');
                    return state;
                  } catch (error) {
                    phase.setAttr('access_requests.outcome', 'error');
                    phase.error('Access-request state could not be loaded');
                    throw error;
                  }
                }
              );
              const document =
                target.entityType === 'document'
                  ? await span.span(
                      'access_requests.notification.metadata',
                      async (phase) => {
                        if (state.accessLevel == null) {
                          phase.setAttr(
                            'access_requests.outcome',
                            'skipped_no_access'
                          );
                          return;
                        }
                        const result = await catchToResult(async () =>
                          (
                            await import('@queries/storage/document-metadata')
                          ).fetchDocumentMetadata(target.entityId)
                        );
                        phase.setAttr(
                          'access_requests.outcome',
                          result.isOk() ? 'loaded' : 'fallback'
                        );
                        if (result.isErr()) {
                          phase.error(
                            'Document metadata unavailable; using notification routing'
                          );
                          return;
                        }
                        return result.value;
                      }
                    )
                  : undefined;
              const block =
                sharedEntityType === 'external_chat'
                  ? 'external_chat'
                  : sharedEntityType === 'initiative'
                    ? 'initiative'
                    : itemToBlockName({
                        type:
                          sharedEntityType === 'email_thread'
                            ? 'email'
                            : sharedEntityType,
                        fileType:
                          document?.fileType ??
                          entity?.fileType ??
                          meta.content.fileType ??
                          undefined,
                        subType:
                          document?.subType &&
                          document.subType !== 'initiative_description'
                            ? { type: document.subType }
                            : undefined,
                      });
              const applied = () => {
                onApplied?.();
                if (meta.tag === 'entity_access_requested')
                  openShareModal({
                    id: target.entityId,
                    itemType:
                      sharedEntityType === 'email_thread'
                        ? 'email'
                        : sharedEntityType,
                    blockAlias: block,
                    name: meta.content.entityName,
                    owner: state.owner ?? undefined,
                    userPermissions: getPermissions(
                      state.accessLevel ?? undefined
                    ),
                  });
              };
              span.setAttr('access_requests.outcome', 'navigation_requested');
              if (block === 'external_chat')
                openExternalChat(lm, target.entityId, {
                  newSplit,
                  sourceHandle,
                  onApplied: applied,
                });
              else
                openSplitIfNotOpen(
                  lm,
                  block === 'initiative' ? 'component' : block,
                  block === 'initiative'
                    ? projectRouteId({
                        id: target.entityId,
                        section: 'overview',
                      })
                    : target.entityId,
                  { newSplit, sourceHandle, onApplied: applied }
                );
            } catch {
              span.setAttr('access_requests.outcome', 'error');
              span.error('Access-request notification could not be opened');
              toast.failure(
                'Could not open sharing. You may no longer have access.'
              );
            }
          });
      })
      .with('invite_to_team', () => null)
      .with(
        'call_started',
        () =>
          async (lm: SplitManager, newSplit: boolean = false) =>
            openSplitIfNotOpen(lm, 'channel', notification.entity_id, {
              newSplit,
              sourceHandle,
              onApplied,
              state: channelFallbackNameState(
                getNotificationChannelName(notification)
              ),
            })
      )
      // Every agent-session kind opens the session itself: the chip in the
      // thread is one surface for it, and a session prompted from the split
      // has no chip at all.
      .with(
        P.union(
          'agent_session_settled',
          'agent_session_waiting_for_input',
          'agent_session_mentioned'
        ),
        () => {
          const meta = notification.notification_metadata;
          if (
            meta.tag !== 'agent_session_settled' &&
            meta.tag !== 'agent_session_waiting_for_input' &&
            meta.tag !== 'agent_session_mentioned'
          ) {
            return null;
          }
          return async (lm: SplitManager, newSplit: boolean = false) => {
            openSplitIfNotOpen(lm, 'agent', meta.content.sessionId, {
              newSplit,
              sourceHandle,
              onApplied,
            });
          };
        }
      )
      .with('task_assigned', () => {
        const meta = notification.notification_metadata;
        if (meta.tag !== 'task_assigned') return null;
        return async (lm: SplitManager, newSplit: boolean = false) => {
          openSplitIfNotOpen(lm, 'task', meta.content.taskId, {
            newSplit,
            sourceHandle,
            onApplied,
          });
        };
      })
      .with(P.union(...GITHUB_EVENT_TYPES), () => {
        const meta = notification.notification_metadata;
        if (
          meta.tag !== 'github_pr_status_changed' &&
          meta.tag !== 'github_review_requested' &&
          meta.tag !== 'github_pr_comment' &&
          meta.tag !== 'github_pr_mention' &&
          meta.tag !== 'github_pr_review' &&
          meta.tag !== 'github_pr_check_run'
        ) {
          return null;
        }
        return async (lm: SplitManager, newSplit: boolean = false) => {
          let url = meta.content.url;
          if (meta.tag === 'github_pr_check_run') {
            url = meta.content.checkUrl || meta.content.url;
          }

          if (
            !forceInApp &&
            (tryOpenGithubPullRequestExternally(url) ||
              tryOpenGithubPullRequestExternally(meta.content.url))
          ) {
            onApplied?.();
            return;
          }

          if (USE_MACRO_PR_SUMMARY_BLOCK) {
            openSplitIfNotOpen(lm, 'pr', notification.entity_id, {
              newSplit,
              sourceHandle,
              onApplied,
            });
            return;
          }

          openExternalUrl(url);
          onApplied?.();
        };
      })
      .with('initiative_discussion', () => {
        const meta = notification.notification_metadata;
        if (
          meta.tag !== 'initiative_discussion' ||
          notification.entity_type !== 'initiative'
        )
          return null;
        return async (lm: SplitManager, newSplit = false) => {
          openContent(
            lm,
            projectHostedContent(
              notification.entity_id,
              'overview',
              meta.content.messageId
            ),
            { newSplit, sourceHandle, onApplied }
          );
        };
      })
      .with(
        P.union(
          'mentioned_in_document_comment',
          'replied_to_document_comment_thread',
          'commented_on_document'
        ),
        () => {
          const location = getDocumentCommentLocation(notification, entity);
          if (!location) return null;

          return async (lm: SplitManager, newSplit: boolean = false) =>
            openSplitIfNotOpen(lm, location.blockName, notification.entity_id, {
              newSplit,
              params: location.params,
              sourceHandle,
              onApplied,
            });
        }
      )
      .with('reminder', () => {
        if (notification.entity_type !== 'email_thread') return null;
        return async (lm: SplitManager, newSplit: boolean = false) => {
          openSplitIfNotOpen(lm, 'email', notification.entity_id, {
            newSplit,
            sourceHandle,
            onApplied,
          });
        };
      })
      .with('calendar_event_reminder', () => {
        const meta = notification.notification_metadata;
        if (meta.tag !== 'calendar_event_reminder') return null;

        return async (lm: SplitManager, newSplit: boolean = false) => {
          const content = meta.content;
          const time = content.startsAt
            ? {
                kind: 'timed' as const,
                startsAt: content.startsAt,
                endsAt: content.endsAt ?? undefined,
              }
            : content.startDate
              ? { kind: 'allDay' as const, startDate: content.startDate }
              : undefined;
          const range = time ? createCalendarRange(time) : undefined;
          openCalendarView(
            {
              eventId: content.eventId,
              occurrenceKey: content.occurrenceKey,
              range,
            },
            {
              manager: lm,
              handle: sourceHandle,
              openInNewSplit: newSplit,
              ...(onApplied ? { onApplied } : {}),
            }
          );
        };
      })
      .with('calendar_event_join_request', () => {
        const meta = notification.notification_metadata;
        if (meta.tag !== 'calendar_event_join_request') return null;

        // The request is answered from the shared event's details.
        return async (lm: SplitManager, newSplit: boolean = false) => {
          openCalendarView(
            { eventId: meta.content.eventId },
            {
              manager: lm,
              handle: sourceHandle,
              openInNewSplit: newSplit,
              ...(onApplied ? { onApplied } : {}),
            }
          );
        };
      })
      .with('password_access_requested', () => {
        const meta = notification.notification_metadata;
        if (meta.tag !== 'password_access_requested') return null;
        // The request is answered in the item's pane in Passwords.
        return async (lm: SplitManager, newSplit: boolean = false) => {
          if (!isFeatureEnabled(enablePasswords)) {
            onApplied?.();
            return;
          }
          const content: SplitContent = {
            type: 'component',
            id: 'passwords',
            params: {
              teamId: meta.content.teamId,
              itemId: meta.content.itemId,
              requestId: meta.content.requestId,
            },
            entryMetadata: {
              route: paneRoute({ id: 'view-passwords', params: {} }),
            },
          };
          const result = openContentWithResult(lm, content, {
            newSplit,
            sourceHandle,
            onApplied,
          });
          // Reuse only activates the open vault; hand it this item's params.
          if (result?.status === 'reused')
            result.split?.replace({
              next: content,
              mergeHistory: true,
              referredFrom: null,
            });
        };
      })
      .with('crm_discussion', () => {
        const meta = notification.notification_metadata;
        if (meta.tag !== 'crm_discussion') return null;
        const type =
          notification.entity_type === 'crm_contact' ? 'contact' : 'company';
        return async (lm: SplitManager, newSplit: boolean = false) =>
          openCrmRecord(
            lm,
            { type, id: notification.entity_id },
            meta.content.messageId,
            { newSplit, sourceHandle, onApplied }
          );
      })
      .with('team_member_joined', () => {
        const teamId = joinedTeamId(notification);
        if (!teamId) return null;
        return async (lm: SplitManager, newSplit = false) =>
          openTeamMembersSettings(
            lm,
            { newSplit, sourceHandle, onApplied },
            teamId
          );
      })
      .with('inbox_reauth_required', () => null)
      // Opens where the recipient reviews their CRM email sharing rules.
      .with('crm_email_sharing_changed', () => {
        return async (lm: SplitManager, newSplit: boolean = false) => {
          const content: SplitContent = {
            type: 'component',
            id: 'settings',
            entryMetadata: {
              route: paneRoute({ id: 'settings', params: { tab: 'crm' } }),
            },
          };
          const result = openContentWithResult(lm, content, {
            newSplit,
            sourceHandle,
            onApplied,
          });
          // Reuse only activates open Settings; move it to the CRM tab.
          if (result?.status === 'reused')
            result.split?.replace({
              next: content,
              mergeHistory: true,
              referredFrom: null,
            });
        };
      })
      .with('routine_run_finished', () => {
        return async (lm: SplitManager, newSplit: boolean = false) =>
          openContent(lm, routineContent(notification.entity_id), {
            newSplit,
            sourceHandle,
            onApplied,
          });
      })
      // Signing in again happens on the computer's row in Settings → Runtimes.
      .with(
        'agent_sign_in_expiry',
        () =>
          async (lm: SplitManager, newSplit: boolean = false) =>
            openContent(
              lm,
              {
                type: 'component',
                id: 'settings',
                entryMetadata: {
                  route: paneRoute({
                    id: 'settings',
                    params: { tab: 'runtimes' },
                  }),
                },
              },
              { newSplit, sourceHandle, onApplied }
            )
      )
      // Reviewing and revoking access happens in Settings → Account Managers.
      .with(
        'account_manager_notice',
        () =>
          async (lm: SplitManager, newSplit: boolean = false) =>
            openContent(
              lm,
              {
                type: 'component',
                id: 'settings',
                entryMetadata: {
                  route: paneRoute({
                    id: 'settings',
                    params: { tab: 'account-managers' },
                  }),
                },
              },
              { newSplit, sourceHandle, onApplied }
            )
      )
      // Back into the computer's guided setup, at Bring your AI: a ready
      // computer continues there, a failed one offers Retry setup. An agent
      // teammate's computer has no setup of its own: a ready agent opens its
      // DM, and a failed one its row in Members, which offers Retry.
      .with('computer_setup', () => {
        const meta = notification.notification_metadata;
        if (meta.tag !== 'computer_setup') return null;
        const computerId = meta.content.computerId;
        const agent = meta.content.agent;
        if (agent) {
          const ready = meta.content.outcome.kind === 'ready';
          return async (lm: SplitManager, newSplit = false) => {
            // With agent teammates off, the agent's DM status and its row in
            // Members are hidden: open the computer like any other.
            if (!isFeatureEnabled(enableAgentTeammates)) {
              requestComputerSetup(computerId);
              openRuntimesSettings(lm, { newSplit, sourceHandle, onApplied });
              return;
            }
            if (!ready) {
              openTeamMembersSettings(lm, {
                newSplit,
                sourceHandle,
                onApplied,
              });
              return;
            }
            // Loaded on demand, with the channel queries it needs.
            const { openTeamAgentDirectMessage } = await import(
              '@core/util/open-team-agent-direct-message'
            );
            await openTeamAgentDirectMessage(agent.userId, (content) =>
              openContent(lm, content, { newSplit, sourceHandle, onApplied })
            );
          };
        }
        return async (lm: SplitManager, newSplit = false) => {
          requestComputerSetup(computerId);
          openRuntimesSettings(lm, { newSplit, sourceHandle, onApplied });
        };
      })
      .with('ping', () => openPingLink(notification, sourceHandle, onApplied))
      // Its machine has no page of its own; Settings → Runtimes points it out.
      .with('runtime_access_removed', () => {
        const harnessId = notification.entity_id;
        return async (lm: SplitManager, newSplit = false) => {
          requestRuntimeShare(harnessId, false);
          openRuntimesSettings(lm, { newSplit, sourceHandle, onApplied });
        };
      })
      .exhaustive(() => null)
  );
}

/** Settings → Runtimes, where a runtime's sharing and access live. */
export function openRuntimesSettings(
  layoutManager: SplitManager,
  options: OpenOptions
) {
  openContent(
    layoutManager,
    {
      type: 'component',
      id: 'settings',
      entryMetadata: {
        route: paneRoute({ id: 'settings', params: { tab: 'harness' } }),
      },
    },
    options
  );
}

/** Settings → Members for the specified team, or for the viewer's current team. */
export function openTeamMembersSettings(
  layoutManager: SplitManager,
  options: OpenOptions,
  teamId?: string
) {
  const content: SplitContent = {
    type: 'component',
    id: 'settings',
    entryMetadata: {
      route: paneRoute({
        id: 'settings',
        params: { tab: 'team-members', teamId },
      }),
    },
  };
  const result = openContentWithResult(layoutManager, content, options);
  if (result?.status === 'reused')
    result.split?.replace({
      next: content,
      mergeHistory: true,
      referredFrom: null,
    });
}

/**
 * Where a notification was opened from: the app's own lists, a browser
 * notification, or a native (iOS, Android, macOS) notification.
 */
export type NotificationOpenSource = 'in_app' | 'browser_push' | 'native_push';

/**
 * Opens the notification given the layout manager.
 * Some notifications are not supported and will return an error.
 */
export function openNotification(
  notification: UnifiedNotification,
  layoutManager: SplitManager,
  newSplit: boolean = false,
  entity?: NotificationEntityOverride,
  /**
   * The split this navigation originates from (e.g. the list whose row was
   * clicked).
   */
  sourceHandle?: SplitHandle,
  options: {
    onApplied?: VoidFunction;
    source?: NotificationOpenSource;
    forceInApp?: boolean;
  } = {}
): ResultAsync<void, NotSupportedError> {
  const reportOpened = () =>
    analytics.track('notification_opened', {
      source: options.source ?? 'in_app',
      notificationType: notification.notification_metadata.tag,
      entityType: notification.entity_type,
    });
  // A native tap on a cold start is retried until the layout applies it, so
  // it counts once, when it applies.
  const reportOnApplied =
    options.source === 'native_push' ? options.onApplied : undefined;
  const handler = getSupportedHandler(
    notification,
    entity,
    sourceHandle,
    reportOnApplied
      ? () => {
          reportOpened();
          reportOnApplied();
        }
      : options.onApplied,
    options.forceInApp
  );
  if (!handler) {
    return errAsync({
      tag: 'NotSupportedError',
      notificationType: notification.notification_metadata.tag,
    });
  }
  if (!reportOnApplied) reportOpened();
  return ResultAsync.fromSafePromise(handler(layoutManager, newSplit));
}

export function openSingleStackNotification(
  notifications: UnifiedNotification[],
  layoutManager: SplitManager,
  newSplit: boolean = false,
  sourceHandle?: SplitHandle
): boolean {
  const stacks = stackNotifications(notifications);
  if (stacks.length !== 1) return false;
  const mostRecent = getMostRecentNotification(stacks[0]!);
  openNotification(
    mostRecent,
    layoutManager,
    newSplit,
    undefined,
    sourceHandle
  );
  return true;
}

/** Opens a notification a native notification tap named by id. */
export function openNotificationFromId(
  notificationId: string,
  layoutManager: SplitManager,
  notificationSource: Pick<NotificationSource, 'notifications'>,
  options: {
    canOpen?: () => boolean;
    onApplied?: VoidFunction;
    target?: PushNotificationNavigation;
  } = {}
): ResultAsync<void, OpenNotificationFromIdError> {
  if (options.target) {
    if (options.canOpen && !options.canOpen()) {
      return errAsync({ tag: 'NavigationDeferredError', notificationId });
    }
    const { channelId, messageId, threadId } = options.target;
    fireAndForget(
      prefetchChannelTarget(channelId, {
        messageId,
        threadId: threadId ?? messageId,
      }),
      'notification-navigation'
    );
    return ResultAsync.fromPromise(
      navigateToChannelMessage(
        layoutManager.getOrchestrator(),
        channelId,
        messageId,
        threadId ?? messageId,
        { splitManager: layoutManager, onApplied: options.onApplied }
      ),
      (cause): NavigationFailedError => ({
        tag: 'NavigationFailedError',
        cause,
      })
    );
  }
  const openIfReady = (notification: UnifiedNotification) => {
    if (options.canOpen && !options.canOpen()) {
      return errAsync({
        tag: 'NavigationDeferredError' as const,
        notificationId,
      });
    }
    // Preserve the in-app caller contract while giving native navigation one
    // error result for both rejected handlers and unsupported destinations.
    return ResultAsync.fromPromise(
      openNotification(
        notification,
        layoutManager,
        false,
        undefined,
        undefined,
        { onApplied: options.onApplied, source: 'native_push' }
      ),
      (cause): NavigationFailedError => ({
        tag: 'NavigationFailedError',
        cause,
      })
    ).andThen((result) => result);
  };

  // Check notification source first
  const cached = notificationSource
    .notifications()
    .find((n) => n.id === notificationId);
  if (cached) {
    return openIfReady(cached);
  }

  // Fetch if not in notification source
  return ResultAsync.fromPromise(
    getNotificationById(notificationId),
    (cause): NavigationFailedError => ({ tag: 'NavigationFailedError', cause })
  ).andThen((unified) => {
    if (!unified) {
      const err: NotFoundError = { tag: 'NotFoundError', notificationId };
      return errAsync(err);
    }
    return openIfReady(unified);
  });
}
