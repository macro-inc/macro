import { ChannelMessageCardsProvider } from '@app/features/agent-cards/views/channel-message-cards';
import {
  AgentConversationContextBoundary,
  AgentConversationMessageStatus,
} from '@app/features/agent-conversations/agent-conversation-message';
import { AgentConversationsProvider } from '@app/features/agent-conversations/agent-conversations-provider';
import { AgentDmComposer } from '@app/features/agent-dms/agent-dm-composer';
import {
  ChannelNotificationList,
  createChannelNotificationGutter,
} from '@app/features/channel-notification-stacks/channel-notification-gutter';
import { openChatWithInput } from '@app/features/chat/ChatWithAgentButton';
import { searchChannelOperator } from '@app/features/next-soup/core/search-operator-filters';
import { createGlobalSearchOpener } from '@app/features/next-soup/open-search';
import { getViewPreset } from '@app/features/next-soup/sidebar/soup-filter-presets';
import { useTeamAgentDm } from '@app/features/settings/views/team-agent-dm-status';
import { taskSourceComposerContext } from '@app/features/task-composer/source-context';
import { useConversationName } from '@app/features/teammate-sidebar/primitives/conversation-name';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { beginInteraction, useFlow, usePending } from '@app/observability/flow';
import { startUiOperation } from '@app/observability/ui-operation';
import { createActivityTracker } from '@channel/activity-tracker';
import { CallChatEmptyState } from '@channel/Call/chat/components/CallChatEmptyState';
import { useStartChannelCall } from '@channel/Call/use-start-channel-call';
import { groupChatName, isNamedForPeople } from '@channel/group-chat-name';
import {
  ChannelInput,
  type ChannelInputProps,
} from '@channel/Input/ChannelInput';
import { buildPostMessageSendPayload } from '@channel/Input/message-payload';
import {
  makeAttachmentTrackerPersistenceKey,
  makeInputValuePersistenceKey,
} from '@channel/Input/utils/persistence';
import {
  type MessageData,
  SearchHighlightTermsProvider,
} from '@channel/Message';
import { MaybeMessageActionDrawerManager } from '@channel/Mobile/MessageActionDrawerManager';
import { useMessageBotMentionUsers } from '@channel/use-channel-bot-mention-users';
import { useChannelParticipants } from '@channel/use-channel-participants';
import { channelMentionPeople } from '@channel/use-message-participants';
import { FloatRegionOrInline } from '@components/app/mobile/float-regions/FloatRegion';
import { FloatRegions } from '@components/app/mobile/float-regions/float-region-state';
import { SwipableRowProvider } from '@components/app/mobile/SwipableRow';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import {
  EntityLoadGate,
  toEntityLoadError,
} from '@core/component/EntityLoadGate';
import { FindBar } from '@core/component/FindBar';
import {
  FindBarMatchCount,
  FindBarSearchButton,
  FindBarStepKeys,
} from '@core/component/FindBarLive';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { toast } from '@core/component/Toast/Toast';
import { ENABLE_CALLS, findInViewChannels } from '@core/constant/featureFlags';
import {
  knownLastView,
  useChannel,
  useChannelDirectory,
  useChannelLastViewed,
  useChannelType,
} from '@core/context/channels';
import { useUserId } from '@core/context/user';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { DateValue } from '@core/util/date';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  extractUserMentions,
  trimEdgeUserMentions,
} from '@core/util/taskExtraction';
import {
  buildMentionMarkdownString,
  markdownToPlainText,
} from '@macro-inc/lexical-core';
import { Telemetry } from '@macro-inc/observability';
import { MessageNotificationIndexContext } from '@notifications/components/MarkMessageNotifications';
import { recordChannelViewWhenIdle } from '@queries/channel/activity';
import { queryClient } from '@queries/client';
import { queryReadyGate } from '@queries/gate';
import {
  newMessageId,
  useDeleteMessageMutation,
  usePatchMessageMutation,
  useSendMessageMutation,
} from '@queries/messages/mutations';
import {
  useAddReactionMutation,
  useRemoveReactionMutation,
} from '@queries/messages/reactions';
import { threadRepliesQueryOptions } from '@queries/messages/thread-replies';
import {
  createMessageIndex,
  getMessageTimelineQueryKey,
  isMissingMessageError,
  type MessageTimelineData,
  useMessageTimelineQuery,
} from '@queries/messages/timeline';
import { timelineEntryKey } from '@queries/messages/timeline-entries';
import { usePostTypingUpdateMutation } from '@queries/messages/typing';
import { ChannelTypeEnum } from '@service-storage/client';
import { Skeleton } from '@ui';
import { tourTarget } from '@ui/components/Tour';
import { cn } from '@ui/utils/classname';
import {
  createEffect,
  createMemo,
  createSignal,
  Match,
  on,
  onCleanup,
  onMount,
  type ParentProps,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { CallRootLine } from '../Call/discussion/CallRootLine';
import { OutsideMessagesPopup } from '../Call/discussion/OutsideMessagesPopup';
import { outsideMessages } from '../Call/discussion/outside-messages';
import { ChannelAccessDenied } from '../ChannelAccessDenied';
import { directMessageComposerName } from '../core/composer-name';
import {
  createInputAttachmentTracker,
  type InputHandle,
  type InputSnapshot,
} from '../Input';
import { ChannelInputContainer } from '../Input/ChannelInputContainer';
import { hasStoredDraft } from '../Input/stored-draft';
import { hasSendableInputContent } from '../Input/utils/sendable-content';
import {
  decodeSystemActivityRow,
  mergesSystemActivity,
} from '../queries/system-activity';
import { SystemActivity } from '../SystemActivity';
import { ChannelThread } from '../Thread';
import { ThreadRow } from '../Thread/ThreadRow';
import { ThreadTypingIndicator } from '../Thread/ThreadTypingIndicator';
import { buildReplyTargetValue } from '../Thread/utils/message-actions';
import { CHANNEL_TOUR } from '../tour';
import { isUnifiedInputMode } from '../unified-input-mode';
import { ActiveCallMessage } from './ActiveCallMessage';
import { ChannelDropZone } from './ChannelDropZone';
import { ChannelLoading } from './ChannelLoading';
import { ChannelFindField } from './channel-find-field';
import { createChannelDragState } from './create-channel-drag-state';
import { createChannelFindBar } from './create-channel-find-bar';
import { createChannelHotkeys } from './create-channel-hotkeys';
import { createChannelKeyboardHandler } from './create-channel-keyboard-handler';
import { createChannelLiveFind } from './create-channel-live-find';
import { createChannelMessageActions } from './create-channel-message-actions';
import { createChannelUnreadNavigation } from './create-channel-unread-navigation';
import { createDeleteMessageConfirmation } from './create-delete-message-confirmation';
import { createMessageEditor } from './create-message-editor';
import { createMessageSelection } from './create-message-selection';
import {
  clearStaleRestoredChannelData,
  createTargetMessageController,
  prepareUntargetedChannelWindow,
  type TargetMessageController,
} from './create-target-message-controller';
import { DirectMessageEmptyState } from './DirectMessageEmptyState';
import { buildChannelMessageListMeta } from './message-list-meta';
import { replyTargetStorage } from './reply-target-storage';
import { ScrollToBottomOverlay } from './ScrollToBottomOverlay';
import {
  ThreadList,
  type ThreadListNavigation,
  type ThreadListScrollSnapshot,
  type ThreadListScrollState,
} from './ThreadList';
import {
  createThreadManager,
  type ThreadManagerSnapshot,
} from './thread-manager';
import { createThreadPaginator } from './thread-paginator';
import { UnifiedEditInput } from './UnifiedEditInput';
import { UnifiedReplyInput } from './UnifiedReplyInput';
import {
  BELOW_PILL_RESERVE_PX,
  UnreadNotificationsOverlay,
} from './UnreadNotificationsOverlay';
import {
  createUnifiedInputManager,
  type UnifiedReplyTargetSnapshot,
} from './unified-input-manager';
import type { UnreadThread } from './unread-thread-navigation';

export type ChannelProps = {
  channelId: string;
  targetMessageId?: string | undefined;
  targetMessageReplyId?: string | undefined;
  lastViewedAt?: DateValue | null;
  initialMessagesStateSnapshot?: MessageTimelineStateSnapshot;
  onHandleReady?: (handle: ChannelHandle) => void;
  /** Whether to auto-focus the channel input on mount. Defaults to `!isTouchDevice()`. */
  autofocus?: boolean;
  /**
   * Esc on the message list, where the composer's Esc lands, hands focus back
   * to the host's list (the one this conversation was opened from). Returns
   * whether it did; without a list, Esc reaches the split as before.
   */
  onEscapeToList?: () => boolean;
  /** Shows the channel inside a call, opened on that call's thread. */
  callPanel?: {
    /** The root of the call's thread. */
    rootId: string;
    onViewChannel: () => void;
    onOutsideCountChange?: (count: number) => void;
  };
};

export type MessageTimelineStateSnapshot = {
  scroll?: ThreadListScrollSnapshot;
  threads?: ThreadManagerSnapshot;
  /** The unified input's reply binding, persisted by ids only. */
  replyTarget?: UnifiedReplyTargetSnapshot;
};

export type ChannelHandle = {
  goToMessage: TargetMessageController['goToMessage'];
  goToLatest: (behavior?: ScrollBehavior) => void;
  getMessagesStateSnapshot: () => MessageTimelineStateSnapshot | undefined;
  focusInput: () => void;
  openFind: () => void;
};

/** A composer that stays where it is, for a surface with no floating chrome. */
function InPlaceRegion(props: ParentProps) {
  return <>{props.children}</>;
}

/** Where a channel's reply binding is kept. A call's panel keeps its binding to the call's thread instead. */
function channelReplyTargetStorage(
  channelId: string,
  inCallPanel: boolean,
  hasReplyDraft: (threadId: string) => boolean
) {
  if (inCallPanel) return undefined;
  return replyTargetStorage(channelId, hasReplyDraft);
}

/** How long a match find scrolled to is kept in view as rows settle. */
const KEEP_MATCH_IN_VIEW_MS = 1500;
/** How much of that match must show for it to count as in view. */
const KEEP_VISIBLE_PX = 24;
/** Frames a scroll to an unrendered match waits for its row to render. */
const SHOW_MESSAGE_FRAMES = 6;

export function Channel(props: ChannelProps) {
  // Read once: a channel doesn't change between being a panel and not.
  const callPanel = props.callPanel;
  // The panel has one composer however wide it is, always bound to a thread.
  const usesUnifiedInput = () => !!callPanel || isUnifiedInputMode();
  const userId = useUserId();
  const splitPanel = useSplitPanel();
  const channelCall = useStartChannelCall(() => props.channelId);

  // Full-frame mobile/tablet: the thread list spans the whole screen and messages
  // scroll behind the floating header islands (top) and the floating
  // input + dock (bottom). contentOffsetTop already includes the safe area.
  const threadListScrollInsets = () =>
    isTouchDevice()
      ? {
          start: splitPanel?.contentOffsetTop() ?? 0,
          // '4' here is a magic offset so that the ThreadRail correctly hits the the curved edge of the floating input. Not idea, but low impact and it works.
          end: FloatRegions.hostHeight() - 4,
        }
      : { start: 0, end: 0 };

  const sendMessageMutation = useSendMessageMutation();
  const patchMessageMutation = usePatchMessageMutation();
  const deleteMessageMutation = useDeleteMessageMutation();
  const typingMutation = usePostTypingUpdateMutation();
  const addReactionMutation = useAddReactionMutation();
  const removeReactionMutation = useRemoveReactionMutation();

  const [threadListNavigation, setThreadListNavigation] =
    createSignal<ThreadListNavigation>();
  const [threadListScrollState, setThreadListScrollState] =
    createSignal<ThreadListScrollState>();
  // Hosts the swipe-to-reply gesture listeners (mobile).
  const [threadListContainerEl, setThreadListContainerEl] =
    createSignal<HTMLElement>();

  // Without a target, a restored position (Back to where the reader left)
  // opens on the row it was taken at: the cached window if it still holds
  // that row, else a window loaded around it. Anything else opens at latest,
  // after clearing data left from an earlier load-around session.
  const restoredScroll = props.initialMessagesStateSnapshot?.scroll;
  const restoreAnchorId =
    restoredScroll?.isNearBottom === false
      ? restoredScroll.anchor?.key
      : undefined;
  const restoreAroundMessageId = props.targetMessageId
    ? undefined
    : prepareUntargetedChannelWindow(props.channelId, restoreAnchorId);
  const openPosition = () => {
    if (props.targetMessageId) return 'target';
    if (restoreAroundMessageId) return 'restore_around';
    if (restoreAnchorId) return 'restore';
    return 'latest';
  };
  useFlow().span.setAttr('channel.open_position', openPosition());
  const [restoreLost, setRestoreLost] = createSignal(false);

  const targetMessageController = createTargetMessageController({
    channelId: () => props.channelId,
    initialTargetMessageId: props.targetMessageId,
    initialTargetMessageReplyId: props.targetMessageReplyId,
    restoreAroundMessageId,
    // changing the array reference is required to trigger the scroll effect
    messageKeys: () => [...messageIndex.keys],
    isReady: () => !!threadListNavigation(),
  });

  const messagesTarget = tourTarget(CHANNEL_TOUR.messages);
  const composerTarget = tourTarget(CHANNEL_TOUR.composer);
  const [channelInputSnapshot, setChannelInputSnapshot] =
    createSignal<InputSnapshot>();
  const [channelInputHandle, setChannelInputHandle] =
    createSignal<InputHandle>();

  const messagesQuery = useMessageTimelineQuery(
    () => ({ type: 'channel', id: (() => props.channelId)() }),
    targetMessageController.loadAroundMessageId
  );
  usePending('channel.messages', () => messagesQuery.isLoading);
  const isTargetMessageMissing = () =>
    targetMessageController.loadAroundMessageId() !== undefined &&
    isMissingMessageError(messagesQuery.error);
  const messagesLoadResult = {
    data: () => messagesQuery.data,
    // Pagination and background-refresh errors should not replace content that
    // has already loaded. Only initial-loading errors belong to the gate.
    error: () =>
      messagesQuery.isLoadingError && !isTargetMessageMissing()
        ? toEntityLoadError(messagesQuery.error)
        : undefined,
    // Keep the loading view mounted while the missing-target handler switches
    // the query back to the latest page.
    isPending: () => messagesQuery.isPending || isTargetMessageMissing(),
  };

  createEffect(
    on(
      [targetMessageController.loadAroundMessageId, () => messagesQuery.error],
      ([loadAroundMessageId, error]) => {
        if (!loadAroundMessageId || !isMissingMessageError(error)) return;

        // A restored row that was deleted quietly opens at latest instead:
        // its saved offset means nothing in the latest window.
        if (loadAroundMessageId === restoreAroundMessageId) {
          setRestoreLost(true);
        } else {
          toast.alert('Message no longer available', {
            subtext: 'Showing the latest messages instead.',
          });
        }
        clearStaleRestoredChannelData(props.channelId);
        targetMessageController.reset();
      }
    )
  );

  // The index reads immediately, before EntityLoadGate's boundary exists.
  const messageIndex = createMessageIndex(
    () =>
      queryReadyGate(messagesQuery)
        ? (messagesQuery.data as MessageTimelineData)
        : undefined,
    mergesSystemActivity
  );

  const messageById = () => messageIndex.byId;
  // Loaded messages, oldest first; activity rows are not unread targets.
  const messages = createMemo(() => [...messageIndex.byId.values()]);
  const unread = createChannelUnreadNavigation({
    channelId: props.channelId,
    messages,
    activities: () => messageIndex.activityByKey,
    scrollState: threadListScrollState,
    container: threadListContainerEl,
    insets: threadListScrollInsets,
    hasNewer: () => messagesQuery.hasPreviousPage,
    onDestinationsChanged: () => threadListNavigation()?.requestLayoutUpdate(),
  });
  // While the unread pill points down it sits over the list's end: the list
  // keeps that room free, so the pill never covers the last lines. The chip is
  // a new object on every scroll state the list publishes: read only its
  // direction, or each publish changes the insets and the list publishes again.
  const unreadChipDirection = createMemo(() => unread.chip()?.direction);
  const threadListInsets = () => {
    const base = threadListScrollInsets();
    const pillBelow =
      !callPanel && !find().isOpen() && unreadChipDirection() === 'below';
    return pillBelow
      ? { ...base, end: base.end + BELOW_PILL_RESERVE_PX }
      : base;
  };
  // Desktop only: the gutter it fills is beside a wide pane, and its controls
  // appear on hover. Its reads wait until the channel's rows are on screen.
  const notificationGutter = createChannelNotificationGutter({
    channelId: props.channelId,
    ready: () =>
      !callPanel && !isTouchDevice() && threadListNavigation() !== undefined,
    pane: threadListContainerEl,
    goToMessage: (threadId, replyId) => goToMessage(threadId, replyId),
  });
  const participants = useChannelParticipants(() => props.channelId);
  const channelBotMentionUsers = useMessageBotMentionUsers(() => ({
    type: 'channel',
    id: props.channelId,
  }));

  const channel = useChannel(props.channelId);
  const teamAgentDm = useTeamAgentDm(() => props.channelId);
  const directory = useChannelDirectory();
  const lastViewed = useChannelLastViewed(props.channelId);

  // One view on entry, after the first page and away from the open's own
  // requests, and one on leaving. The entry view also waits for the view
  // before it, so what's new is marked from that one. The channel remounts per
  // id, so cleanup covers every way out of it.
  let entryViewRecorded = false;
  createEffect(
    on(
      () => queryReadyGate(messagesQuery) && lastViewed().status !== 'pending',
      (loaded) => {
        // The panel hides what's new in the channel, so it hasn't been seen.
        if (callPanel || !loaded || entryViewRecorded) return;
        entryViewRecorded = true;
        recordChannelViewWhenIdle(props.channelId, directory);
      }
    )
  );
  onCleanup(() => {
    if (!callPanel) recordChannelViewWhenIdle(props.channelId, directory);
  });

  // Rows newer than the call are the channel's, not the call's.
  const rowKeys = createMemo(() => {
    if (!callPanel) return messageIndex.entryKeys;
    const root = messageIndex.entryKeys.indexOf(callPanel.rootId);
    return root < 0 ? [] : messageIndex.entryKeys.slice(0, root + 1);
  });

  // A long-running call's row can be further back than the newest page.
  createEffect(
    on(
      () =>
        !!callPanel &&
        !messageById().has(callPanel.rootId) &&
        messagesQuery.hasNextPage &&
        !messagesQuery.isFetchingNextPage,
      (shouldLoadOlder) => {
        if (shouldLoadOlder) {
          fireAndForget(messagesQuery.fetchNextPage(), 'channel-call');
        }
      }
    )
  );

  const [outsideSince, setOutsideSince] = createSignal(
    new Date().toISOString()
  );
  const outside = createMemo(() =>
    callPanel
      ? outsideMessages(messageIndex.entries, {
          since: outsideSince(),
          currentUserId: userId(),
        })
      : []
  );
  createEffect(
    on(
      () => outside().length,
      (count) => callPanel?.onOutsideCountChange?.(count)
    )
  );
  const viewChannelFromPanel = () => {
    if (!callPanel) return;

    beginInteraction('call.panel.view_channel', {
      attributes: {
        'channel.id': props.channelId,
        'call.id': callPanel.rootId,
        'call.panel.outside_count': outside().length,
      },
      closeOnJoin: true,
    });
    setOutsideSince(new Date().toISOString());
    callPanel.onViewChannel();
  };

  // A reply's draft is stored by thread, under the same key in both input
  // modes; an open reply comes back with it when the channel opens again.
  const hasReplyDraft = (threadId: string) =>
    hasStoredDraft({ channelId: `channel:${props.channelId}`, threadId });

  const unifiedInput = createUnifiedInputManager({
    initialReplyTarget: props.initialMessagesStateSnapshot?.replyTarget,
    storage: channelReplyTargetStorage(
      props.channelId,
      !!callPanel,
      hasReplyDraft
    ),
    defaultThreadId: callPanel?.rootId,
    // Clear any highlight left by tapping the reply flag's navigate action.
    onReplyThreadReleased: (threadId) => releaseSelectionAndTarget(threadId),
  });

  const isDefaultCallThread = () => {
    const target = unifiedInput.replyTarget();
    return (
      !!callPanel &&
      target?.threadId === callPanel.rootId &&
      !target.replyId &&
      !target.message
    );
  };

  const threadManager = createThreadManager(
    props.initialMessagesStateSnapshot?.threads,
    {
      hasReplyDraft: (threadId) =>
        !usesUnifiedInput() && hasReplyDraft(threadId),
    }
  );
  if (callPanel) {
    threadManager.getOrCreateThreadState(callPanel.rootId).setIsExpanded(true);
  }

  const prepareTargetReply = (threadId: string) => {
    // Expand before the virtualized row mounts so navigation never presents a
    // collapsed parent and then grows it in the viewport.
    threadManager.getOrCreateThreadState(threadId).setIsExpanded(true);
    // Reply data and the load-around message window can load in parallel. The
    // mounted query reuses this request and remains the owner of render state.
    queryClient.prefetchQuery(
      threadRepliesQueryOptions(
        { type: 'channel', id: props.channelId },
        threadId
      )
    );
  };

  if (props.targetMessageId && props.targetMessageReplyId) {
    prepareTargetReply(props.targetMessageId);
  }

  const threadPaginator = createThreadPaginator(messagesQuery);
  const messageEditor = createMessageEditor({
    parent: () => ({ type: 'channel', id: (() => props.channelId)() }),

    patchMessage: patchMessageMutation.mutate,
    onEditEnded: (message) => {
      // Clear any highlight left by tapping the edit flag's navigate action
      // (which selects and nav-targets the edited message's thread).
      if (usesUnifiedInput()) {
        releaseSelectionAndTarget(message.thread_id ?? message.id);
      }
    },
  });

  const activityTracker = createActivityTracker({
    lastViewedAt: () => knownLastView(lastViewed()),
    userId,
  });

  const listMetaByKey = createMemo(() =>
    buildChannelMessageListMeta(
      messageIndex.entries,
      activityTracker.isNewMessage,
      // Once there are no older pages left to fetch, the oldest loaded message
      // (index 0) is the true first message in the channel.
      !messagesQuery.hasNextPage,
      // Only an inline composer extends the rail before a reply exists.
      (message) =>
        !usesUnifiedInput() &&
        threadManager.getOrCreateThreadState(message.id).isReplying()
    )
  );

  const attachmentTracker = createInputAttachmentTracker({
    persistenceKey: makeAttachmentTrackerPersistenceKey({
      channelId: props.channelId,
    }),
  });

  const dragState = createChannelDragState({
    channelId: props.channelId,
  });

  const channelName = useConversationName(props.channelId);
  const channelType = useChannelType(props.channelId);
  const { popoverSplit } = useSplitLayout();

  // Placeholder name: channels render as "#name", a group chat named for its
  // people by the shortened list, and a 1:1 DM as `directMessageComposerName`
  // says (a person by their first name, an agent teammate by its whole name).
  const inputPlaceholderName = () => {
    const name = channelName();
    if (!name) return undefined;
    if (channel()?.agentDm) return name;
    if (channelType() === ChannelTypeEnum.Private && isNamedForPeople(name)) {
      return groupChatName(name);
    }
    if (channelType() !== ChannelTypeEnum.DirectMessage) return `#${name}`;
    return directMessageComposerName(name, {
      agent: teamAgentDm.agentUserId() !== undefined,
    });
  };

  const inputPlaceholder = () => {
    const name = inputPlaceholderName();
    if (channel()?.agentDm) return `Message ${name ?? 'agent'}`;
    return name ? `Type @ to share with ${name}` : 'Type @ to share';
  };

  const buildChannelMessageMention = (message: {
    id: string;
    thread_id?: string | null;
  }) =>
    buildMentionMarkdownString({
      type: 'document',
      documentId: props.channelId,
      documentName: channelName() ?? '',
      blockName: 'channel',
      blockParams: {
        channel_message_id: message.id,
        ...(message.thread_id && { channel_thread_id: message.thread_id }),
      },
    });

  const openReplyInput = (message: MessageData) => {
    const threadId = message.thread_id ?? message.id;
    const state = threadManager.getOrCreateThreadState(threadId);
    if (usesUnifiedInput()) {
      unifiedInput.bindReply(message);
      state.setIsExpanded(true);
    } else {
      state.setIsReplying(true);
    }
    state.replyInputFocusRequest.request();
    return state;
  };

  const openReplyTargetInput = (
    message: MessageData,
    selectedText?: string,
    renderedText?: string
  ) => {
    const threadId = message.thread_id ?? message.id;
    const state = threadManager.getOrCreateThreadState(threadId);
    // An open reply box holds a draft it restored from storage without
    // reporting it, so ask the box first; the quote goes above that draft.
    const beforeSnapshot =
      state.replyInputHandle?.()?.snapshot() ?? state.replyInputState();
    const nextSnapshot: InputSnapshot = {
      value: buildReplyTargetValue({
        channelId: props.channelId,
        message,
        selectedText,
        renderedText,
        existingValue: beforeSnapshot?.value,
      }),
      mentions: beforeSnapshot?.mentions ?? [],
      attachments: beforeSnapshot?.attachments ?? [],
    };

    state.setReplyInputState(nextSnapshot);
    if (usesUnifiedInput()) {
      unifiedInput.bindReply(message);
      state.setIsExpanded(true);
    } else {
      state.setIsReplying(true);
    }
    requestAnimationFrame(() => {
      state.replyInputHandle?.()?.restoreSnapshot(nextSnapshot, {
        focus: false,
        cursor: 'trailing-paragraph',
      });
      state.replyInputFocusRequest.request();
    });
  };

  const deleteConfirmation = createDeleteMessageConfirmation(
    deleteMessageMutation.mutate
  );

  const getMessageActions = createChannelMessageActions({
    parent: () => ({ type: 'channel', id: (() => props.channelId)() }),
    userId,
    deleteMessage: deleteConfirmation.requestDelete,
    addReaction: addReactionMutation.mutate,
    removeReaction: removeReactionMutation.mutate,
    onReply: (ctx) => {
      if (ctx.message.thread_id) {
        openReplyTargetInput(ctx.message, ctx.selectedText, ctx.renderedText);
        return;
      }
      openReplyInput(ctx.message);
    },
    onEdit: ({ message }) => {
      messageEditor.start(message);
    },
    onCreateTask: (ctx) => {
      const trimmedMarkdown = trimEdgeUserMentions(ctx.message.content);
      const plainText = markdownToPlainText(trimmedMarkdown).trim();
      const title =
        plainText.length > 70 ? `${plainText.slice(0, 70)}...` : plainText;
      const mentionedUserIds = extractUserMentions(ctx.message.content);
      popoverSplit({
        type: 'component',
        id: 'task-compose',
        params: {
          composerContext: taskSourceComposerContext({
            entity_type: 'CHANNEL',
            entity_id: props.channelId,
            specific_message_id: ctx.message.id,
          }),
          initialTitle: title,
          initialContent: buildChannelMessageMention(ctx.message),
          initialAssigneeIds:
            mentionedUserIds.length > 0 ? mentionedUserIds : undefined,
        },
      });
    },
    onChat: (ctx) => {
      openChatWithInput(`${buildChannelMessageMention(ctx.message)}\n\n`).catch(
        (error) => Telemetry.error(error, { surface: 'channel' })
      );
    },
  });

  const selection = createMessageSelection({
    keys: () => messageIndex.keys,
  });

  const selectMessage = (messageId: string) => {
    selection.select(messageId);
  };

  const clearSelection = () => {
    selection.clear();
  };

  /** Releases the match find is keeping in view, when it keeps one. */
  let releaseKept: (() => void) | undefined;
  const goToMessage: ChannelHandle['goToMessage'] = (messageId, replyId) => {
    releaseKept?.();
    cancelLatestNavigation();
    if (replyId) {
      clearSelection();
      prepareTargetReply(messageId);
    } else {
      selectMessage(messageId);
    }
    targetMessageController.goToMessage(messageId, replyId);
  };

  const goToUnread = (thread: UnreadThread | undefined) => {
    if (!thread) return;
    prepareTargetReply(thread.threadId);
    goToMessage(
      thread.threadId,
      thread.messageId === thread.threadId ? undefined : thread.messageId
    );
  };

  const releaseSelectionAndTarget = (threadId: string) => {
    if (selection.selectedId() === threadId) clearSelection();
    targetMessageController.clearActiveTarget(threadId);
  };

  const [threadListScrollSnapshot, setThreadListScrollSnapshot] = createSignal<
    ThreadListScrollSnapshot | undefined
  >(props.initialMessagesStateSnapshot?.scroll);

  const getMessagesStateSnapshot: ChannelHandle['getMessagesStateSnapshot'] =
    () => {
      const scroll = threadListScrollSnapshot();
      const threads = threadManager.getSnapshot();
      const boundReplyTarget = unifiedInput.getReplyTargetSnapshot();
      if (!scroll && !threads && !boundReplyTarget) return undefined;
      return {
        ...(scroll ? { scroll } : {}),
        ...(threads ? { threads } : {}),
        ...(boundReplyTarget ? { replyTarget: boundReplyTarget } : {}),
      };
    };

  const findBar = createChannelFindBar({
    channelId: () => props.channelId,
    viewerId: userId,
    members: participants.users,
    goToMessage,
    clearSelection,
    isMessageLoaded: (id) => messageIndex.keys.includes(id),
    focusMessageList: () => focusMessageList(),
  });
  // Find as you type, behind its flag; off, Cmd+F is the search above.
  const findInView = useFeatureFlag(findInViewChannels);
  const findInViewEnabled = () => !!findInView().enabled;
  const [messageListEl, setMessageListEl] = createSignal<HTMLElement>();
  // A match find has scrolled to stays in view while rows around it finish
  // rendering (a link preview or image above it growing), until the next
  // match, the reader's own scroll, or a moment later.
  onCleanup(() => releaseKept?.());
  const keepInView = (
    messageId: string,
    rowOf: (id: string) => HTMLElement | null | undefined
  ) => {
    releaseKept?.();
    const list = messageListEl();
    const container = threadListContainerEl();
    if (!list || !container) return;
    // The list's box is the area its messages scroll in.
    // Checked as rows change, before the browser paints them, so a shift
    // is corrected in the same frame instead of showing for one.
    // Only a row pushed out of view moves back (a tall row never fits),
    // at most once a frame.
    let moved = false;
    const check = () => {
      const row = rowOf(messageId);
      if (!row || moved) return;
      const rect = row.getBoundingClientRect();
      const view = list.getBoundingClientRect();
      const visible =
        rect.bottom > view.top + KEEP_VISIBLE_PX &&
        rect.top < view.bottom - KEEP_VISIBLE_PX;
      if (visible) return;
      moved = true;
      requestAnimationFrame(() => {
        moved = false;
      });
      threadListNavigation()?.scrollToElement(row);
    };
    const observer = new MutationObserver(check);
    observer.observe(list, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ['style'],
    });
    const release = () => {
      observer.disconnect();
      clearTimeout(timer);
      container.removeEventListener('wheel', release);
      container.removeEventListener('touchstart', release);
      if (releaseKept === release) releaseKept = undefined;
    };
    const timer = setTimeout(release, KEEP_MATCH_IN_VIEW_MS);
    container.addEventListener('wheel', release, { passive: true });
    container.addEventListener('touchstart', release, { passive: true });
    releaseKept = release;
  };
  const liveFind = createChannelLiveFind({
    channelId: () => props.channelId,
    viewerId: userId,
    members: participants.users,
    loadedMessages: messages,
    goToMessage,
    // A lookup, not a scan: a held key asks for every match ahead.
    isMessageLoaded: (id) => messageIndex.byId.has(id),
    root: messageListEl,
    focusMessageList: () => focusMessageList(),
    // Back to the window on screen, which the step had not left yet.
    cancelReveal: () => targetMessageController.reset(),
    readsRenderedText: findInViewEnabled,
    // A loaded match is shown by scrolling the list straight to it, centred,
    // with no target flash or settling passes, so a held key can move as
    // fast as rows render. A reply shown under its thread's root is scrolled
    // to the same way; one that isn't opens its thread.
    showMessage: (messageId, rootId) => {
      // The match before stops holding the view: this one moves it now.
      releaseKept?.();
      const navigation = threadListNavigation();
      if (!navigation) return false;
      const rowOf = (id: string) =>
        messageListEl()?.querySelector<HTMLElement>(
          `[data-message-id="${id}"]`
        );
      const anchor = rootId ?? messageId;
      const rendered = rowOf(messageId);
      if (!rendered && !messageIndex.byId.has(anchor)) return false;
      cancelLatestNavigation();
      // A target the previous step was still positioning (a far match's
      // window) would keep pulling the list back to itself.
      const positioning = targetMessageController.activeTargetMessageId();
      if (positioning) targetMessageController.clearActiveTarget(positioning);
      if (rootId) clearSelection();
      else selectMessage(messageId);
      // A row already rendered is centred by its own height, in one move.
      if (rendered) {
        if (!navigation.scrollToElement(rendered)) return false;
        keepInView(messageId, rowOf);
        return true;
      }
      if (!navigation.scrollToMessage(anchor, { align: 'center' }))
        return false;
      // Otherwise the first scroll goes by estimated row heights; once the
      // row has rendered (the list renders its new range a frame or two
      // later), centre it by its own.
      let frames = 0;
      const settle = () => {
        const row = rowOf(messageId);
        if (row) {
          navigation.scrollToElement(row);
          keepInView(messageId, rowOf);
          return;
        }
        if (++frames < SHOW_MESSAGE_FRAMES) {
          requestAnimationFrame(settle);
          return;
        }
        // Estimates far off the real heights left it unrendered: the
        // target navigation positions it however long its rows take.
        if (rootId) goToMessage(rootId, messageId);
        else goToMessage(messageId);
      };
      requestAnimationFrame(settle);
      return true;
    },
    // The timeline's next page, joined to the one in flight if the list is
    // already reading it, so a near match is reached by growing the list.
    extendTimeline: async (direction) => {
      const older = direction === 'older';
      const hasMore = older
        ? messagesQuery.hasNextPage
        : messagesQuery.hasPreviousPage;
      if (!hasMore) return false;
      const read = older
        ? messagesQuery.fetchNextPage({ cancelRefetch: false })
        : messagesQuery.fetchPreviousPage({ cancelRefetch: false });
      const result = await read;
      return !result.isError;
    },
  });
  const find = () => (findInViewEnabled() ? liveFind : findBar);
  // Once opened, the bar stays mounted while closed, so opening it again
  // shows its field at once instead of building its editor anew.
  const findBarMounted = createMemo<boolean>(
    (opened) => opened || liveFind.isOpen(),
    false
  );
  // Search, scoped to this channel, on the text find has typed.
  const openSearch = createGlobalSearchOpener('hotkey');
  const findSearchScope = () => {
    const name = channelName();
    if (!name) return '';
    return channelType() === ChannelTypeEnum.DirectMessage ? name : `#${name}`;
  };
  const openProjectSearch = (typed: string) => {
    const scope = searchChannelOperator({
      id: props.channelId,
      name: channelName(),
    });
    const preset = getViewPreset('search');
    if (liveFind.isOpen()) liveFind.close();
    openSearch({
      query: [scope.text, typed].filter(Boolean).join(' '),
      bindings: scope.bindings,
      filters: preset?.filters ?? {},
      clientFilters: preset?.clientFilters ?? {},
    });
  };

  // A latest request waits for both the query and the rendered list. Keeping
  // its identity prevents a late response from overriding newer navigation.
  let pendingLatest:
    | { phase: 'loading' | 'waiting-for-layout'; behavior?: ScrollBehavior }
    | undefined;
  const cancelLatestNavigation = () => {
    pendingLatest = undefined;
  };
  onCleanup(cancelLatestNavigation);

  const finishLatestNavigation = () => {
    if (
      pendingLatest?.phase !== 'waiting-for-layout' ||
      messagesQuery.isPending ||
      messagesQuery.hasPreviousPage
    )
      return;
    // Retained data is usable after a pagination error. Wait only if the query
    // has no data yet or the message index still contains the old page.
    const latestEntry = messagesQuery.data?.pages[0]?.entries[0];
    if (
      latestEntry !== undefined &&
      messageIndex.entryKeys.at(-1) === timelineEntryKey(latestEntry) &&
      threadListNavigation()?.scrollToLatest(pendingLatest.behavior)
    )
      cancelLatestNavigation();
  };

  const goToLatest: ChannelHandle['goToLatest'] = async (behavior) => {
    const request: NonNullable<typeof pendingLatest> = {
      phase: 'loading',
      behavior,
    };
    pendingLatest = request;
    try {
      const needsLatestPage =
        messagesQuery.hasPreviousPage ||
        !!targetMessageController.loadAroundMessageId();
      targetMessageController.reset();
      if (needsLatestPage) {
        await queryClient.resetQueries(
          {
            queryKey: getMessageTimelineQueryKey(
              { type: 'channel', id: props.channelId },
              null
            ),
          },
          { throwOnError: true }
        );
      }
      if (pendingLatest !== request) return;
      request.phase = 'waiting-for-layout';
      finishLatestNavigation();
    } catch {
      // The query presents the error; the failed request must not scroll later.
      if (pendingLatest === request) cancelLatestNavigation();
    }
  };

  const onThreadListScroll = (
    state: ThreadListScrollState,
    snapshot: ThreadListScrollSnapshot | undefined
  ) => {
    setThreadListScrollState(state);
    if (snapshot) setThreadListScrollSnapshot(snapshot);
    finishLatestNavigation();
  };

  const {
    messageListScopeId,
    focusMessageList,
    attachMessageListRef,
    attachInputRef,
  } = createChannelHotkeys({
    selection,
    scrollToMessage: (id, options) => {
      cancelLatestNavigation();
      return threadListNavigation()?.scrollToMessage(id, options) ?? false;
    },
    messageById,
    getMessageActions,
    userId,
    isEditing: () => !!messageEditor.state(),
    isInputEmpty: () =>
      (channelInputSnapshot()?.value.trim().length ?? 0) === 0,
    onOpenFindBar: () => find().open(),
    onOpenProjectSearch: () =>
      openProjectSearch(liveFind.isOpen() ? liveFind.query().trim() : ''),
    canOpenProjectSearch: findInViewEnabled,
    onGoToBottom: goToLatest,
    onEscapeToList: () => props.onEscapeToList?.() ?? false,
  });

  createChannelKeyboardHandler({
    scrollToLatest: () => threadListNavigation()?.scrollToLatest(),
    isNearBottom: () => threadListScrollState()?.isNearBottom ?? false,
    // The unified input's current binding — the edited message (the edit
    // face covers the reply face), else the reply target.
    boundMessageId: () => {
      const editing = messageEditor.state();
      if (editing) return editing.messageId;
      const replyTarget = unifiedInput.replyTarget();
      return replyTarget
        ? (replyTarget.replyId ?? replyTarget.threadId)
        : undefined;
    },
  });

  let sendSurfaceDisposed = false;
  onCleanup(() => {
    sendSurfaceDisposed = true;
  });

  const onSend: ChannelInputProps['onSend'] = (snapshot) => {
    const channelId = props.channelId;
    const senderId = userId();
    if (!senderId) return;
    const payload = buildPostMessageSendPayload({
      snapshot,
    });

    const optimisticId = newMessageId();
    // Send to the optimistic message's paint; channel.send follows delivery.
    const sendUi = startUiOperation('message.send', {
      attributes: { 'channel.id': channelId, 'message.id': optimisticId },
    });
    fireAndForget(
      Telemetry.span('channel.send', async (span) => {
        span.setAttr('message.id', optimisticId);
        span.setAttr('channel.id', channelId);
        try {
          await sendMessageMutation.mutateAsync({
            parentSpan: span,
            parent: { type: 'channel', id: channelId },
            senderId,
            optimisticId,
            onOptimisticInsert: sendUi.afterPaint,
            ...payload,
          });
          span.setAttr('composer.outcome', 'succeeded');
        } catch {
          sendUi.finish('error');
          span.error('Channel send failed');
          const handle = channelInputHandle();
          if (
            !handle ||
            sendSurfaceDisposed ||
            props.channelId !== channelId ||
            userId() !== senderId
          ) {
            span.setAttr('composer.outcome', 'unmounted');
            return;
          }
          const current = channelInputSnapshot();
          if (current && hasSendableInputContent(current)) {
            span.setAttr('composer.outcome', 'preserved_newer_draft');
            return;
          }
          handle.restoreSnapshot(snapshot);
          span.setAttr('composer.outcome', 'restored');
        }
      }),
      'channel-input'
    );
  };

  // A card's request lands in the composer after what is already there.
  const draftMessage = (text: string) => {
    const handle = channelInputHandle();
    if (!handle) return;
    const current = handle.snapshot();
    const value = current.value.trim()
      ? `${current.value.trimEnd()}\n\n${text}`
      : text;
    handle.restoreSnapshot(
      { ...current, value },
      { focus: true, cursor: 'trailing-paragraph' }
    );
  };

  const onThreadListReady = (navigation: ThreadListNavigation) => {
    setThreadListNavigation(navigation);
    finishLatestNavigation();
    if (restoreAroundMessageId) targetMessageController.completeRestore();
    return () =>
      setThreadListNavigation((current) =>
        current === navigation ? undefined : current
      );
  };

  // Channel commands can queue before rows exist. Publish them on mount so
  // empty channels also support navigation and saving their input/thread state.
  onMount(() => {
    props.onHandleReady?.({
      goToMessage,
      goToLatest,
      getMessagesStateSnapshot,
      focusInput: () => channelInputHandle()?.focus(),
      openFind: () => find().open(),
    });
  });

  return (
    <AgentConversationsProvider
      channelId={props.channelId}
      // Only an agent DM has a conversing agent so far.
      hasAgents={!!channel()?.agentDm}
    >
      <EntityLoadGate
        result={messagesLoadResult}
        loadingFallback={<ChannelLoading />}
        loadErrorTitle="Unable to load this channel"
        onRetry={() => fireAndForget(messagesQuery.refetch(), 'channel')}
        unauthorized={
          <ChannelAccessDenied
            channelId={props.channelId}
            onRefreshChannel={() =>
              fireAndForget(messagesQuery.refetch(), 'channel')
            }
          />
        }
      >
        <Suspense fallback={<ChannelLoading />}>
          <deleteConfirmation.ConfirmationDialog />
          <StaticMarkdownContext host="channel">
            <SearchHighlightTermsProvider
              value={(messageId) =>
                // Find in view highlights without touching message DOM.
                findInViewEnabled()
                  ? undefined
                  : findBar.getSearchTermsForMessage(messageId)
              }
            >
              <ChannelMessageCardsProvider draftMessage={draftMessage}>
                <MaybeMessageActionDrawerManager>
                  <ChannelDropZone dragState={dragState}>
                    <div
                      class="ph-no-capture relative flex-1 min-h-0 outline-none flex flex-col"
                      ref={(element) => {
                        attachMessageListRef(element);
                        messagesTarget(element);
                        setMessageListEl(element);
                      }}
                      tabIndex={-1}
                      data-channel-message-list
                      data-find-highlights
                    >
                      <Show when={findInViewEnabled() && findBarMounted()}>
                        <FindBar
                          class={cn(
                            'absolute top-2 right-3 z-10 w-80 max-w-[calc(100%-1.5rem)] flex-wrap touch:top-[calc(var(--mobile-content-inset-top,0)+0.5rem)]',
                            !liveFind.isOpen() && 'hidden'
                          )}
                          controller={liveFind}
                          direction="desc"
                        >
                          <FindBarStepKeys>
                            <ChannelFindField
                              members={participants.users}
                              viewerId={userId}
                            />
                          </FindBarStepKeys>
                          <FindBarMatchCount />
                          <FindBar.PreviousButton />
                          <FindBar.NextButton />
                          <FindBar.CloseButton />
                          <Show when={liveFind.loadedOnly() > 0}>
                            <span class="basis-full px-2 text-xs text-ink-muted">
                              {t('findBar.loadedOnly', {
                                count: liveFind.loadedOnly(),
                              })}
                            </span>
                          </Show>
                          <Show when={findSearchScope()}>
                            {(scope) => (
                              <FindBarSearchButton
                                scope={scope()}
                                onSearch={openProjectSearch}
                              />
                            )}
                          </Show>
                        </FindBar>
                      </Show>
                      <Show when={!findInViewEnabled() && findBar.isOpen()}>
                        <FindBar
                          class="absolute top-2 right-3 z-10 w-80 max-w-[calc(100%-1.5rem)] touch:top-[calc(var(--mobile-content-inset-top,0)+0.5rem)]"
                          controller={findBar}
                          direction="desc"
                        >
                          <FindBar.SubmitButton />
                          <ChannelFindField
                            members={participants.users}
                            viewerId={userId}
                          />
                          <FindBar.Count />
                          <FindBar.PreviousButton />
                          <FindBar.NextButton />
                          <FindBar.CloseButton />
                        </FindBar>
                      </Show>
                      <Show
                        when={rowKeys().length > 0}
                        fallback={
                          <Show
                            when={
                              messagesQuery.isSuccess &&
                              channelType() === ChannelTypeEnum.DirectMessage
                            }
                          >
                            {/* A DM with an agent teammate shows its setup
                              while it is added; other agents show nothing. */}
                            <teamAgentDm.Setup
                              fallback={
                                <Show when={!channel()?.agentDm}>
                                  <DirectMessageEmptyState />
                                </Show>
                              }
                            />
                          </Show>
                        }
                      >
                        <div
                          class={cn(
                            'relative flex-1 min-h-0',
                            callPanel && '[container-type:size]'
                          )}
                          ref={setThreadListContainerEl}
                        >
                          <MessageNotificationIndexContext.Provider
                            value={unread.unreadByMessage}
                          >
                            <SwipableRowProvider
                              container={threadListContainerEl}
                              triggerBehavior="spring-back"
                            >
                              <ThreadList
                                preserveReflowGap={!!callPanel && !isMobile()}
                                keys={rowKeys}
                                targetId={
                                  targetMessageController.hasPendingElementScroll()
                                    ? targetMessageController.activeTargetMessageId()
                                    : undefined
                                }
                                insets={threadListInsets()}
                                followOnAppend={!messagesQuery.hasPreviousPage}
                                // A held find key jumps match to match:
                                // render only the rows around each one.
                                overscan={
                                  find().isOpen() && liveFind.isHolding()
                                    ? 1
                                    : undefined
                                }
                                onScrollNearTop={threadPaginator.shiftPaginate}
                                onScrollNearBottom={
                                  threadPaginator.prependPaginate
                                }
                                onReady={onThreadListReady}
                                onScroll={onThreadListScroll}
                                anchorable={(key) => messageById().has(key)}
                                onUserNavigation={cancelLatestNavigation}
                                initialPosition={
                                  targetMessageController.activeTargetMessageId()
                                    ? {
                                        type: 'element',
                                        id: targetMessageController.activeTargetMessageId()!,
                                      }
                                    : props.initialMessagesStateSnapshot
                                          ?.scroll && !restoreLost()
                                      ? {
                                          type: 'restore',
                                          snapshot:
                                            props.initialMessagesStateSnapshot
                                              .scroll,
                                        }
                                      : { type: 'latest' }
                                }
                              >
                                {(item) => {
                                  const isNewestRow = () =>
                                    item.id === rowKeys().at(-1);
                                  const callStatus = () =>
                                    messageIndex.callStatusByKey.get(item.id);
                                  const isCallRow = () => !!callStatus();
                                  const isPanelRoot = () =>
                                    item.id === callPanel?.rootId;
                                  const activity = () =>
                                    messageIndex.activityByKey.get(item.id);
                                  const message = () =>
                                    messageById().get(item.id);

                                  return (
                                    <Switch>
                                      <Match when={activity()}>
                                        {(activity) => (
                                          <ThreadRow
                                            channelId={props.channelId}
                                            message={{
                                              created_at:
                                                activity().occurred_at,
                                            }}
                                            listMeta={listMetaByKey()[item.id]}
                                          >
                                            <SystemActivity
                                              channelId={props.channelId}
                                              event={decodeSystemActivityRow(
                                                messageIndex.activityGroupByKey.get(
                                                  item.id
                                                ) ?? [activity()]
                                              )}
                                            />
                                            <Show when={isNewestRow()}>
                                              <ThreadTypingIndicator
                                                parent={{
                                                  type: 'channel',
                                                  id: props.channelId,
                                                }}
                                                threadId={null}
                                              />
                                            </Show>
                                          </ThreadRow>
                                        )}
                                      </Match>
                                      <Match when={message()}>
                                        {(m) => {
                                          const state =
                                            threadManager.getOrCreateThreadState(
                                              item.id
                                            );
                                          const callRootSlot = () => {
                                            if (!isCallRow()) return undefined;
                                            return () => (
                                              <Show when={callStatus()}>
                                                {(status) => (
                                                  <CallRootLine
                                                    channelId={props.channelId}
                                                    message={m()}
                                                    status={status()}
                                                    inCallPanel={isPanelRoot()}
                                                  />
                                                )}
                                              </Show>
                                            );
                                          };
                                          return (
                                            <div
                                              class={
                                                isPanelRoot()
                                                  ? 'relative min-h-[100cqh]'
                                                  : 'contents'
                                              }
                                            >
                                              <ChannelThread
                                                repliesAsRoots={isPanelRoot()}
                                                hideRail={isPanelRoot()}
                                                rootSlot={callRootSlot()}
                                                hideCollapsedPreview={isCallRow()}
                                                beforeMessage={
                                                  <AgentConversationContextBoundary
                                                    messageId={item.id}
                                                  />
                                                }
                                                afterMessage={
                                                  <AgentConversationMessageStatus
                                                    messageId={item.id}
                                                  />
                                                }
                                                hideTriggeredBy={
                                                  !!channel()?.agentDm
                                                }
                                                data={m}
                                                parent={() => ({
                                                  type: 'channel',
                                                  id: (() => props.channelId)(),
                                                })}
                                                isNewestThread={isNewestRow()}
                                                getMessageActions={
                                                  getMessageActions
                                                }
                                                isFindBarOpen={() =>
                                                  find().isOpen()
                                                }
                                                targetNavigation={{
                                                  targetThreadId:
                                                    targetMessageController.activeTargetMessageId,
                                                  targetMessageId: () =>
                                                    !targetMessageController.pendingTargetReplyId()
                                                      ? targetMessageController.pendingScrollTargetId()
                                                      : undefined,
                                                  targetReplyId: () =>
                                                    targetMessageController.pendingScrollTargetId()
                                                      ? undefined
                                                      : targetMessageController.pendingTargetReplyId(),
                                                  activeTargetReplyId:
                                                    targetMessageController.activeTargetMessageReplyId,
                                                  positionTarget: (
                                                    _,
                                                    targetElement
                                                  ) =>
                                                    threadListNavigation()?.scrollToElement(
                                                      targetElement
                                                    ) ?? false,
                                                  onTargetMessageScrolled:
                                                    targetMessageController.completePendingScroll,
                                                  onTargetReplyScrolled: (
                                                    replyId
                                                  ) => {
                                                    targetMessageController.completePendingReplyScroll(
                                                      item.id,
                                                      replyId
                                                    );
                                                  },
                                                  onClearTarget:
                                                    releaseSelectionAndTarget,
                                                }}
                                                inputMode={
                                                  usesUnifiedInput()
                                                    ? 'unified'
                                                    : 'inline'
                                                }
                                                unifiedReplyTarget={unifiedInput.replyTarget()}
                                                onMessageMount={
                                                  unread.onMessageMount
                                                }
                                                onDisclosureMount={
                                                  unread.onDisclosureMount
                                                }
                                                unreadMessageIds={unread
                                                  .unreadByThread()
                                                  .get(item.id)}
                                                isExpanded={state.isExpanded}
                                                setIsExpanded={
                                                  state.setIsExpanded
                                                }
                                                isReplying={state.isReplying}
                                                setIsReplying={
                                                  state.setIsReplying
                                                }
                                                replyInputState={
                                                  state.replyInputState
                                                }
                                                setReplyInputState={
                                                  state.setReplyInputState
                                                }
                                                setReplyInputEl={
                                                  state.setReplyInputEl
                                                }
                                                replyInputHandle={
                                                  state.replyInputHandle
                                                }
                                                setReplyInputHandle={
                                                  state.setReplyInputHandle
                                                }
                                                replyInputFocusRequest={
                                                  state.replyInputFocusRequest
                                                }
                                                listMeta={
                                                  listMetaByKey()[item.id]
                                                }
                                                messageEditor={messageEditor}
                                                threadActions={{
                                                  onDismissNewMessages:
                                                    activityTracker.dismissNewMessages,
                                                }}
                                                isNewMessage={
                                                  activityTracker.isNewMessage
                                                }
                                                selectedMessageId={
                                                  selection.selectedId
                                                }
                                                onSelectMessage={selectMessage}
                                                onClearSelection={
                                                  clearSelection
                                                }
                                                messageListScopeId={
                                                  messageListScopeId
                                                }
                                              />
                                              <Show
                                                when={
                                                  isPanelRoot() &&
                                                  m().thread.reply_count === 0
                                                }
                                              >
                                                <div class="pointer-events-none absolute inset-0">
                                                  <CallChatEmptyState />
                                                </div>
                                              </Show>
                                            </div>
                                          );
                                        }}
                                      </Match>
                                    </Switch>
                                  );
                                }}
                              </ThreadList>
                            </SwipableRowProvider>

                            <Show when={callPanel}>
                              <Show
                                when={
                                  threadListScrollState() &&
                                  !threadListScrollState()?.isNearBottom
                                }
                              >
                                <button
                                  type="button"
                                  class="absolute top-2 left-1/2 z-10 -translate-x-1/2 rounded-full border border-edge-muted bg-surface px-3 py-1.5 text-xs shadow-lg not-touch:hover:overlay-hover not-touch:active:overlay-active"
                                  onClick={() => goToLatest()}
                                >
                                  {t('calls.backToCallThread')}
                                </button>
                              </Show>
                              <Show when={outside().length > 0}>
                                <OutsideMessagesPopup
                                  messages={outside()}
                                  onView={viewChannelFromPanel}
                                />
                              </Show>
                            </Show>
                            <ChannelNotificationList
                              gutter={notificationGutter}
                            />
                            <Show when={!callPanel && !find().isOpen()}>
                              <Show when={unread.chip()}>
                                {(chip) => (
                                  <UnreadNotificationsOverlay
                                    direction={chip().direction}
                                    count={chip().count}
                                    onClick={() => goToUnread(chip().thread)}
                                    bottomInset={threadListScrollInsets().end}
                                  />
                                )}
                              </Show>
                              <Show when={unread.chip()?.direction !== 'above'}>
                                <ScrollToBottomOverlay
                                  scrollState={threadListScrollState}
                                  onScrollToBottom={goToLatest}
                                />
                              </Show>
                            </Show>
                          </MessageNotificationIndexContext.Provider>
                        </div>
                      </Show>
                    </div>
                    <Suspense
                      fallback={
                        <div class="px-3 pb-3">
                          <Skeleton.Root label="Loading composer">
                            <Skeleton.Box radius="xl" class="h-24 w-full" />
                          </Skeleton.Root>
                        </div>
                      }
                    >
                      <Dynamic
                        component={
                          callPanel ? InPlaceRegion : FloatRegionOrInline
                        }
                        region="accessory"
                      >
                        <Show when={!callPanel}>
                          <Suspense fallback={null}>
                            <ActiveCallMessage channelId={props.channelId} />
                          </Suspense>
                          <Suspense fallback={null}>
                            <teamAgentDm.Banner
                              setupShown={
                                messagesQuery.isSuccess &&
                                channelType() ===
                                  ChannelTypeEnum.DirectMessage &&
                                rowKeys().length === 0
                              }
                            />
                          </Suspense>
                        </Show>
                        <ChannelInputContainer
                          class={
                            callPanel
                              ? 'px-(--message-padding-x) touch:px-(--message-padding-x)'
                              : undefined
                          }
                          ref={(el) => {
                            attachInputRef(el);
                            composerTarget(el);
                          }}
                        >
                          {/* A removed agent teammate's DM is read only. */}
                          <teamAgentDm.Composer>
                            <Switch>
                              <Match
                                when={
                                  usesUnifiedInput() &&
                                  messageEditor.state()?.messageId
                                }
                                keyed
                              >
                                {(_messageId) => (
                                  <UnifiedEditInput
                                    channelId={props.channelId}
                                    messageEditor={messageEditor}
                                    onNavigateToMessage={(message) =>
                                      goToMessage(
                                        message.thread_id ?? message.id,
                                        message.thread_id
                                          ? message.id
                                          : undefined
                                      )
                                    }
                                  />
                                )}
                              </Match>
                              <Match
                                when={
                                  usesUnifiedInput() &&
                                  unifiedInput.replyTarget()?.threadId
                                }
                                keyed
                              >
                                {(threadId) => (
                                  <UnifiedReplyInput
                                    channelId={props.channelId}
                                    threadId={threadId}
                                    state={threadManager.getOrCreateThreadState(
                                      threadId
                                    )}
                                    getTargetMessage={() => {
                                      const target = unifiedInput.replyTarget();
                                      if (target?.message)
                                        return target.message;
                                      // A restored referenced reply has no resolvable
                                      // message (messageById only indexes thread
                                      // roots) — don't misattribute it to the root.
                                      if (target?.replyId) return undefined;
                                      return messageById().get(threadId);
                                    }}
                                    threadHasReplies={() =>
                                      (messageById().get(threadId)?.thread
                                        .reply_count ?? 0) > 0
                                    }
                                    plain={isDefaultCallThread()}
                                    // A call's thread stays as the call chat
                                    // was: dictation only.
                                    voiceMemos={!isDefaultCallThread()}
                                    placeholder={
                                      isDefaultCallThread()
                                        ? t('calls.messageThisCall')
                                        : undefined
                                    }
                                    pinnedLabel={
                                      isDefaultCallThread()
                                        ? () => t('calls.replyingInCallThread')
                                        : undefined
                                    }
                                    onNavigateToTarget={() =>
                                      goToMessage(
                                        threadId,
                                        unifiedInput.replyTarget()?.replyId
                                      )
                                    }
                                    onExit={unifiedInput.closeReply}
                                  />
                                )}
                              </Match>
                              <Match when={true}>
                                {/* An agent DM gates only a new message on its
                                agent: editing and thread replies stay open. */}
                                <AgentDmComposer
                                  channelId={props.channelId}
                                  botId={channel()?.agentDm?.botId}
                                >
                                  <ChannelInput
                                    autofocus={props.autofocus}
                                    onEscape={focusMessageList}
                                    collapsible
                                    features={{ voiceMemos: true }}
                                    input={{
                                      mode: 'channel',
                                      id: `channel-input-${props.channelId}`,
                                      placeholder: inputPlaceholder(),
                                    }}
                                    participants={() =>
                                      channelMentionPeople(participants)
                                    }
                                    bots={channelBotMentionUsers}
                                    attachmentTracker={attachmentTracker}
                                    persistenceKey={makeInputValuePersistenceKey(
                                      {
                                        channelId: props.channelId,
                                      }
                                    )}
                                    onReady={(handle) => {
                                      dragState.setAttachFilesToChannel(
                                        handle.attachFiles
                                      );
                                      dragState.setEntityMentionInputHandlers(
                                        handle
                                      );
                                      setChannelInputHandle(handle);
                                    }}
                                    onChange={(snapshot) => {
                                      setChannelInputSnapshot(snapshot);
                                    }}
                                    onSend={onSend}
                                    onStartCall={
                                      ENABLE_CALLS &&
                                      !channelCall.isInThisChannel()
                                        ? () =>
                                            fireAndForget(
                                              channelCall.start(),
                                              'channel-call'
                                            )
                                        : undefined
                                    }
                                    callInProgress={channelCall.isCallInProgress()}
                                    onStartTyping={() =>
                                      typingMutation.mutate({
                                        parent: {
                                          type: 'channel',
                                          id: props.channelId,
                                        },
                                        action: 'start',
                                      })
                                    }
                                    onStopTyping={() =>
                                      typingMutation.mutate({
                                        parent: {
                                          type: 'channel',
                                          id: props.channelId,
                                        },
                                        action: 'stop',
                                      })
                                    }
                                  />
                                </AgentDmComposer>
                              </Match>
                            </Switch>
                          </teamAgentDm.Composer>
                        </ChannelInputContainer>
                      </Dynamic>
                    </Suspense>
                  </ChannelDropZone>
                </MaybeMessageActionDrawerManager>
              </ChannelMessageCardsProvider>
            </SearchHighlightTermsProvider>
          </StaticMarkdownContext>
        </Suspense>
      </EntityLoadGate>
    </AgentConversationsProvider>
  );
}
