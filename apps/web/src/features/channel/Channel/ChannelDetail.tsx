import {
  type PriorityCollapser,
  useRegisterPriorityCollapseItem,
} from '@app/components/priority-collapse/createPriorityCollapser';
import {
  createPriorityCollapseController,
  PriorityCollapseOverflowSensor,
} from '@app/components/priority-collapse/PriorityCollapseOverflowSensor';
import { useViewTabHotkeys, ViewShell } from '@app/components/view-shell';
import { AccountManagerRequestButton } from '@app/features/account-manager/account-manager-request-button';
import { DmScreenButton } from '@app/features/agent-screen/dm-screen-button';
import {
  TeamAgentDmActivityLine,
  TeamAgentDmStatusChip,
} from '@app/features/settings/views/team-agent-dm-status';
import { useTeammateSidebar } from '@app/features/teammate-sidebar/context/teammate-sidebar';
import { useConversationName } from '@app/features/teammate-sidebar/primitives/conversation-name';
import { useHeaderScreenHarnessId } from '@app/features/teammate-sidebar/primitives/header-screen';
import { TeammateHeaderFace } from '@app/features/teammate-sidebar/views/teammate-header-face';
import {
  TeammateSidebarFrame,
  TeammateSidebarProvider,
  TeammateSidebarToggle,
  useDmTeammate,
} from '@app/features/teammate-sidebar/views/teammate-sidebar';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { t } from '@app/lib/i18n';
import { TraceFlow } from '@app/observability/flow';
import { ChannelAttachmentsTab } from '@channel/Attachments/ChannelAttachmentsTab';
import { useChannelBotManagement } from '@channel/Bots/use-channel-bot-management';
import { useCallContextOptional } from '@channel/Call/CallContext';
import { CallEventSync } from '@channel/Call/CallEventSync';
import { ChannelCallAutoJoin } from '@channel/Call/ChannelCallAutoJoin';
import { ChannelCallButton } from '@channel/Call/ChannelCallButton';
import { ChannelCallTab } from '@channel/Call/ChannelCallTab';
import type { CallJoinIntent } from '@channel/Call/call-lifecycle';
import { getCallJoinTab } from '@channel/Call/call-tabs';
import { useCall } from '@channel/Call/use-call';
import { ChannelCallsTab } from '@channel/Calls/ChannelCallsTab';
import { ChannelInviteButton } from '@channel/channel-invite-button';
import { ChannelTitleIcon } from '@channel/components/ChannelTopIcon';
import { ChannelParticipantsTab } from '@channel/Participants/ChannelParticipantsTab';
import { useGlobalBlockOrchestrator } from '@components/app/GlobalAppState';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { HeaderIsland } from '@components/app/split-layout/components/HeaderIsland';
import {
  splitRootScope,
  useSplitDisplayName,
  useSplitPanel,
  useSplitPanelOrThrow,
} from '@components/app/split-layout/layoutUtils';
import { ENABLE_CALLS } from '@core/constant/featureFlags';
import {
  useChannel,
  useChannelCanCall,
  useChannelName,
  useChannelType,
} from '@core/context/channels';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMethodRegistration } from '@core/orchestrator';
import { lazyNamed } from '@core/util/lazyNamed';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { ChannelType } from '@service-storage/generated/schemas/channelType';
import { Skeleton, Tabs } from '@ui';
import {
  type Accessor,
  children,
  createComputed,
  createSignal,
  type JSX,
  Match,
  on,
  onCleanup,
  onMount,
  Show,
  Suspense,
  Switch,
  untrack,
} from 'solid-js';
import {
  ActiveCallHeader,
  JoinableCallStatus,
} from '../Call/views/ActiveCallHeader';
import type { MessageTimelineStateSnapshot } from './Channel';
import { ChannelDetailLayout } from './ChannelDetailLayout';
import { ChannelDetailLoading, ChannelLoading } from './ChannelLoading';
import {
  ChannelMessages,
  ChannelSurface,
  type ChannelSurfaceApi,
  type ChannelTargetRequest,
  useChannelFind,
} from './ChannelSurface';
import { ChannelTabProvider, useChannelTab } from './ChannelTabContext';
import { ChannelLiveIndicators } from './ChannelTopBarLiveIndicators';
import { ChannelAskMacroButton } from './channel-ask-macro';
import { withChannelTabIcons } from './channel-tab-icons';
import { type ChannelTabId, DEFAULT_CHANNEL_TAB } from './channel-tabs';
import { historyRestoreSnapshot } from './history-restore';
import {
  isOpenCallTabRequested,
  parseCallJoinIntent,
  toChannelTargetRequest,
  URL_PARAMS,
} from './link';
import {
  canUseInlineCallTab,
  normalizeChannelTab,
  useChannelTabItems,
} from './use-channel-tab-items';

const CHANNEL_DETAIL_ENTRY_KEY = 'channel.detail';

/** The conversation's position, kept on its host's history entry. */
type ChannelDetailEntryState = {
  channelId: string;
  messages?: MessageTimelineStateSnapshot;
  /** The host's target when the reader left (`targetKey`). */
  targetKey?: string;
};

export type ChannelDetailContext = {
  channelId: string;
  name: Accessor<string>;
};

export type ChannelDetailProps = {
  channelId: string;
  /**
   * Navigation target, compared by value: a changed value re-navigates, a
   * re-derived equal value does not. A host that needs identity-request
   * semantics (re-issuing the same target navigates again) should compose
   * ChannelSurface directly.
   */
  target?: ChannelTargetRequest;
  /** Re-aim the current target without remounting the channel. */
  navigationRequest?: number | string;
  /** Name shown until the channel loads. */
  fallbackName?: string;
  /** Whether the composer grabs focus on mount. Defaults to false. */
  autofocus?: boolean;
  /** Focus the composer each time this changes after mount. */
  composerFocusRequest?: number;
  /**
   * Esc on the message list (the composer's Esc lands there) hands focus back
   * to the list this conversation was opened from. Returns whether it did.
   */
  onEscapeToList?: () => boolean;
  /** Render the host's header and register any host-specific breadcrumbs. */
  children: (context: ChannelDetailContext) => JSX.Element;
};

type ChannelDetailHeaderProps = {
  channelId: string;
  fallbackName?: string;
};

export function ChannelDetailTitle(props: ChannelDetailHeaderProps) {
  const channelName = useConversationName(props.channelId, props.fallbackName);

  return (
    <div class="ph-no-capture flex min-w-0 shrink items-center gap-2">
      <TeammateHeaderFace>
        <ChannelTitleIcon channelId={props.channelId} />
      </TeammateHeaderFace>
      <span class="truncate text-sm font-semibold">
        {channelName() ?? 'New Channel'}
      </span>
    </div>
  );
}

// Every channel host composes the top bar, so the menu's entity-action graph
// is a chunk of its own rather than weight in each of them.
const ChannelTitleMenu = lazyNamed(
  () => import('./ChannelTitleMenu'),
  'ChannelTitleMenu'
);
const ChannelTitleSheet = lazyNamed(
  () => import('./ChannelTitleMenu'),
  'ChannelTitleSheet'
);

/**
 * The channel's tab strip. Given the top bar's `collapser`, the strip
 * registers as its first item to give up space, dropping text labels for
 * icons when the bar overflows and taking them back as room returns.
 */
export function ChannelDetailTabs(props: {
  channelId: string;
  collapser?: PriorityCollapser;
}) {
  const { activeTab, setActiveTab } = useChannelTab();
  const tabs = useChannelTabItems(props.channelId);
  const isCollapsed = props.collapser
    ? useRegisterPriorityCollapseItem(props.collapser, {
        id: 'channel-tabs',
        priority: 1,
      })
    : () => false;
  const [tabsElement, setTabsElement] = createSignal<HTMLElement>();
  const panel = useSplitPanel();
  if (panel) {
    useViewTabHotkeys<ChannelTabId>({
      scopeId: splitRootScope(panel),
      enabled: panel.isPanelActive,
      tabs: tabsElement,
      ids: () => tabs().map((tab) => tab.value),
      activeId: activeTab,
      setActiveId: setActiveTab,
      label: (id) => tabs().find((tab) => tab.value === id)?.label ?? id,
    });
  }

  return (
    <Tabs
      ref={setTabsElement}
      aria-label="Channel sections"
      size="sm"
      touch="inset"
      class="shrink-0"
      options={isCollapsed() ? withChannelTabIcons(tabs()) : tabs()}
      iconOnly={isCollapsed()}
      value={activeTab()}
      onChange={setActiveTab}
    />
  );
}

export function ChannelDetailActions(
  props: ChannelDetailHeaderProps & {
    /** The top bar's: the agent's status chip yields before the title. */
    collapser?: PriorityCollapser;
  }
) {
  const channel = useChannel(props.channelId);
  const channelName = useConversationName(props.channelId, props.fallbackName);
  const channelType = useChannelType(props.channelId);
  const screenHarnessId = useHeaderScreenHarnessId(props.channelId);
  const teammateSidebar = useTeammateSidebar();
  const call = useCall(() => props.channelId);
  const { activeTab } = useChannelTab();
  // After the tabs and the agent's chip, the actions give up their labels,
  // before the title (and the avatar) would be cut.
  const labelsHidden = props.collapser
    ? useRegisterPriorityCollapseItem(props.collapser, {
        id: 'header-action-labels',
        priority: 3,
      })
    : () => false;

  return (
    <div
      class="header-actions group/header-labels ml-auto flex shrink-0 items-center gap-2 touch:gap-1"
      data-labels-hidden={labelsHidden() ? '' : undefined}
    >
      <Suspense fallback={null}>
        <ChannelLiveIndicators channelId={props.channelId} />
      </Suspense>
      <Show when={call.isInThisChannel()}>
        <Suspense fallback={null}>
          <ActiveCallHeader
            channelId={props.channelId}
            link={activeTab() === 'call'}
          />
        </Suspense>
      </Show>
      <Show
        when={!call.isInThisChannel() && ENABLE_CALLS && !channel()?.agentDm}
      >
        <Suspense fallback={null}>
          <JoinableCallStatus channelId={props.channelId} />
        </Suspense>
      </Show>
      <Show when={activeTab() !== 'call'}>
        <Suspense fallback={null}>
          <ChannelAskMacroButton
            channelId={props.channelId}
            fallbackName={props.fallbackName}
          />
        </Suspense>
      </Show>
      {/* A teammate's DM has it in its sidebar's Access pane instead. */}
      <Show
        when={
          channelType() === ChannelType.direct_message &&
          !teammateSidebar?.teammate()
        }
      >
        <Suspense fallback={null}>
          <AccountManagerRequestButton channelId={props.channelId} />
        </Suspense>
      </Show>
      <Show
        when={!isMobile() || activeTab() !== 'call' || !call.isInThisChannel()}
      >
        <Suspense fallback={null}>
          <ChannelInviteButton
            channelId={props.channelId}
            channelName={channelName() ?? 'New Channel'}
            channelType={channelType()}
          />
        </Suspense>
      </Show>
      <HeaderActionGroup label="Conversation actions">
        <Show when={screenHarnessId()}>
          {(harnessId) => (
            <Suspense fallback={null}>
              <DmScreenButton grouped harnessId={harnessId()} />
            </Suspense>
          )}
        </Show>
        <Show
          when={ENABLE_CALLS && !channel()?.agentDm && !call.isInThisChannel()}
        >
          <Suspense fallback={null}>
            <ChannelCallButton grouped channelId={props.channelId} />
          </Suspense>
        </Show>
      </HeaderActionGroup>
      {/* A teammate DM's side panel: its own button, framed like Call, right of it. */}
      <Show when={teammateSidebar?.teammate()}>
        <HeaderActionGroup label={t('teammateSidebar.panes')}>
          <TeammateSidebarToggle grouped />
        </HeaderActionGroup>
      </Show>
    </div>
  );
}

/**
 * Channel top bar: leading content and tabs share one priority-collapse row
 * so a narrow pane shrinks the tabs to icons before the title truncates.
 * `leading` replaces the default title (a host's breadcrumbs, say); the title
 * menu, tabs, and actions are the bar's own, identical for every host.
 */
function DesktopChannelDetailTopBar(
  props: ChannelDetailHeaderProps & { leading?: JSX.Element }
) {
  const collapse = createPriorityCollapseController();
  const find = useChannelFind();
  const channelType = useChannelType(props.channelId);

  return (
    <ViewShell.TopBar
      ref={collapse.setRow}
      class="@container/channel-header gap-3 py-0"
    >
      {/* Reserve room for the tab outline inside the clipped, measured region. */}
      <PriorityCollapseOverflowSensor
        controller={collapse}
        truncateAsLastResort
        class="relative h-full min-w-0 shrink overflow-hidden"
        contentClass="flex h-full items-center gap-3 not-touch:pr-1"
      >
        <div class="flex min-w-0 shrink items-center gap-1">
          <Suspense
            fallback={<Skeleton.Breadcrumb label="Loading conversation name" />}
          >
            <Show
              when={props.leading}
              fallback={
                <ChannelDetailTitle
                  channelId={props.channelId}
                  fallbackName={props.fallbackName}
                />
              }
            >
              {props.leading}
            </Show>
          </Suspense>
          <Suspense fallback={null}>
            <ChannelTitleMenu channelId={props.channelId} onFind={find} />
          </Suspense>
        </div>
        <Suspense fallback={null}>
          <ChannelDetailTabs
            channelId={props.channelId}
            collapser={collapse.collapser}
          />
        </Suspense>
        {/* An agent teammate's status line, right after the tabs. */}
        <Show when={channelType() === ChannelType.direct_message}>
          <Suspense fallback={null}>
            <TeamAgentDmStatusChip
              channelId={props.channelId}
              collapser={collapse.collapser}
            />
          </Suspense>
        </Show>
      </PriorityCollapseOverflowSensor>
      <Suspense fallback={null}>
        <ChannelDetailActions
          channelId={props.channelId}
          fallbackName={props.fallbackName}
          collapser={collapse.collapser}
        />
      </Suspense>
    </ViewShell.TopBar>
  );
}

function TouchChannelDetailTopBar(props: ChannelDetailHeaderProps) {
  const teammateSidebar = useTeammateSidebar();
  const channel = useChannel(props.channelId);
  const screenHarnessId = useHeaderScreenHarnessId(props.channelId);
  const channelName = useConversationName(props.channelId, props.fallbackName);
  const channelType = useChannelType(props.channelId);
  const call = useCall(() => props.channelId);
  const { activeTab, setActiveTab } = useChannelTab();
  const tabs = useChannelTabItems(props.channelId);
  const find = useChannelFind();

  return (
    <ViewShell.TopBar
      floating
      class="gap-2 py-0 touch:flex touch:h-10 touch:px-0 touch:py-0"
    >
      <HeaderIsland class="min-w-0 shrink px-1">
        <Suspense fallback={null}>
          <ChannelTitleSheet
            channelId={props.channelId}
            onFind={find}
            triggerProps={{
              class: 'min-w-0 max-w-full gap-2',
              'aria-label': 'Channel actions',
            }}
            views={{
              options: tabs(),
              value: activeTab(),
              onSelect: setActiveTab,
            }}
          >
            {/* An agent teammate's status line sits under its name. */}
            <span class="flex min-w-0 flex-col items-start">
              <ChannelDetailTitle
                channelId={props.channelId}
                fallbackName={props.fallbackName}
              />
              <Show when={channelType() === ChannelType.direct_message}>
                <Suspense fallback={null}>
                  <TeamAgentDmActivityLine channelId={props.channelId} />
                </Suspense>
              </Show>
            </span>
            <CaretDownIcon class="size-3 shrink-0" />
          </ChannelTitleSheet>
        </Suspense>
      </HeaderIsland>
      <div class="ml-auto flex shrink-0 items-center gap-2">
        <Suspense fallback={null}>
          <Show when={screenHarnessId()}>
            {(harnessId) => (
              <HeaderIsland class="px-1">
                <DmScreenButton harnessId={harnessId()} />
              </HeaderIsland>
            )}
          </Show>
        </Suspense>
        <Show
          when={ENABLE_CALLS && !channel()?.agentDm && !call.isInThisChannel()}
        >
          <HeaderIsland class="px-1">
            <Suspense fallback={null}>
              <ChannelCallButton channelId={props.channelId} />
            </Suspense>
          </HeaderIsland>
        </Show>
        {/* A teammate DM's side panel: its own island, right of Call. */}
        <Show when={teammateSidebar?.teammate()}>
          <HeaderIsland class="px-1">
            <TeammateSidebarToggle />
          </HeaderIsland>
        </Show>
        <Show when={activeTab() !== 'call' || !call.isInThisChannel()}>
          <HeaderIsland class="px-1">
            <Suspense fallback={null}>
              <ChannelInviteButton
                channelId={props.channelId}
                channelName={channelName() ?? 'New Channel'}
                channelType={channelType()}
              />
            </Suspense>
          </HeaderIsland>
        </Show>
      </div>
    </ViewShell.TopBar>
  );
}

export function ChannelDetailTopBar(
  props: ChannelDetailHeaderProps & { leading?: JSX.Element }
) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={<DesktopChannelDetailTopBar {...props} />}
    >
      <TouchChannelDetailTopBar {...props} />
    </Show>
  );
}

function ChannelDetailHeader(props: {
  render: ChannelDetailProps['children'];
  context: ChannelDetailContext;
}) {
  const resolved = children(() => props.render(props.context));
  return <>{resolved()}</>;
}

function ChannelDetailContent(props: ChannelDetailProps) {
  const panel = useSplitPanelOrThrow();
  const orchestrator = useGlobalBlockOrchestrator();
  const channelId = props.channelId;
  const conversationChannel = useChannel(channelId);
  const canCall = useChannelCanCall(channelId);
  const directoryName = useChannelName(channelId, props.fallbackName);
  // Above the sidebar's provider: a teammate DM's name is its teammate's.
  const teammate = useDmTeammate(() => channelId);
  const channelName = () => teammate()?.name ?? directoryName();
  useSplitDisplayName(() => channelName() ?? 'New Channel');
  const analytics = useAnalytics();
  // Keyed by channel id, so this counts one open per channel shown.
  onMount(() => {
    analytics.pageView('channel');
    analytics.track('open_entity', {
      entityType: 'channel',
      entityId: channelId,
    });
  });

  const requestFromTarget = (
    target: ChannelTargetRequest | undefined
  ): ChannelTargetRequest | undefined => (target ? { ...target } : undefined);

  const targetKey = () => {
    const target = props.target;
    const location = !target
      ? ''
      : target.kind === 'latest'
        ? 'latest'
        : `${target.messageId}:${target.threadId ?? ''}`;
    return `${location}:${props.navigationRequest ?? 0}`;
  };

  // Back or Forward returns to where the reader left this conversation, not
  // to the target its history entry was opened at. The host stays mounted
  // while its list switches conversations, so the captured state names its
  // channel and restores only into that one.
  const currentEntry = () =>
    untrack(() => panel.handle.currentEntryState())?.[
      CHANNEL_DETAIL_ENTRY_KEY
    ] as ChannelDetailEntryState | undefined;
  const capturedEntry = currentEntry();
  const restoredMessages = historyRestoreSnapshot(
    untrack(() => panel.handle.lastNavigationCause()),
    capturedEntry?.channelId === channelId ? capturedEntry.messages : undefined
  );
  let surfaceApi: ChannelSurfaceApi | undefined;
  onCleanup(
    panel.handle.registerEntryStateCaptor(
      CHANNEL_DETAIL_ENTRY_KEY,
      (): ChannelDetailEntryState => ({
        channelId,
        messages: surfaceApi?.getMessagesStateSnapshot(),
        targetKey: targetKey(),
      })
    )
  );

  // Back or Forward between two entries of this conversation changes only
  // the host's target. Returning lands on an entry the reader left at that
  // same target (a new request makes a new entry or `seek`), and keeps them
  // where they are instead of jumping to it.
  const returnsToEntryAt = (key: string) => {
    const entry = currentEntry();
    return entry?.channelId === channelId && entry.targetKey === key;
  };

  // The surface navigates on a fresh request object. The host's `target` is
  // value-semantic, so it only produces one when its value changes; a mention
  // chip or notification arriving through the block handle always does. A
  // restored position replaces the current target, and since `lastTargetKey`
  // starts at it, only a later change of target navigates.
  let lastTargetKey = targetKey();
  const [targetRequest, setTargetRequest] = createSignal<
    ChannelTargetRequest | undefined
  >(restoredMessages ? undefined : requestFromTarget(props.target));

  createComputed(() => {
    const key = targetKey();
    if (key === lastTargetKey) return;
    lastTargetKey = key;
    if (returnsToEntryAt(key)) return;
    setTargetRequest(requestFromTarget(props.target));
  });

  const callCtx = useCallContextOptional();
  // A channel that owns this client's active call opens on the Call tab, so
  // selecting it never hides the live call — the block adapter's rule.
  const hasActiveCallHere = !!(
    callCtx?.isInCall() && callCtx.activeChannelId() === channelId
  );
  const [activeTab, setActiveTabInternal] = createSignal<ChannelTabId>(
    normalizeChannelTab(hasActiveCallHere ? 'call' : DEFAULT_CHANNEL_TAB)
  );
  const [prejoinCallId, setPrejoinCallId] = createSignal<string>();
  const setActiveTab = (tab: ChannelTabId) => {
    setActiveTabInternal(
      conversationChannel()?.agentDm &&
        ['call', 'calls', 'participants'].includes(tab)
        ? DEFAULT_CHANNEL_TAB
        : normalizeChannelTab(tab, !!prejoinCallId())
    );
  };
  createComputed(() => {
    if (
      conversationChannel()?.agentDm &&
      ['call', 'calls', 'participants'].includes(activeTab())
    )
      setActiveTabInternal(DEFAULT_CHANNEL_TAB);
  });
  const [pendingJoinCall, setPendingJoinCall] = createSignal<CallJoinIntent>();

  // A new target within the already-mounted channel (a notification jump)
  // must land on the messages pane, whichever tab is open.
  createComputed(
    on(
      targetRequest,
      (request) => {
        if (request) setActiveTab(DEFAULT_CHANNEL_TAB);
      },
      { defer: true }
    )
  );

  // Mention chips, notifications, and call deep links aim an open channel
  // through its block handle; without one the click only activates the view.
  createComputed(() => {
    const handle = orchestrator.registerBlockHandle('channel', channelId);
    createMethodRegistration(() => handle, {
      goToLocationFromParams: async (params: Record<string, unknown>) => {
        // Store any message target first: a request that also opens the call
        // tab leaves it waiting for whenever the user returns to Messages.
        const request = toChannelTargetRequest(params);
        if (request) setTargetRequest(request);

        if (isOpenCallTabRequested(params[URL_PARAMS.openCallTab])) {
          const target = parseCallJoinIntent(params[URL_PARAMS.openCallTab]);
          setPrejoinCallId(target?.kind === 'join' ? target.callId : undefined);
          setActiveTab(prejoinCallId() ? 'call' : getCallJoinTab());
          return;
        }

        const intent = parseCallJoinIntent(params[URL_PARAMS.joinCall]);
        if (intent) {
          setPrejoinCallId(undefined);
          setActiveTab(getCallJoinTab());
          setPendingJoinCall(intent);
        }
      },
      goToLatest: async () => {
        setTargetRequest({ kind: 'latest' });
      },
    });
  });

  // CallContext: which channel has the Call tab selected (for isCallPage(), etc.).
  createComputed(() =>
    callCtx?.syncCallPageTab(channelId, activeTab() === 'call')
  );
  onCleanup(() => callCtx?.syncCallPageTab(channelId, false));

  const botManagement = useChannelBotManagement({
    channelId,
    hotkeyScopeId: panel.splitHotkeyScope,
    openParticipants: () => setActiveTab('participants'),
  });

  return (
    <ChannelSurface
      channelId={channelId}
      targetRequest={targetRequest()}
      initialMessagesState={restoredMessages}
      ref={(api) => {
        surfaceApi = api;
      }}
    >
      <Suspense fallback={null}>
        <CallEventSync />
      </Suspense>
      <ChannelTabProvider activeTab={activeTab} setActiveTab={setActiveTab}>
        <Suspense fallback={null}>
          <ChannelCallAutoJoin
            canCall={canCall}
            channelId={channelId}
            pendingJoinCall={pendingJoinCall}
            onHandled={() => setPendingJoinCall(undefined)}
          />
        </Suspense>
        <TeammateSidebarProvider channelId={channelId} teammate={teammate()}>
          <TeammateSidebarFrame>
            <ChannelDetailLayout
              scrollBehindHeader={activeTab() === 'messages'}
              header={
                <Suspense
                  fallback={
                    <div class="flex h-12 shrink-0 items-center px-3">
                      <Skeleton.Breadcrumb label="Loading conversation name" />
                    </div>
                  }
                >
                  <ChannelDetailHeader
                    render={props.children}
                    context={{
                      channelId,
                      name: () => channelName() ?? 'New Channel',
                    }}
                  />
                </Suspense>
              }
            >
              <Switch>
                <Match when={activeTab() === 'messages'}>
                  <Suspense fallback={<ChannelLoading />}>
                    <TraceFlow name="channel.messages.view">
                      <ChannelMessages
                        autofocus={props.autofocus ?? false}
                        composerFocusRequest={props.composerFocusRequest}
                        onEscapeToList={props.onEscapeToList}
                      />
                    </TraceFlow>
                  </Suspense>
                </Match>
                <Match when={activeTab() === 'attachments'}>
                  <Suspense
                    fallback={
                      <Skeleton.List
                        label="Loading attachments"
                        variant="entity"
                        count={6}
                        class="p-2"
                      />
                    }
                  >
                    <TraceFlow name="channel.attachments.view">
                      <ChannelAttachmentsTab channelId={channelId} />
                    </TraceFlow>
                  </Suspense>
                </Match>
                <Match when={activeTab() === 'calls' && ENABLE_CALLS}>
                  <Suspense
                    fallback={
                      <Skeleton.List
                        label="Loading calls"
                        variant="entity"
                        count={6}
                        class="p-2"
                      />
                    }
                  >
                    <TraceFlow name="channel.calls.view">
                      <ChannelCallsTab channelId={channelId} />
                    </TraceFlow>
                  </Suspense>
                </Match>
                <Match when={activeTab() === 'participants'}>
                  <Suspense
                    fallback={
                      <Skeleton.List
                        label="Loading participants"
                        variant="entity"
                        count={6}
                        class="p-2"
                      />
                    }
                  >
                    <TraceFlow name="channel.participants.view">
                      <ChannelParticipantsTab
                        channelId={channelId}
                        onCreateBot={botManagement.openCreateBot}
                        inviteBotFocusRequest={botManagement.inviteFocusRequest()}
                        onOpenBot={botManagement.openBot}
                      />
                    </TraceFlow>
                  </Suspense>
                </Match>
                <Match
                  when={
                    activeTab() === 'call' &&
                    canUseInlineCallTab(!!prejoinCallId())
                  }
                >
                  <Suspense
                    fallback={
                      <Skeleton.Media
                        label="Loading call"
                        aspect="16/9"
                        class="p-4"
                      />
                    }
                  >
                    <TraceFlow name="channel.call.view">
                      <ChannelCallTab
                        channelId={channelId}
                        callId={prejoinCallId()}
                        pendingJoin={() => !!pendingJoinCall()}
                      />
                    </TraceFlow>
                  </Suspense>
                </Match>
              </Switch>
            </ChannelDetailLayout>
          </TeammateSidebarFrame>
        </TeammateSidebarProvider>
      </ChannelTabProvider>
    </ChannelSurface>
  );
}

/**
 * Channel body and per-channel tab state. Hosts compose the top bar from the
 * exported header parts through the children callback.
 *
 * Keys its content by channel id so switching channels remounts the timeline.
 * Hosts pass a reactive `channelId` and never key their own render.
 */
export function ChannelDetail(props: ChannelDetailProps) {
  return (
    <Show when={props.channelId} keyed>
      {(channelId) => (
        <Suspense fallback={<ChannelDetailLoading />}>
          <ChannelDetailContent {...props} channelId={channelId} />
        </Suspense>
      )}
    </Show>
  );
}
