import { useInlinePreviewLayout } from '@app/components/view-shell/use-inline-preview-layout';
import { DEFAULT_VIEW_SHELL_BREAKPOINT_THRESHOLDS } from '@app/components/view-shell/view-shell-layout';
import { AgentSessionProvider } from '@app/features/block-agent/agent-session-provider';
import { AgentComposer } from '@app/features/block-agent/component/AgentComposer';
import { AgentComposerRegion } from '@app/features/block-agent/component/AgentComposerRegion';
import { AgentConnections } from '@app/features/block-agent/component/AgentConnections';
import { AgentPreviewBanner } from '@app/features/block-agent/component/AgentPreviewBanner';
import { AgentPullRequestChip } from '@app/features/block-agent/component/AgentPullRequestChip';
import { AgentSessionReadMarker } from '@app/features/block-agent/component/AgentSessionReadMarker';
import { AgentTaskChip } from '@app/features/block-agent/component/AgentTaskChip';
import { ArchivedSessionFooter } from '@app/features/block-agent/component/ArchivedSessionFooter';
import {
  agentSessionFileOperations,
  agentSessionTitle,
  useAgentSessionHeader,
} from '@app/features/block-agent/component/agent-session-header';
import { useAutoArchiveFileOperations } from '@app/features/block-agent/component/auto-archive-file-operations';
import { StaleRuntimeCredentialNotice } from '@app/features/block-agent/component/StaleRuntimeCredentialNotice';
import { AgentSidePanelSections } from '@app/features/block-agent/component/sidepanel/AgentSidePanelSections';
import { Transcript } from '@app/features/block-agent/component/Transcript';
import { useAgentSession } from '@app/features/block-agent/context/AgentSessionContext';
import { createAgentRouteTarget } from '@app/features/block-agent/primitives/create-agent-route-target';
import { MobileAgentSessionHeader } from '@app/features/block-agent/views/mobile/redesigned-session-header/redesigned-session-header';
import { AgentChangesProvider } from '@app/features/changes/agent-session-changes';
import {
  ChangesHandoff,
  ChangesSplit,
  ChangesToggle,
  ReviewNotesDock,
} from '@app/features/changes/changes';
import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { SessionAgentRuntime } from '@app/features/runtime-sharing/views/SessionAgentRuntime';
import { ConnectorsOutageBanner } from '@app/features/settings/connections/outage-banner';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { SplitHeaderScope } from '@components/app/SplitHeaderScope';
import { SidePanel, useSidePanel } from '@components/app/side-panel';
import { SplitFileMenu } from '@components/app/split-layout/components/SplitFileMenu';
import {
  SplitTitleFileMenu,
  StaticSplitLabel,
} from '@components/app/split-layout/components/SplitLabel';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import {
  modelProvider,
  ProviderIcon,
} from '@core/component/AI/component/ProviderIcon';
import { EntityIcon } from '@core/component/EntityIcon';
import { LoadErrorPanel } from '@core/component/EntityLoadGate';
import { Permissions } from '@core/component/SharePermissions';
import { ShareTrigger } from '@core/component/TopBar/ShareButton';
import { useShareModal } from '@core/component/TopBar/shareModal';
import { enableAgentSessionActivity } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { createOpenTracker } from '@core/internal/open-tracker';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { openExternalUrl } from '@core/util/url';
import type { AgentSessionEntity } from '@entity';
import ShareIcon from '@icon/share.svg';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import type { NotificationSource } from '@notifications/notification-source';
import { isSessionArchived } from '@service-agent-harness/session-archive';
import { EmptyStatePanel } from '@ui';
import { type ParentProps, Show } from 'solid-js';
import { changeSessionArchiveState } from '../../block-agent/queries/change-session-archive-state';
import { ChatSessionInput } from './ChatComposer';
import { Topbar } from './Topbar';

function SessionClearance(
  props: ParentProps<{
    class: string;
    enabled: boolean;
    holdsPrompts?: boolean;
  }>
) {
  const sidePanel = useSidePanel();
  return (
    <div
      class={props.class}
      data-holds-prompts={props.holdsPrompts ? '' : undefined}
      style={{
        '--details-clearance': `${props.enabled && sidePanel?.isOpen() && !isTouchDevice() ? SidePanel.FLOATING_CLEARANCE_PX : 0}px`,
      }}
    >
      {props.children}
    </div>
  );
}

function SessionCommands(props: {
  entity: AgentSessionEntity;
  onDeleted: (sessionId: string) => void;
}) {
  const panel = useSplitPanelOrThrow();
  useBlockEntityCommands({
    id: props.entity.id,
    scopeId: panel.splitHotkeyScope,
    resolveEntity: () => props.entity,
    onDeleted: (entities) => {
      for (const entity of entities) {
        if (entity.type === 'agent_session') props.onDeleted(entity.id);
      }
    },
  });
  return null;
}

/** The session's own header on touch, the one its block shows. */
function SessionMobileHeader(props: {
  onDeleted: (sessionId: string) => void;
}) {
  const { metadata, session } = useAgentSession();
  const header = useAgentSessionHeader({
    session,
    title: () => metadata()?.title ?? undefined,
  });

  return (
    <MobileAgentSessionHeader
      session={session()}
      header={header}
      onDelete={props.onDeleted}
    />
  );
}

function SessionContent(props: {
  onDeleted: (sessionId: string) => void;
  notificationSource: NotificationSource;
}) {
  const {
    accessDenied,
    loadFailed,
    loadRetryable,
    metadata,
    retryLoad,
    session,
    sessionId,
    startupError,
    retryStartup,
  } = useAgentSession();
  const searchTarget = createAgentRouteTarget();
  const panel = useSplitPanelOrThrow();
  // A narrow touch pane hands the session to the agent block once measured,
  // and BlockLoader records that open; record here only where the pane stays.
  const paneStays = () =>
    !isTouchDevice() ||
    (panel.panelSize?.width ?? 0) >
      DEFAULT_VIEW_SHELL_BREAKPOINT_THRESHOLDS.narrow;
  createOpenTracker('agent', () =>
    paneStays() && session() ? sessionId() : undefined
  );
  const userId = useUserId();
  const activityFlag = useFeatureFlag(enableAgentSessionActivity);
  const persistentFloating = () => activityFlag().enabled;

  const title = () => agentSessionTitle(session(), metadata()?.title);
  const permissions = () =>
    session()?.ownerId === userId()
      ? Permissions.OWNER
      : session()?.canEdit
        ? Permissions.CAN_EDIT
        : Permissions.CAN_VIEW;
  const entity = (): AgentSessionEntity | undefined => {
    const current = session();
    const id = sessionId();
    if (!current || !id) return;
    return {
      type: 'agent_session',
      id,
      name: title(),
      archivedBy: current.archivedBy,
      archivedAt: current.archivedAt,
      ownerId: current.ownerId,
      botId: current.botId,
      status:
        current.status.kind === 'event'
          ? current.status.event
          : current.status.kind,
    };
  };
  const openShare = useShareModal(() => {
    const current = session();
    const id = sessionId();
    if (!current || !id) return;
    return {
      id,
      name: title(),
      owner: current.ownerId,
      itemType: 'agent_session',
      blockAlias: 'agent',
      userPermissions: permissions(),
    };
  });
  const setArchived = async () => {
    const id = sessionId();
    const current = session();
    if (!id || !current) return;
    await changeSessionArchiveState(id, !isSessionArchived(current));
  };
  const autoArchive = useAutoArchiveFileOperations({
    sessionId,
    enabled: () =>
      permissions() === Permissions.OWNER &&
      session() !== undefined &&
      !isSessionArchived(session()),
  });
  return (
    <>
      <AgentSessionReadMarker
        sessionId={!loadFailed() && session() ? sessionId() : undefined}
        active={panel.isPanelActive()}
        notificationSource={props.notificationSource}
      />
      <SidePanel.Root
        floating
        persistentFloating={persistentFloating()}
        defaultOpen={false}
        persistKey="agent"
      >
        {/* Touch shows the session's own header, as a standalone session
            does at phone width. */}
        <SplitHeaderScope.Root when={isTouchDevice()}>
          <Show
            when={isTouchDevice()}
            fallback={
              <Topbar
                title={title()}
                titleContent={
                  <>
                    <StaticSplitLabel
                      weight="normal"
                      label={title()}
                      icon={
                        <Show
                          when={modelProvider(
                            metadata()?.model ?? session()?.model
                          )}
                          fallback={
                            <EntityIcon
                              targetType="chat"
                              size="xs"
                              class="shrink-0"
                            />
                          }
                        >
                          <ProviderIcon
                            model={metadata()?.model ?? session()?.model}
                            class="size-4 shrink-0"
                          />
                        </Show>
                      }
                    />
                    <Show when={entity()}>
                      {(current) => (
                        <>
                          <SessionCommands
                            entity={current()}
                            onDeleted={props.onDeleted}
                          />
                          <SplitTitleFileMenu>
                            <SplitFileMenu
                              id={current().id}
                              itemType="agent_session"
                              entityKind="agent"
                              name={title()}
                              entity={current()}
                              permissions={permissions()}
                              onDelete={props.onDeleted}
                              ops={agentSessionFileOperations(
                                session(),
                                permissions(),
                                setArchived,
                                autoArchive()
                              )}
                              tools={[
                                {
                                  label: () => {
                                    const provider =
                                      session()?.external?.provider;
                                    return provider
                                      ? `Open in ${provider.charAt(0).toUpperCase()}${provider.slice(1)}`
                                      : 'Open externally';
                                  },
                                  icon: ArrowSquareOut,
                                  condition: () =>
                                    Boolean(session()?.external?.url),
                                  action: () => {
                                    const url = session()?.external?.url;
                                    if (url) openExternalUrl(url);
                                  },
                                },
                                {
                                  label: 'Share',
                                  icon: ShareIcon,
                                  action: openShare,
                                },
                              ]}
                            />
                          </SplitTitleFileMenu>
                        </>
                      )}
                    </Show>
                  </>
                }
              >
                <Show when={session()?.taskId}>
                  {(taskId) => <AgentTaskChip taskId={taskId()} />}
                </Show>
                <Show when={session()?.pullRequestUrl}>
                  {(url) => <AgentPullRequestChip url={url()} />}
                </Show>
                <Show when={sessionId()}>
                  {(id) => (
                    <ShareTrigger
                      onClick={openShare}
                      id={id()}
                      blockType="agent"
                      hotkeyScope={panel.splitHotkeyScope}
                    />
                  )}
                </Show>
                <ChangesToggle />
                <SidePanel.Toggle />
              </Topbar>
            }
          >
            <SplitHeaderScope.TopBar />
            <SessionMobileHeader onDeleted={props.onDeleted} />
            <Show when={entity()}>
              {(current) => (
                <SessionCommands
                  entity={current()}
                  onDeleted={props.onDeleted}
                />
              )}
            </Show>
          </Show>
          <div class="relative min-h-0 min-w-0 flex-1">
            <SidePanel.Layout
              headerToggle={false}
              floating
              persistentFloating={persistentFloating()}
            >
              <AgentSidePanelSections />
              <section
                class="page pane size-full min-w-0 @container/agent-session"
                data-active
                aria-label="Agent session"
              >
                <Show
                  when={!loadFailed()}
                  fallback={
                    <Show
                      when={startupError()}
                      fallback={
                        <Show
                          when={accessDenied()}
                          fallback={
                            <LoadErrorPanel
                              title="Unable to load this session"
                              onRetry={loadRetryable() ? retryLoad : undefined}
                            />
                          }
                        >
                          <EmptyStatePanel
                            centered
                            title="You don't have access to this session"
                            description="Ask a participant to share it with you."
                          />
                        </Show>
                      }
                    >
                      {(error) => (
                        <EmptyStatePanel
                          centered
                          title="The agent could not be started"
                          description={error()}
                          primaryAction={
                            retryStartup()
                              ? {
                                  label: 'Retry',
                                  onClick: () => retryStartup()?.(),
                                }
                              : undefined
                          }
                        />
                      )}
                    </Show>
                  }
                >
                  <AgentPreviewBanner />
                  <ConnectorsOutageBanner
                    dismissible
                    class="mx-4 mt-3 shrink-0"
                  />
                  <SessionClearance
                    enabled={persistentFloating()}
                    class="transcript-host @min-[900px]/agent-session:pr-(--details-clearance)"
                  >
                    <AgentConnections>
                      <Transcript searchTarget={searchTarget()} />
                    </AgentConnections>
                  </SessionClearance>
                  <AgentComposerRegion>
                    {/* The pane's last row on desktop, where the corner prompt sits. */}
                    <SessionClearance
                      enabled={persistentFloating()}
                      holdsPrompts={!isTouchDevice()}
                      class="flex w-full justify-center shrink-0 px-4 pb-2.5 pointer-events-auto touch:px-(--mobile-chrome-gutter) touch:pb-0 @min-[900px]/agent-session:pr-[max(16px,var(--details-clearance,0px))]"
                    >
                      <div class="composer-anchor mx-auto flex w-full max-w-[896px] flex-col gap-2">
                        <Show
                          when={!isSessionArchived(session())}
                          fallback={
                            <Show when={session()}>
                              {(current) => (
                                <ArchivedSessionFooter session={current()} />
                              )}
                            </Show>
                          }
                        >
                          <ChangesHandoff />
                          <ReviewNotesDock />
                          <StaleRuntimeCredentialNotice
                            stale={session()?.runtimeCredentialStale ?? false}
                          />
                          <Show when={session()?.botId}>
                            {(botId) => (
                              <SessionAgentRuntime
                                botId={botId()}
                                class="px-1"
                              />
                            )}
                          </Show>
                          <AgentComposer
                            autofocus={!searchTarget()}
                            input={ChatSessionInput}
                          />
                        </Show>
                      </div>
                    </SessionClearance>
                  </AgentComposerRegion>
                </Show>
              </section>
            </SidePanel.Layout>
          </div>
        </SplitHeaderScope.Root>
      </SidePanel.Root>
    </>
  );
}

/** A conversation opened in the workspace: its title row, transcript, and composer. */
export function AgentSessionPane(props: {
  id: string;
  notificationSource: NotificationSource;
  onSessionId: (sessionId: string) => void;
  onDeleted: (sessionId: string) => void;
}) {
  const inlinePreviewLayout = useInlinePreviewLayout();
  return (
    <>
      {/* Beside the list on a wide touch pane the session is part of the
          Agents view, which has no Back, so the dock stays its way out. */}
      <FloatRegion
        region="dock"
        priority={10}
        active={() => !inlinePreviewLayout()}
      />
      <AgentSessionProvider blockId={props.id} onSessionId={props.onSessionId}>
        <AgentChangesProvider>
          <ChangesSplit>
            <SessionContent
              onDeleted={props.onDeleted}
              notificationSource={props.notificationSource}
            />
          </ChangesSplit>
        </AgentChangesProvider>
      </AgentSessionProvider>
    </>
  );
}
