import {
  agentDraft,
  isAgentDraftId,
} from '@app/features/agent-creator/primitives/agent-drafts';
import { DmScreenButton } from '@app/features/agent-screen/dm-screen-button';
import { channelsSearch } from '@app/features/channels-view/channels-route';
import {
  ChatWithAgentIcon,
  openChatWithAgent,
} from '@app/features/chat/ChatWithAgentButton';
import {
  makeRenameAction,
  useBlockEntityCommands,
} from '@app/features/next-soup/actions';
import { AgentDmRuntimeStatus } from '@app/features/runtime-sharing/views/AgentDmRuntimeStatus';
import { useTeammateSidebar } from '@app/features/teammate-sidebar/context/teammate-sidebar';
import { useHeaderScreenHarnessId } from '@app/features/teammate-sidebar/primitives/header-screen';
import {
  TeammateSidebarFrame,
  TeammateSidebarProvider,
  TeammateSidebarToggle,
  useDmTeammate,
} from '@app/features/teammate-sidebar/views/teammate-sidebar';
import { t } from '@app/lib/i18n';
import { createSearchParams } from '@app/lib/split-router';
import { TraceFlow } from '@app/observability/flow';
import { URL_PARAMS } from '@block-channel/constants';
import { ChannelAttachmentsTab } from '@channel/Attachments/ChannelAttachmentsTab';
import { useChannelBotManagement } from '@channel/Bots/use-channel-bot-management';
import { useCallContextOptional } from '@channel/Call/CallContext';
import { CallEventSync } from '@channel/Call/CallEventSync';
import { ChannelCallAutoJoin } from '@channel/Call/ChannelCallAutoJoin';
import { ChannelCallButton } from '@channel/Call/ChannelCallButton';
import { ChannelCallTab } from '@channel/Call/ChannelCallTab';
import { getCallJoinTab } from '@channel/Call/call-tabs';
import { useCall } from '@channel/Call/use-call';
import { ChannelCallsTab } from '@channel/Calls/ChannelCallsTab';
import type { MessageTimelineStateSnapshot } from '@channel/Channel/Channel';
import { ChannelLoading } from '@channel/Channel/ChannelLoading';
import {
  ChannelMessages,
  ChannelSurface,
  type ChannelSurfaceApi,
  type ChannelTargetRequest,
  useChannelFind,
} from '@channel/Channel/ChannelSurface';
import {
  ChannelTabProvider,
  useChannelTab,
} from '@channel/Channel/ChannelTabContext';
import { ChannelTopBarLiveIndicators } from '@channel/Channel/ChannelTopBarLiveIndicators';
import {
  ChannelAskMacroButton,
  useChannelAskMacroEntity,
} from '@channel/Channel/channel-ask-macro';
import { CHANNEL_TAB_ICONS } from '@channel/Channel/channel-tab-icons';
import {
  type ChannelTabId,
  DEFAULT_CHANNEL_TAB,
} from '@channel/Channel/channel-tabs';
import {
  historyRestoreSnapshot,
  isHistoryNavigation,
} from '@channel/Channel/history-restore';
import {
  URL_PARAMS as CHANNEL_URL_PARAMS,
  isOpenCallTabRequested,
  parseCallJoinIntent,
  toChannelTargetRequest,
} from '@channel/Channel/link';
import {
  canUseInlineCallTab,
  normalizeChannelTab,
  useChannelTabItems,
} from '@channel/Channel/use-channel-tab-items';
import { ChannelInviteButton } from '@channel/channel-invite-button';
import { useChannelPictureActions } from '@channel/channel-picture';
import { ChannelParticipantsTab } from '@channel/Participants/ChannelParticipantsTab';
import {
  isPendingDirectMessageId,
  pendingDirectMessageRecipient,
} from '@channel/primitives/pending-direct-messages';
import {
  PendingDirectMessage,
  PendingDirectMessageTitle,
} from '@channel/views/pending-direct-message';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { useMaybePreviewPanel } from '@components/app/PreviewPanel';
import { HeaderIsland } from '@components/app/split-layout/components/HeaderIsland';
import { BlockSplitFileMenu } from '@components/app/split-layout/components/SplitFileMenu';
import {
  SplitHeaderLeft,
  SplitHeaderRight,
} from '@components/app/split-layout/components/SplitHeader';
import { SplitTitleFileMenu } from '@components/app/split-layout/components/SplitLabel';
import { SplitLayoutContext } from '@components/app/split-layout/context';
import {
  useCanAutofocusSplitContent,
  useSplitPanelOrThrow,
} from '@components/app/split-layout/layoutUtils';
import { useNavigatedFromJK } from '@components/app/useNavigatedFromJK';
import { useBlockId } from '@core/block';
import { ENABLE_CALLS } from '@core/constant/featureFlags';
import {
  useChannel,
  useChannelCanCall,
  useChannelType,
} from '@core/context/channels';
import { useUserId } from '@core/context/user';
import { TOKENS } from '@core/hotkey/tokens';
import { isMobile } from '@core/mobile/isMobile';
import { createMethodRegistration } from '@core/orchestrator';
import { blockHotkeyScopeSignal } from '@core/signal/blockElement';
import { blockHandleSignal } from '@core/signal/load';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazy } from '@core/util/lazy';
import { buildEntityData, canEditChannelIdentity } from '@entity';
import CaretLeft from '@icon/system/regular/caret-left.svg';
import PictureIcon from '@icon/system/regular/image.svg';
import MagnifyingGlassIcon from '@icon/system/regular/magnifying-glass.svg';
import RenameIcon from '@icon/system/regular/pencil-line.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { useChannelParticipantsQuery } from '@queries/channel/channel-participants';
import { useSearchParams } from '@solidjs/router';
import { Button, cn } from '@ui';
import {
  createComputed,
  createEffect,
  createSignal,
  Match,
  on,
  onCleanup,
  onMount,
  Show,
  Suspense,
  Switch,
  useContext,
} from 'solid-js';
import { ActiveCallHeader } from '../../channel/Call/views/ActiveCallHeader';
import { useChannelBlockName } from './channel-block-name';
import { ChannelTopLeft } from './Top';

const CHANNEL_STATE_ENTRY_KEY = 'channel.state';

type ChannelTargetMessageParams = {
  [URL_PARAMS.message]?: string;
  [URL_PARAMS.thread]?: string;
  [CHANNEL_URL_PARAMS.joinCall]?: string;
  [CHANNEL_URL_PARAMS.openCallTab]?: string;
};

export type BlockChannelProps = ChannelTargetMessageParams;

type ChannelEntryStateSnapshot = {
  activeTab?: ChannelTabId;
  prejoinCallId?: string;
  messages?: MessageTimelineStateSnapshot;
  /** The route's message target when the reader left (`routeTargetKey`). */
  routeTarget?: string;
};

const initialChannelTab = (options: {
  wantsJoinCall: boolean;
  hasActiveCallHere: boolean;
  persistedTab?: ChannelTabId;
  prejoinCallId?: string;
}) => {
  return normalizeChannelTab(
    options.wantsJoinCall || options.hasActiveCallHere
      ? 'call'
      : (options.persistedTab ?? DEFAULT_CHANNEL_TAB),
    !!options.prejoinCallId
  );
};

function NewTop(props: { channelId: string }) {
  const { activeTab, setActiveTab } = useChannelTab();
  const panel = useSplitPanelOrThrow();
  const channelName = useChannelBlockName(props.channelId);
  const channelType = useChannelType(props.channelId);
  const channel = useChannel(props.channelId);
  const screenHarnessId = useHeaderScreenHarnessId(props.channelId);
  const teammateSidebar = useTeammateSidebar();
  const userId = useUserId();
  const renameAction = makeRenameAction({ userId });
  const participantsQuery = useChannelParticipantsQuery(() => props.channelId);
  const call = useCall(() => props.channelId);
  const isActivePhoneCall = () =>
    isMobile() && activeTab() === 'call' && call.isInThisChannel();
  const participants = () =>
    participantsQuery.isLoading ? [] : participantsQuery.data;
  const tabs = useChannelTabItems(props.channelId);
  const find = useChannelFind();

  const channelEntity = () => {
    const ch = channel();
    if (!ch) return undefined;
    return buildEntityData({
      id: props.channelId,
      name: ch.name ?? 'New Channel',
      blockName: 'channel',
      channelType: ch.channelType,
      teamId: ch.teamId ?? undefined,
      ownerId: ch.ownerId,
      isParticipant: participantsQuery.isSuccess
        ? (participantsQuery.data ?? []).some(
            (participant) => participant.user_id === userId()
          )
        : undefined,
    });
  };

  const picture = useChannelPictureActions({
    channelId: () => props.channelId,
    canEdit: () => {
      const entity = channelEntity();
      return !!entity && canEditChannelIdentity(entity);
    },
  });

  const askMacroEntity = useChannelAskMacroEntity(() => props.channelId);

  // The drawer owns the icon column, just as desktop tabs own their icon slot.
  const mobileViews = () => ({
    title: 'View',
    options: tabs().map((tab) => ({
      value: tab.value,
      label: tab.label,
      icon:
        tab.value === 'call' && tab.icon
          ? tab.icon
          : CHANNEL_TAB_ICONS[tab.value],
    })),
    value: activeTab(),
    onSelect: (value: string) => setActiveTab(value as ChannelTabId),
  });

  return (
    <Suspense fallback={null}>
      <Show when={isActivePhoneCall() && !panel.handle.canGoBack()}>
        <SplitHeaderLeft>
          <HeaderIsland class="order-first gap-0 px-1">
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label={t('splitMenu.goBack')}
              onClick={() => setActiveTab('messages')}
            >
              <CaretLeft class="size-6" />
            </Button>
          </HeaderIsland>
        </SplitHeaderLeft>
      </Show>
      <ChannelTopLeft
        channelId={props.channelId}
        channelType={channelType()!}
        participants={participants() ?? []}
        channelName={channelName() ?? 'New Channel'}
        tabs={tabs()}
        activeTab={activeTab()}
        onTabChange={setActiveTab}
      />
      <SplitTitleFileMenu>
        <BlockSplitFileMenu
          id={props.channelId}
          itemType="channel"
          name={channelName() ?? 'New Channel'}
          ops={[]}
          // Generic chrome can't reconstruct a ChannelEntity (it lacks the
          // channelType), so supply it for the menu's entity-gated items.
          entity={channelEntity()}
          mobileViews={isMobile() ? mobileViews() : undefined}
          tools={[
            {
              label: () => t('entityActions.findInChannel'),
              icon: MagnifyingGlassIcon,
              hotkeyToken: TOKENS.channel.findInChannel,
              action: () => find?.(),
              condition: () => !!find,
            },
            {
              label: () => t('entityActions.askMacro'),
              icon: ChatWithAgentIcon,
              action: () => {
                const entity = askMacroEntity();
                if (!entity) return;
                fireAndForget(openChatWithAgent(entity), 'channel-header');
              },
              condition: () => !!askMacroEntity(),
            },
            {
              group: 'file',
              label: () => t('entityActions.rename'),
              icon: RenameIcon,
              hotkeyToken: TOKENS.entity.action.rename,
              action: () => {
                const entity = channelEntity();
                if (!entity) return;
                fireAndForget(renameAction.execute([entity]), 'channel-header');
              },
              condition: () => {
                const entity = channelEntity();
                return !!entity && renameAction.canExecute(entity);
              },
            },
            {
              group: 'file',
              label: () => t('entityActions.setChannelPicture'),
              icon: PictureIcon,
              action: picture.pickFile,
              condition: picture.isAvailable,
            },
            {
              group: 'file',
              label: () => t('entityActions.removeChannelPicture'),
              icon: TrashIcon,
              action: picture.remove,
              condition: () => picture.isAvailable() && picture.hasPicture(),
            },
          ]}
        />
      </SplitTitleFileMenu>
      <AgentDmRuntimeStatus botId={channel()?.agentDm?.botId} />
      <Show when={!isActivePhoneCall()}>
        <SplitHeaderRight>
          {/* Desktop only: phones keep Ask Macro in the title drawer. Shares
              Invite's contribution so it always lands before Invite. */}
          <Show when={!isMobile() && askMacroEntity()}>
            <HeaderIsland class="px-1">
              <ChannelAskMacroButton channelId={props.channelId} />
            </HeaderIsland>
          </Show>
          {/* Only header islands receive taps on touch screens. */}
          <HeaderIsland class="px-1">
            <ChannelInviteButton
              channelId={props.channelId}
              channelName={channelName() ?? 'New Channel'}
              channelType={channelType()}
            />
          </HeaderIsland>
        </SplitHeaderRight>
      </Show>
      <Show when={!isActivePhoneCall()}>
        <SplitHeaderRight>
          {/* An agent teammate's DM: Screen opens its computer. */}
          <Show when={screenHarnessId()}>
            {(harnessId) => (
              <HeaderIsland class="px-1">
                <DmScreenButton harnessId={harnessId()} />
              </HeaderIsland>
            )}
          </Show>
        </SplitHeaderRight>
      </Show>
      {/* Hidden once the user has joined — the call surface owns the UI. */}
      <Show
        when={ENABLE_CALLS && !channel()?.agentDm && !call.isInThisChannel()}
      >
        <SplitHeaderRight>
          <HeaderIsland class="px-1">
            <div class="flex items-center gap-1.5">
              <HeaderActionGroup label="Call actions">
                <ChannelCallButton grouped channelId={props.channelId} />
              </HeaderActionGroup>
            </div>
          </HeaderIsland>
        </SplitHeaderRight>
      </Show>
      {/* An agent teammate's DM: its side panel, its own button right of Call. */}
      <Show when={!isActivePhoneCall() && teammateSidebar?.teammate()}>
        <SplitHeaderRight>
          <HeaderIsland class="px-1">
            <TeammateSidebarToggle />
          </HeaderIsland>
        </SplitHeaderRight>
      </Show>
      <Show when={call.isInThisChannel() && !isActivePhoneCall()}>
        <SplitHeaderRight>
          <HeaderIsland>
            <ActiveCallHeader
              channelId={props.channelId}
              link={activeTab() === 'call'}
            />
          </HeaderIsland>
        </SplitHeaderRight>
      </Show>
      <ChannelTopBarLiveIndicators />
    </Suspense>
  );
}

/** A DM its first message will create, opened as a block (touch layouts). */
function PendingDirectMessageBlock(props: { pendingId: string }) {
  const panel = useSplitPanelOrThrow();
  const recipientId = pendingDirectMessageRecipient(props.pendingId);
  // A temporary id this tab didn't open (a reload, a restored layout) has no
  // conversation behind it.
  if (!recipientId) {
    onMount(() => panel.handle.close());
    return null;
  }

  return (
    <>
      <SplitHeaderLeft>
        <HeaderIsland class="shrink">
          <PendingDirectMessageTitle
            pendingId={props.pendingId}
            recipientId={recipientId}
          />
        </HeaderIsland>
      </SplitHeaderLeft>
      <PendingDirectMessage
        pendingId={props.pendingId}
        recipientId={recipientId}
      />
    </>
  );
}

// Loaded once an agent is invited, not with every channel.
const AgentCreatorView = lazy(async () => ({
  default: (await import('@app/features/agent-creator/agent-creator-view'))
    .AgentCreatorView,
}));

/** An agent being invited, opened as a block: the agent creator as its DM. */
function AgentDraftBlock(props: { draftId: string }) {
  const panel = useSplitPanelOrThrow();
  // A temporary id this tab didn't open (a reload, a restored layout) has no
  // creator behind it.
  if (!agentDraft(props.draftId)) {
    onMount(() => {
      if (panel.handle.canGoBack()) {
        panel.handle.goBack();
      } else {
        panel.handle.close();
      }
    });
    return null;
  }

  return (
    <AgentCreatorView
      draftId={props.draftId}
      host={(parts) => (
        <>
          <SplitHeaderLeft>
            <HeaderIsland class="shrink">{parts.title}</HeaderIsland>
          </SplitHeaderLeft>
          <Show when={parts.actions}>
            <SplitHeaderRight>
              <HeaderIsland class="px-1">{parts.actions}</HeaderIsland>
            </SplitHeaderRight>
          </Show>
          <TeammateSidebarFrame>{parts.body}</TeammateSidebarFrame>
        </>
      )}
    />
  );
}

export function NewChannelBlockAdapter(props: BlockChannelProps) {
  const blockId = useBlockId();
  if (isAgentDraftId(blockId)) {
    return <AgentDraftBlock draftId={blockId} />;
  }
  if (isPendingDirectMessageId(blockId)) {
    return <PendingDirectMessageBlock pendingId={blockId} />;
  }
  return <ChannelBlockAdapter {...props} />;
}

function ChannelBlockAdapter(props: BlockChannelProps) {
  // Every other block gets its hotkey scope from `BlockContainer`, which the
  // channel block does not render — so set `blockHotkeyScopeSignal` here or
  // `useBlockEntityCommands` would register nothing at all. Commands go on
  // the split scope so they keep working while focus sits on split chrome
  // (header, toolbar, panel div) and across in-split navigation — same as
  // BlockContainer. The adapter requires a split panel, so unlike
  // BlockContainer it needs no fallback DOM scope of its own.
  const splitPanel = useSplitPanelOrThrow();
  // The layout context exists during construction; its global signal is set later.
  const splitLayout = useContext(SplitLayoutContext);
  blockHotkeyScopeSignal.set(splitPanel.splitHotkeyScope);
  const canAutofocusSplitContent = useCanAutofocusSplitContent();
  const { navigatedFromJK } = useNavigatedFromJK();
  // An inline preview (the Notifications list's) focuses the composer when
  // its host asks (Enter on the list's row), and hands Esc back to that list.
  const preview = useMaybePreviewPanel();
  const channelId = useBlockId();
  const conversationChannel = useChannel(channelId);
  useBlockEntityCommands({
    resolveEntity: () => {
      const channel = conversationChannel();
      if (!channel) return undefined;
      return buildEntityData({
        id: channelId,
        name: channel.name ?? 'New Channel',
        blockName: 'channel',
        ownerId: channel.ownerId,
        channelType: channel.channelType,
        teamId: channel.teamId ?? undefined,
      });
    },
  });
  const canCall = useChannelCanCall(channelId);
  const blockHandle = blockHandleSignal.get;
  const [searchParams, setSearchParams] = useSearchParams();
  const [routeSearch] = createSearchParams(channelsSearch);
  const routeTargetKey = () =>
    `${routeSearch.messageId}:${routeSearch.threadId}:${routeSearch.seek}`;

  const initialTargetMessageParams = (): ChannelTargetMessageParams => {
    if (routeSearch.messageId)
      return {
        [URL_PARAMS.message]: routeSearch.messageId,
        [URL_PARAMS.thread]: routeSearch.threadId || undefined,
      };
    const hasPropsTarget =
      props[URL_PARAMS.message] !== undefined ||
      props[URL_PARAMS.thread] !== undefined;
    if (hasPropsTarget) {
      return {
        [URL_PARAMS.message]: props[URL_PARAMS.message],
        [URL_PARAMS.thread]: props[URL_PARAMS.thread],
      };
    }
    const isSingleSplit = splitLayout?.manager.splits().length === 1;
    if (!isSingleSplit) return {};
    return {
      [URL_PARAMS.message]: searchParams[URL_PARAMS.message] as
        | string
        | undefined,
      [URL_PARAMS.thread]: searchParams[URL_PARAMS.thread] as
        | string
        | undefined,
    };
  };

  // Decide whether the user asked to auto-join the call (via ?join_call=true
  // deep link or programmatic open props) before creating signals so we
  // can land directly on the Call tab without flashing Messages first.
  const initialJoinIntent =
    parseCallJoinIntent(props[CHANNEL_URL_PARAMS.joinCall]) ??
    parseCallJoinIntent(searchParams[CHANNEL_URL_PARAMS.joinCall]);
  const wantsJoinCall = !!initialJoinIntent;

  const callCtx = useCallContextOptional();
  const hasActiveCallHere = !!(
    callCtx?.isInCall() && callCtx.activeChannelId() === channelId
  );
  const persistedChannelState = splitPanel.handle.currentEntryState()?.[
    CHANNEL_STATE_ENTRY_KEY
  ] as ChannelEntryStateSnapshot | undefined;

  const hasInitialTargetRequest = () => {
    if (routeSearch.messageId) return true;
    const hasPropsTarget =
      props[URL_PARAMS.message] !== undefined ||
      props[URL_PARAMS.thread] !== undefined;
    if (hasPropsTarget) return true;

    const isSingleSplit = splitLayout?.manager.splits().length === 1;
    if (!isSingleSplit) return false;

    return (
      searchParams[URL_PARAMS.message] !== undefined ||
      searchParams[URL_PARAMS.thread] !== undefined
    );
  };

  const opensCall =
    wantsJoinCall ||
    hasActiveCallHere ||
    isOpenCallTabRequested(props[CHANNEL_URL_PARAMS.openCallTab]) ||
    isOpenCallTabRequested(searchParams[CHANNEL_URL_PARAMS.openCallTab]);
  // Back and Forward return to where the reader left this entry. The entry
  // keeps the props it was first opened with, so its original target must
  // not win over the position captured when the reader left it.
  const returnsToCapturedPosition =
    !opensCall &&
    historyRestoreSnapshot(
      splitPanel.handle.lastNavigationCause(),
      persistedChannelState?.messages
    ) !== undefined;
  const shouldHydratePersistedChannelState =
    !opensCall && (returnsToCapturedPosition || !hasInitialTargetRequest());

  const [prejoinCallId, setPrejoinCallId] = createSignal(
    shouldHydratePersistedChannelState
      ? persistedChannelState?.prejoinCallId
      : undefined
  );
  const [activeTab, setActiveTabInternal] = createSignal<ChannelTabId>(
    initialChannelTab({
      wantsJoinCall,
      hasActiveCallHere,
      prejoinCallId: prejoinCallId(),
      persistedTab: shouldHydratePersistedChannelState
        ? persistedChannelState?.activeTab
        : undefined,
    })
  );
  createComputed(() => {
    if (
      conversationChannel()?.agentDm &&
      ['call', 'calls', 'participants'].includes(activeTab())
    )
      setActiveTabInternal(DEFAULT_CHANNEL_TAB);
  });
  const [pendingJoinCall, setPendingJoinCall] = createSignal(initialJoinIntent);

  // Navigation flows into the surface as state; the messages part navigates
  // whenever a fresh request lands, whether or not it was mounted at the time.
  const [targetRequest, setTargetRequest] = createSignal<
    ChannelTargetRequest | undefined
  >(
    returnsToCapturedPosition
      ? undefined
      : toChannelTargetRequest(initialTargetMessageParams())
  );
  let routeOwnsTarget = Boolean(routeSearch.messageId);
  let surfaceApi: ChannelSurfaceApi | undefined;

  const setActiveTab = (tab: ChannelTabId) => {
    setActiveTabInternal(
      conversationChannel()?.agentDm &&
        ['call', 'calls', 'participants'].includes(tab)
        ? DEFAULT_CHANNEL_TAB
        : normalizeChannelTab(tab, !!prejoinCallId())
    );
  };

  createEffect(
    on(
      () => [routeSearch.messageId, routeSearch.threadId, routeSearch.seek],
      () => {
        if (!routeSearch.messageId) {
          if (routeOwnsTarget) {
            routeOwnsTarget = false;
            setTargetRequest(undefined);
          }
          return;
        }
        routeOwnsTarget = true;
        // Back or Forward between two entries of this channel keeps the
        // reader where they are, not on the entry's original target. The
        // cause alone can't tell: a search carried into this pane after a
        // Back keeps it. A return lands on an entry left at this same route
        // target; a new request has a new entry or `seek`.
        const returned = splitPanel.handle.currentEntryState()?.[
          CHANNEL_STATE_ENTRY_KEY
        ] as ChannelEntryStateSnapshot | undefined;
        if (
          isHistoryNavigation(splitPanel.handle.lastNavigationCause()) &&
          returned?.routeTarget === routeTargetKey()
        )
          return;
        setActiveTab(DEFAULT_CHANNEL_TAB);
        setTargetRequest({
          kind: 'message',
          messageId: routeSearch.messageId,
          threadId: routeSearch.threadId || undefined,
        });
      },
      { defer: true }
    )
  );

  const botManagement = useChannelBotManagement({
    channelId,
    hotkeyScopeId: splitPanel.splitHotkeyScope,
    openParticipants: () => setActiveTab('participants'),
  });

  // CallContext: which channel has the Call tab selected (for isCallPage(), etc.).
  // `createComputed` (not `createEffect`) so this runs before paint and matches
  // `activeTab` on the first frame (e.g. deep-link opens on Call tab).
  createComputed(() => {
    if (!callCtx) return;
    const tab = activeTab();
    callCtx.syncCallPageTab(channelId, tab === 'call');
  });

  // Nav away unmounts this block without switching tabs first — clear stale ownership.
  onCleanup(() => {
    if (!callCtx) return;
    callCtx.syncCallPageTab(channelId, false);
  });

  // Once the auto-join attempt settles — joined, failed, or calls disabled —
  // replace the URL so the deep link cannot fire a second time. This used to
  // wait for the call to mount, which left `join_call=true` in the URL forever
  // when the join failed; a later reload then replayed the old action.
  // Consume both join and explicit-start intents once. Retrying a failed
  // join is the Call tab's "Try again", not a refresh.
  createComputed(() => {
    if (pendingJoinCall()) return;
    if (searchParams[CHANNEL_URL_PARAMS.joinCall] === undefined) return;
    setSearchParams(
      { [CHANNEL_URL_PARAMS.joinCall]: undefined },
      { replace: true }
    );
  });

  // Register on the block always — `goToLocationFromParams` used to live only
  // inside `onChannelReady` (Messages tab), so open-call from Attachments/etc. was a no-op.
  createMethodRegistration(blockHandle, {
    goToLocationFromParams: async (params: ChannelTargetMessageParams) => {
      // Store any message target first: a request that also opens the call tab
      // leaves it waiting for whenever the user returns to Messages.
      const target = toChannelTargetRequest(params);
      if (target) {
        routeOwnsTarget = false;
        setActiveTab(DEFAULT_CHANNEL_TAB);
        setTargetRequest(target);
      }

      if (isOpenCallTabRequested(params[CHANNEL_URL_PARAMS.openCallTab])) {
        const target = parseCallJoinIntent(
          params[CHANNEL_URL_PARAMS.openCallTab]
        );
        setPrejoinCallId(target?.kind === 'join' ? target.callId : undefined);
        setActiveTab(prejoinCallId() ? 'call' : getCallJoinTab());
        return;
      }

      const intent = parseCallJoinIntent(params[CHANNEL_URL_PARAMS.joinCall]);
      if (intent) {
        setPrejoinCallId(undefined);
        setActiveTab(getCallJoinTab());
        setPendingJoinCall(intent);
      }
    },
    goToLatest: async () => {
      routeOwnsTarget = false;
      setActiveTab(DEFAULT_CHANNEL_TAB);
      setTargetRequest({ kind: 'latest' });
    },
  });

  const disposeChannelStateCaptor = splitPanel.handle.registerEntryStateCaptor(
    CHANNEL_STATE_ENTRY_KEY,
    (): ChannelEntryStateSnapshot => ({
      activeTab: activeTab(),
      prejoinCallId: prejoinCallId(),
      messages: surfaceApi?.getMessagesStateSnapshot(),
      routeTarget: routeTargetKey(),
    })
  );
  onCleanup(disposeChannelStateCaptor);

  const initialMessagesStateSnapshot = () =>
    shouldHydratePersistedChannelState
      ? persistedChannelState?.messages
      : undefined;

  const teammate = useDmTeammate(() => channelId);

  return (
    <ChannelSurface
      channelId={channelId}
      targetRequest={targetRequest()}
      initialMessagesState={initialMessagesStateSnapshot()}
      ref={(api) => {
        surfaceApi = api;
      }}
    >
      <CallEventSync />
      <ChannelTabProvider activeTab={activeTab} setActiveTab={setActiveTab}>
        <ChannelCallAutoJoin
          canCall={canCall}
          channelId={channelId}
          pendingJoinCall={pendingJoinCall}
          onHandled={() => setPendingJoinCall(undefined)}
        />
        <TeammateSidebarProvider channelId={channelId} teammate={teammate()}>
          <TeammateSidebarFrame>
            <div
              class={cn(
                'h-full flex flex-col px-2 touch:px-0',
                // The channel block is full-frame on mobile (messages scroll
                // behind the chrome); the other tabs still need to start below
                // the status bar + floating header.
                activeTab() !== 'messages' &&
                  'touch:pt-(--mobile-content-inset-top)'
              )}
            >
              <div
                class="flex min-h-0 flex-1 flex-col"
                data-channel-tab-content
              >
                <Switch>
                  <Match when={activeTab() === 'messages'}>
                    <Suspense fallback={<ChannelLoading />}>
                      <TraceFlow name="channel.messages.view">
                        <ChannelMessages
                          autofocus={
                            (canAutofocusSplitContent && !navigatedFromJK()) ||
                            (preview?.focusRequest() ?? 0) > 0
                          }
                          composerFocusRequest={preview?.focusRequest()}
                          onEscapeToList={preview?.onEscapeToList}
                        />
                      </TraceFlow>
                    </Suspense>
                  </Match>
                  <Match when={activeTab() === 'attachments'}>
                    <TraceFlow name="channel.attachments.view">
                      <ChannelAttachmentsTab channelId={channelId} />
                    </TraceFlow>
                  </Match>
                  <Match when={activeTab() === 'calls' && ENABLE_CALLS}>
                    <TraceFlow name="channel.calls.view">
                      <ChannelCallsTab channelId={channelId} />
                    </TraceFlow>
                  </Match>
                  <Match when={activeTab() === 'participants'}>
                    <TraceFlow name="channel.participants.view">
                      <ChannelParticipantsTab
                        channelId={channelId}
                        onCreateBot={botManagement.openCreateBot}
                        inviteBotFocusRequest={botManagement.inviteFocusRequest()}
                        onOpenBot={botManagement.openBot}
                      />
                    </TraceFlow>
                  </Match>
                  <Match
                    when={
                      activeTab() === 'call' &&
                      canUseInlineCallTab(!!prejoinCallId())
                    }
                  >
                    <TraceFlow name="channel.call.view">
                      <ChannelCallTab
                        channelId={channelId}
                        callId={prejoinCallId()}
                        pendingJoin={() => !!pendingJoinCall()}
                      />
                    </TraceFlow>
                  </Match>
                </Switch>
              </div>
              <NewTop channelId={channelId} />
            </div>
          </TeammateSidebarFrame>
        </TeammateSidebarProvider>
      </ChannelTabProvider>
    </ChannelSurface>
  );
}
