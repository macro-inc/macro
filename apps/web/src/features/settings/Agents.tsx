import { useOpenAgentDm } from '@app/features/agent-dms/open-agent-dm';
import {
  type AgentChoice,
  type AgentPermissionsLink,
  AgentPermissionsPanel,
  applyNewAgentPolicy,
  defaultNewAgentPermissions,
  hasPermissionsPolicy,
  MACRO_IDS,
  type NewAgentPermissions,
  NewAgentPermissionsSection,
  newAgentPolicyCall,
  refreshAgentPolicies,
  sameAgent as samePolicyAgent,
  useAgentPermissionsSearchLink,
} from '@app/features/agent-permissions';
import {
  type AgentKind,
  isCoderHarness,
  isMacroHarness,
} from '@app/features/agents-view/core/agent-kind';
import { AGENTS_TOUR } from '@app/features/agents-view/tour';
import { t } from '@app/lib/i18n';
import { useSplitBackInterceptor } from '@components/app/split-layout/back-interceptor';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { ModelCatalogPicker } from '@core/component/AI/component/input/ModelCatalogPicker';
import {
  currentModelId,
  MODEL_PRETTYNAME,
  Model,
} from '@core/component/AI/constant/model';
import {
  catalogModelLabel,
  modelLabel,
} from '@core/component/AI/constant/model-label';
import { toast } from '@core/component/Toast/Toast';
import { ENABLE_AGENT_DMS } from '@core/constant/featureFlags';
import {
  MACRO_AGENT_BOT_ID,
  MACRO_HARNESS_NAME,
} from '@core/constant/macroAgent';
import { MACRO_NEW_BOT_ID } from '@core/constant/macroNew';
import { useChannelDirectory } from '@core/context/channels';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import MacroLogo from '@icon/macro-logo.svg';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import ChatIcon from '@icon/system/regular/chat-circle.svg';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import AgentIcon from '@icon/system/regular/sparkle.svg';
import TerminalIcon from '@icon/system/regular/terminal-window.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import UploadIcon from '@icon/system/regular/upload-simple.svg';
import CursorIcon from '@icon/wide-cursor-ide.svg';
import {
  removeAgentApiKey,
  saveAgentApiKey,
  useAgentApiKeyQuery,
} from '@queries/agents/agent-api-key';
import {
  type AgentWithHarnessId,
  type CreateAgentParams,
  useAgentsQuery,
  useCreateAgentMutation,
  useDeleteAgentMutation,
  useUpdateAgentMutation,
} from '@queries/agents/agents';
import { useUploadAgentAvatarMutation } from '@queries/agents/avatar';
import {
  type AgentModelTarget,
  buildAgentModelTargets,
  useAgentModelsQueries,
} from '@queries/agents/models';
import { useCursorApiKeyStatusQuery } from '@queries/auth/cursor-api-key';
import { useConnectors } from '@queries/connectors';
import {
  invalidateHarnesses,
  useHarnessesQuery,
  useRunnableHarnessesQuery,
} from '@queries/harnesses/harnesses';
import {
  useCurrentTeamQuery,
  useIsTeamAdmin,
  useIsTeamOwner,
} from '@queries/team/teams';
import type { AgentModelDto } from '@service-agent-harness/generated/schemas/agentModelDto';
import type { AgentMcpServer } from '@service-storage/generated/schemas/agentMcpServer';
import type { AgentMcpServers } from '@service-storage/generated/schemas/agentMcpServers';
import { useSearchParams } from '@solidjs/router';
import { ApiKeyInput, Avatar, Button, cn, Dialog, Panel } from '@ui';
import { tourTarget } from '@ui/components/Tour';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  Match,
  on,
  Show,
  Switch,
  untrack,
} from 'solid-js';
import { botAssignableChannelOptions } from '../channel/Bots/botChannelOptions';
import { canDeleteBot, canManageAgent } from '../channel/Bots/botPermissions';
import { ChannelMultiSelect } from '../channel/Bots/ChannelMultiSelect';
import { integrationMcp } from './agentMcpServers';
import {
  agentSettingsRequest,
  consumeAgentSettingsRequest,
} from './agentSettingsState';
import { ConnectorAppPicker } from './ConnectorAppPicker';
import { CursorConnectPage } from './CursorConnectPage';
import { AgentSetupStrips } from './components/agent-setup-strips';
import { AutoArchiveSetting } from './components/auto-archive-setting';
import { CodingPreferencesSetting } from './components/coding-preferences-setting';
import { ConversationDefaultsSetting } from './components/conversation-defaults-setting';
import { AgentInstructionsEditor } from './components/instructions-editor';
import { SettingsSelect } from './components/settings-select';
import {
  SettingsRowsSkeleton,
  SettingsSelectSkeleton,
} from './components/settings-skeletons';
import { WhereItRunsOption } from './components/where-it-runs-option';
import {
  ComputerWhereItRuns,
  RunOnComputerRow,
} from './computers/views/agent-computer-entry';
import {
  type ApiKeyProvider,
  apiKeyProviderName,
  apiKeyProviderOf,
} from './core/agent-api-key';
import { runtimeServesTeam } from './core/agent-team-runtime';
import {
  ChoiceRow,
  SettingsCard,
  SettingsPage,
  SettingsSection,
  SettingsSurface,
} from './primitives';
import { RuntimePairingPage } from './RuntimePairingPage';

type AgentShare = 'Private' | 'Team';

/** What the Agents page needs to show agent permissions. */
export type AgentPermissionsSettings = {
  enabled: () => boolean;
  /** "← Back to conversation" after a chat's "Edit permissions" link. */
  backToConversation: (returnTo: string) => void;
};
type ChannelMode = 'all' | 'selected';

type AgentSummary = {
  id: string;
  name: string;
  tag: string;
  avatarUrl?: string;
  instructions: string;
  /** "In Macro", "In Cursor", … for the row's subtitle. */
  whereItRuns: string;
  defaultModel: string;
  channelSummary: string;
  share: AgentShare;
  persistedAgent?: AgentWithHarnessId;
  editable?: boolean;
};

type ConnectedHarness = {
  id: string;
  name: string;
  kind: 'builtin' | 'macrod';
  allowPermissionBypass: boolean;
  /** The teams a machine is shared with; empty for built-in runtimes. */
  teamIds: readonly string[];
  target: AgentModelTarget;
  connected?: boolean;
  /** A team's Macro computer rather than a machine someone paired. */
  computer?: boolean;
};

type ChannelOption = ReturnType<typeof botAssignableChannelOptions>[number];

/** The model id a runtime lists for its own default choice (Claude Code's). */
const DEFAULT_HARNESS_MODEL = 'default';

const IN_MEMORY_HARNESS: ConnectedHarness = {
  id: 'in-memory',
  name: MACRO_HARNESS_NAME,
  kind: 'builtin',
  allowPermissionBypass: true,
  teamIds: [],
  target: { harness: 'in-memory' },
};

/** Macro's own row, its labels in the interface language. */
function macroAgentSummary(): AgentSummary {
  return {
    id: MACRO_AGENT_BOT_ID,
    name: 'Macro',
    tag: 'macro',
    instructions: '',
    whereItRuns: t('settingsAgents.inMacro'),
    defaultModel: MODEL_PRETTYNAME[Model.sonnet55],
    channelSummary: t('settingsAgents.allChannels'),
    share: 'Team',
  };
}

/** Whether two ids name the same agent's permissions (Macro has two). */
function sameAgent(a: string, b: string): boolean {
  return samePolicyAgent(a, b, MACRO_IDS);
}

/** A row as the permissions settings show it (followable agents). */
function agentChoice(agent: AgentSummary): AgentChoice {
  return {
    id: agent.id,
    name: agent.name,
    tag: agent.tag,
    subtitle: [
      shareLabel(agent.share),
      agent.whereItRuns,
      agent.defaultModel,
      agent.channelSummary,
    ].join(' · '),
    ...(agent.avatarUrl ? { avatarUrl: agent.avatarUrl } : {}),
    ...(agent.id === MACRO_AGENT_BOT_ID ? { macro: true } : {}),
  };
}

function shareLabel(share: AgentShare): string {
  return share === 'Team'
    ? t('settingsAgents.shareTeam')
    : t('settingsAgents.sharePrivate');
}

/** Settings page for viewing and creating persistent agents. */
export function Agents(props: {
  createKind?: AgentKind;
  onCloseCreate?: () => void;
  onCursor: () => void;
  onSetUpRuntime: () => void;
  onManageRuntimes: () => void;
  /**
   * Agent permissions (`enable-agent-permissions`), wired by the settings
   * surface; absent means off.
   */
  permissions?: AgentPermissionsSettings;
}) {
  const agentDm = ENABLE_AGENT_DMS ? useOpenAgentDm() : undefined;
  const messageAgent = (id: string) =>
    agentDm?.open(id === MACRO_AGENT_BOT_ID ? MACRO_NEW_BOT_ID : id);
  const agentList = tourTarget(AGENTS_TOUR.agentList);
  // A create request already waiting opens the form on first render, so the
  // list never flashes before it.
  const pendingCreate = untrack(agentSettingsRequest);
  const [creating, setCreating] = createSignal(
    pendingCreate?.type === 'create'
  );
  // A machine chosen elsewhere, such as a Macro computer just set up.
  const [createHarnessId, setCreateHarnessId] = createSignal(
    pendingCreate?.type === 'create' ? pendingCreate.harnessId : undefined
  );
  const [searchParams, setSearchParams] = useSearchParams();
  const creatingFromLink = () => searchParams.createAgent === 'true';
  const closeCreateAgent = () => {
    setCreating(false);
    setCreateHarnessId(undefined);
    setEditingAgent(undefined);
    setDeletingAgent(undefined);
    props.onCloseCreate?.();
    if (creatingFromLink()) {
      setSearchParams({ createAgent: undefined }, { replace: true });
    }
  };
  const [editingAgent, setEditingAgent] = createSignal<AgentWithHarnessId>();
  const [deletingAgent, setDeletingAgent] = createSignal<AgentWithHarnessId>();
  const permissionsFlag = () => props.permissions?.enabled() ?? false;
  // The agent whose permissions are expanded under its row, and the
  // conversation a link came from ("← Back to conversation").
  const [permissionsFor, setPermissionsFor] = createSignal<{
    agentId: string;
    /** Set when a link opened it, so the row scrolls into view. */
    fromLink?: number;
  }>();
  const [returnTo, setReturnTo] = createSignal<string>();
  const permissionsLink = useAgentPermissionsSearchLink();
  let linkCount = 0;
  const openPermissionsLink = (link: AgentPermissionsLink) => {
    setCreating(false);
    setEditingAgent(undefined);
    setPermissionsFor({ agentId: link.agentId, fromLink: ++linkCount });
    setReturnTo(link.returnTo);
  };
  const permissionsOpen = (agentId: string) => {
    const open = permissionsFor();
    return (
      permissionsFlag() &&
      open !== undefined &&
      sameAgent(open.agentId, agentId)
    );
  };
  const togglePermissions = (agentId: string) =>
    setPermissionsFor((open) =>
      open && sameAgent(open.agentId, agentId) ? undefined : { agentId }
    );
  const channelDirectory = useChannelDirectory();
  const currentUserId = useUserId();
  const agentsQuery = useAgentsQuery();
  const createAgentMutation = useCreateAgentMutation();
  const deleteAgentMutation = useDeleteAgentMutation();
  const updateAgentMutation = useUpdateAgentMutation();
  const currentTeamQuery = useCurrentTeamQuery();
  const isTeamOwner = useIsTeamOwner();
  const isTeamAdmin = useIsTeamAdmin();
  const cursorStatus = useCursorApiKeyStatusQuery();
  const cursorConnected = () =>
    cursorStatus.isSuccess ? cursorStatus.data.registered : false;
  const harnessesQuery = useRunnableHarnessesQuery();
  // Every runtime, agent teammates' computers included: an agent on one is
  // the teammate, which has no permissions policy.
  const allHarnessesQuery = useHarnessesQuery();
  const holdsPolicy = (agent: AgentSummary) =>
    hasPermissionsPolicy(
      agent.persistedAgent?.harness_id,
      allHarnessesQuery.isSuccess ? allHarnessesQuery.data : undefined
    );
  const connectedHarnesses = (): readonly ConnectedHarness[] => {
    const harnesses = harnessesQuery.isSuccess ? harnessesQuery.data : [];
    return buildAgentModelTargets(cursorConnected(), harnesses).map(
      (target) => {
        if (target.harness === 'in-memory') return IN_MEMORY_HARNESS;
        if (target.harness === 'cursor') {
          return {
            id: 'cursor',
            name: 'Cursor',
            kind: 'builtin',
            allowPermissionBypass: true,
            teamIds: [],
            target,
          };
        }

        const harness = harnesses.find(
          (candidate) => candidate.id === target.harnessId
        );
        if (harness?.computer_id) {
          // A computer away is turned off; its agents start once it is on.
          return {
            id: harness.id,
            name: [
              harness.name,
              harness.connected ? undefined : t('computers.stopped'),
            ]
              .filter(Boolean)
              .join(' · '),
            kind: 'macrod',
            allowPermissionBypass: harness.allow_permission_bypass ?? false,
            teamIds: harness.shared_team_ids,
            target,
            connected: harness.connected,
            computer: true,
          };
        }
        return {
          id: target.harnessId ?? '',
          // Offline runtimes stay selectable: binding an agent to a machine
          // that is turned off is normal, and the label says what to expect.
          name: [
            harness?.name ?? 'macrod',
            harness?.shared_team_ids.length
              ? t('settingsAgents.teamMachine')
              : undefined,
            harness && !harness.connected
              ? t('settingsAgents.offline')
              : undefined,
          ]
            .filter(Boolean)
            .join(' · '),
          kind: 'macrod',
          allowPermissionBypass: harness?.allow_permission_bypass ?? false,
          teamIds: harness?.shared_team_ids ?? [],
          target,
          connected: harness?.connected,
        };
      }
    );
  };
  const channelOptions = createMemo(() =>
    botAssignableChannelOptions(channelDirectory.channels())
  );
  const currentTeamId = () =>
    currentTeamQuery.isSuccess ? currentTeamQuery.data?.team.id : undefined;
  const canShareWithTeam = () => currentTeamId() !== undefined;
  const isAgentCreator = (agent: AgentWithHarnessId) =>
    agent.bot.created_by === currentUserId();
  const canMakePrivate = (agent: AgentWithHarnessId) =>
    agent.bot.owner?.type !== 'team' || isAgentCreator(agent);
  const canDeleteAgent = (agent: AgentWithHarnessId) =>
    canDeleteBot(
      agent.bot,
      currentUserId(),
      currentTeamId(),
      isTeamOwner(),
      isTeamAdmin()
    );
  const managedAgents = () =>
    (agentsQuery.isSuccess ? agentsQuery.data : []).filter((agent) =>
      canManageAgent(agent.bot, currentUserId(), currentTeamId())
    );
  // Only a runtime's own catalog says which model its `default` resolves to,
  // so load the catalogs of runtimes that have an agent on `default`.
  const defaultModelHarnesses = createMemo(() =>
    connectedHarnesses().filter((harness) =>
      managedAgents().some(
        (agent) =>
          agent.default_model === DEFAULT_HARNESS_MODEL &&
          (agent.harness_id ?? agent.harness) === harness.id
      )
    )
  );
  const defaultModelQueries = useAgentModelsQueries(() =>
    defaultModelHarnesses().map((harness) => harness.target)
  );
  const catalogFor = (harnessId: string) => {
    const index = defaultModelHarnesses().findIndex(
      (harness) => harness.id === harnessId
    );
    const query = index >= 0 ? defaultModelQueries[index] : undefined;
    return query?.isSuccess && query.data.status === 'available'
      ? query.data.models
      : [];
  };
  const agents = createMemo(() =>
    managedAgents().map((agent) =>
      summarizeAgent(agent, connectedHarnesses(), channelOptions(), catalogFor)
    )
  );
  const teamAgents = createMemo(() => [
    macroAgentSummary(),
    ...agents().filter((agent) => agent.share === 'Team'),
  ]);
  const privateAgents = createMemo(() =>
    agents().filter((agent) => agent.share === 'Private')
  );
  const agentChoices = createMemo(() =>
    [...teamAgents(), ...privateAgents()].filter(holdsPolicy).map(agentChoice)
  );

  createEffect(
    on(agentSettingsRequest, (request) => {
      if (request?.type !== 'create') return;
      setEditingAgent(undefined);
      setCreateHarnessId(request.harnessId);
      setCreating(true);
      consumeAgentSettingsRequest(request.id);
    })
  );

  // Opened from an agent's user card: wait for the list, then show that
  // agent's editor if it is one the viewer manages.
  createEffect(
    on([agentSettingsRequest, () => agentsQuery.isPending], ([request]) => {
      if (request?.type !== 'edit' || agentsQuery.isPending) return;
      const agent = agents().find(
        (candidate) => candidate.id === request.agentId
      );
      if (agent?.editable && agent.persistedAgent) {
        setCreating(false);
        setEditingAgent(agent.persistedAgent);
      }
      consumeAgentSettingsRequest(request.id);
    })
  );

  // "Edit permissions" from a conversation: the settings URL on desktop,
  // the request signal on the phone's settings sheet. Waits for the flag (a
  // loading flag is not off).
  createEffect(
    on([permissionsLink, permissionsFlag], ([link, enabled]) => {
      if (link && enabled) openPermissionsLink(link);
    })
  );
  createEffect(
    on([agentSettingsRequest, permissionsFlag], ([request, enabled]) => {
      if (request?.type !== 'permissions' || !enabled) return;
      consumeAgentSettingsRequest(request.id);
      openPermissionsLink(request);
    })
  );

  const createAgent = async (agent: CreateAgentParams) => {
    try {
      const created = await createAgentMutation.mutateAsync(agent);
      return created.bot.id;
    } catch {
      toast.failure(t('settingsAgents.createFailed'));
      return undefined;
    }
  };

  const updateAgent = async (agent: CreateAgentParams) => {
    const current = editingAgent();
    if (!current) return undefined;

    try {
      await updateAgentMutation.mutateAsync({
        ...agent,
        agentId: current.bot.id,
        ...(current.bot.description
          ? { description: current.bot.description }
          : {}),
      });
      return current.bot.id;
    } catch {
      toast.failure(t('settingsAgents.updateFailed'));
      return undefined;
    }
  };

  const deleteAgent = async () => {
    const current = deletingAgent();
    if (!current) return;

    try {
      await deleteAgentMutation.mutateAsync({
        agentId: current.bot.id,
        channelIds: current.channel_ids,
      });
      setDeletingAgent(undefined);
      if (editingAgent()?.bot.id === current.bot.id) setEditingAgent(undefined);
      toast.success(t('settingsAgents.deleted'));
    } catch {
      toast.failure(t('settingsAgents.deleteFailed'));
    }
  };

  return (
    <>
      <Show
        when={
          !creating() &&
          !creatingFromLink() &&
          !props.createKind &&
          !editingAgent()
        }
      >
        <SettingsPage
          title={t('settingsAgents.title')}
          description={t('settingsAgents.description')}
          {...(permissionsFlag() && returnTo()
            ? {
                onBack: () =>
                  props.permissions?.backToConversation(returnTo() ?? ''),
                backLabel: t('agentPermissions.backToConversation'),
              }
            : {})}
        >
          <ConversationDefaultsSetting
            onConnect={(agent) =>
              agent.harness === 'cursor'
                ? props.onCursor()
                : props.onManageRuntimes()
            }
            onCreate={() => setCreating(true)}
          />
          <AgentSetupStrips
            onCursor={props.onCursor}
            onSetUpRuntime={props.onSetUpRuntime}
            onManageRuntimes={props.onManageRuntimes}
          />
          <section ref={agentList} aria-label={t('settingsAgents.yourAgents')}>
            <SettingsSurface class="flex flex-col gap-2 p-5 touch:p-4">
              <div class="flex flex-wrap items-start justify-between gap-3">
                <div class="flex min-w-0 flex-col gap-0.5">
                  <h2 class="text-base font-medium text-ink">
                    {t('settingsAgents.yourAgents')}
                  </h2>
                  <p class="text-sm leading-relaxed text-ink/60">
                    {t('settingsAgents.yourAgentsDescription')}
                  </p>
                </div>
                <Button
                  variant="primary"
                  size="sm"
                  onClick={() => setCreating(true)}
                >
                  <PlusIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
                  {t('settingsAgents.addAgent')}
                </Button>
              </div>
              <SettingsCard>
                <For each={[...teamAgents(), ...privateAgents()]}>
                  {(agent) => (
                    <AgentRow
                      agent={agent}
                      permissions={
                        permissionsFlag() &&
                        (agent.id === MACRO_AGENT_BOT_ID || agent.editable) &&
                        holdsPolicy(agent)
                          ? {
                              open: permissionsOpen(agent.id),
                              fromLink: permissionsOpen(agent.id)
                                ? permissionsFor()?.fromLink
                                : undefined,
                              onToggle: () => togglePermissions(agent.id),
                            }
                          : undefined
                      }
                      onMessage={
                        agentDm
                          ? () =>
                              fireAndForget(
                                messageAgent(agent.id),
                                'agent-settings'
                              )
                          : undefined
                      }
                      messagePending={agentDm?.pending()}
                      onEdit={
                        agent.editable && agent.persistedAgent
                          ? () => setEditingAgent(agent.persistedAgent)
                          : undefined
                      }
                      onDelete={
                        agent.persistedAgent &&
                        canDeleteAgent(agent.persistedAgent)
                          ? () => setDeletingAgent(agent.persistedAgent)
                          : undefined
                      }
                    >
                      <AgentPermissionsPanel
                        agent={agentChoice(agent)}
                        candidates={agentChoices()}
                      />
                    </AgentRow>
                  )}
                </For>
                <RunOnComputerRow />
                <Show when={agentsQuery.isPending}>
                  <SettingsRowsSkeleton
                    label={t('settingsAgents.loadingAgents')}
                    count={2}
                    leading="avatar"
                    control="none"
                  />
                </Show>
                <Show when={agentsQuery.isError}>
                  <p class="px-6 py-4 text-xs text-negative">
                    {t('settingsAgents.loadAgentsFailed')}
                  </p>
                </Show>
              </SettingsCard>
            </SettingsSurface>
          </section>

          <CodingPreferencesSetting />
          <AutoArchiveSetting />
        </SettingsPage>
      </Show>

      <Show keyed when={props.createKind ?? (creating() || creatingFromLink())}>
        <AgentEditorPage
          initialKind={props.createKind}
          initialHarnessId={createHarnessId()}
          permissionCandidates={permissionsFlag() ? agentChoices() : undefined}
          connectedHarnesses={connectedHarnesses()}
          currentTeamId={currentTeamId()}
          canShareWithTeam={canShareWithTeam()}
          canMakePrivate
          pending={createAgentMutation.isPending}
          onClose={closeCreateAgent}
          onSave={createAgent}
        />
      </Show>
      <Show when={!props.createKind && editingAgent()} keyed>
        {(agent) => (
          <AgentEditorPage
            agent={agent}
            connectedHarnesses={connectedHarnesses()}
            currentTeamId={currentTeamId()}
            canShareWithTeam={canShareWithTeam()}
            canMakePrivate={canMakePrivate(agent)}
            pending={updateAgentMutation.isPending}
            onClose={() => setEditingAgent(undefined)}
            onSave={updateAgent}
            onDelete={
              canDeleteAgent(agent) ? () => setDeletingAgent(agent) : undefined
            }
          />
        )}
      </Show>
      <Show when={!props.createKind && deletingAgent()} keyed>
        {(agent) => (
          <AgentDeleteDialog
            agentName={agent.bot.name}
            pending={deleteAgentMutation.isPending}
            onClose={() => setDeletingAgent(undefined)}
            onConfirm={() => fireAndForget(deleteAgent(), 'agent-settings')}
          />
        )}
      </Show>
    </>
  );
}

function summarizeAgent(
  agent: AgentWithHarnessId,
  harnesses: readonly ConnectedHarness[],
  channels: readonly ChannelOption[],
  catalogFor: (harnessId: string) => readonly AgentModelDto[]
): AgentSummary {
  const harnessKey = agent.harness_id ?? agent.harness;
  const harness = harnesses.find((option) => option.id === harnessKey);
  const selectedChannelNames = channels
    .filter((channel) => agent.channel_ids.includes(channel.id))
    .map((channel) => `#${channel.name}`);
  const channelSummary =
    agent.channel_scope === 'all'
      ? t('settingsAgents.allChannels')
      : selectedChannelNames.length > 0
        ? selectedChannelNames.join(', ')
        : t('settingsAgents.selectedChannels', {
            count: agent.channel_ids.length,
          });

  return {
    id: agent.bot.id,
    name: agent.bot.name,
    tag: agent.bot.handle,
    avatarUrl: agent.bot.avatar_url ?? undefined,
    instructions: agent.instructions,
    whereItRuns: whereItRunsLabel(harnessKey, harness),
    defaultModel:
      agent.default_model === DEFAULT_HARNESS_MODEL
        ? catalogModelLabel(agent.default_model, catalogFor(harnessKey))
        : (MODEL_PRETTYNAME[savedModelId(agent) as Model] ??
          savedModelId(agent)),
    channelSummary,
    share: agent.bot.owner?.type === 'team' ? 'Team' : 'Private',
    persistedAgent: agent,
    editable: true,
  };
}

/** An agent's saved model. A Macro agent saved on a retired model runs on its
 * replacement, so it is shown and edited as that replacement. */
function savedModelId(agent: AgentWithHarnessId): string {
  const harness = agent.harness_id ?? agent.harness;
  return isMacroHarness(harness)
    ? currentModelId(agent.default_model)
    : agent.default_model;
}

function whereItRunsLabel(id: string, harness?: ConnectedHarness): string {
  if (id === 'in-memory') return t('settingsAgents.inMacro');
  if (id === 'cursor') return t('settingsAgents.inCursor');
  // Any other id is a registered macrod harness uuid; if it is not in the
  // connected list any more, the harness has been removed.
  if (harness?.computer)
    return `${t('computers.onComputer')} · ${harness.name}`;
  return harness
    ? t('settingsAgents.onYourMachineNamed', { machine: harness.name })
    : t('settingsAgents.disconnectedMachine');
}

function AgentRow(props: {
  agent: AgentSummary;
  onEdit?: () => void;
  onDelete?: () => void;
  onMessage?: () => void;
  messagePending?: boolean;
  /** Behind `enable-agent-permissions`: the Permissions button. */
  permissions?: {
    open: boolean;
    /** Changes each time a link opens this row, to bring it into view. */
    fromLink?: number;
    onToggle: () => void;
  };
  /** The expanded permissions, shown while `permissions.open`. */
  children?: JSX.Element;
}) {
  let rowRef: HTMLDivElement | undefined;
  createEffect(
    on(
      () => props.permissions?.fromLink,
      (fromLink) => {
        // Bring a linked row into view only when it is off screen, so the
        // page's "Back to conversation" stays visible above Macro's row.
        if (fromLink === undefined) return;
        requestAnimationFrame(() => {
          const row = rowRef?.firstElementChild;
          if (
            !row ||
            row.getBoundingClientRect().bottom <= window.innerHeight
          ) {
            return;
          }
          row.scrollIntoView({ block: 'center', behavior: 'smooth' });
        });
      }
    )
  );
  const panelId = () => `agent-permissions-${props.agent.id}`;
  return (
    <div ref={rowRef}>
      <div
        class={cn(
          'flex items-center gap-4 px-6 py-4 mobile:items-start touch:px-4',
          // Phones put the actions on their own line under the name.
          props.permissions && 'mobile:flex-wrap'
        )}
      >
        <AgentAvatar agent={props.agent} />
        <div class="min-w-0 flex-1">
          <div class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
            <span class="truncate text-sm font-medium text-ink">
              {props.agent.name}
            </span>
            <span class="truncate text-xs text-ink-extra-muted">
              @{props.agent.tag}
            </span>
            <span class="shrink-0 rounded-full border border-edge-muted px-2 py-0.5 text-xxs font-medium uppercase text-ink-extra-muted">
              {shareLabel(props.agent.share)}
            </span>
          </div>
          <p class="mt-0.5 text-xs text-ink-extra-muted">
            {props.agent.whereItRuns} · {props.agent.defaultModel} ·{' '}
            {props.agent.channelSummary}
          </p>
        </div>
        <div
          class={cn(
            'flex shrink-0 items-center gap-1',
            props.permissions &&
              'mobile:basis-full mobile:flex-wrap mobile:justify-end'
          )}
        >
          <Show when={props.onMessage}>
            {(onMessage) => (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={props.messagePending}
                aria-label={t('settingsAgents.messageAgent', {
                  name: props.agent.name,
                })}
                onClick={onMessage()}
              >
                <ChatIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
                {t('settingsAgents.message')}
              </Button>
            )}
          </Show>
          <Show when={props.permissions}>
            {(permissions) => (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                aria-expanded={permissions().open}
                aria-controls={panelId()}
                aria-label={
                  permissions().open
                    ? t('agentPermissions.hidePermissions', {
                        name: props.agent.name,
                      })
                    : t('agentPermissions.showPermissions', {
                        name: props.agent.name,
                      })
                }
                onClick={() => permissions().onToggle()}
              >
                {t('agentPermissions.permissions')}
                <CaretDownIcon
                  class={cn(
                    'size-3 touch:size-6 shrink-0 pointer-events-none transition-transform motion-reduce:transition-none',
                    permissions().open && 'rotate-180'
                  )}
                />
              </Button>
            )}
          </Show>
          <Show when={props.onEdit}>
            {(onEdit) => (
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                aria-label={t('settingsAgents.editAgentNamed', {
                  name: props.agent.name,
                })}
                onClick={onEdit()}
              >
                <PencilIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
              </Button>
            )}
          </Show>
          <Show when={props.onDelete}>
            {(onDelete) => (
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                class="text-negative"
                aria-label={t('settingsAgents.deleteAgentNamed', {
                  name: props.agent.name,
                })}
                onClick={onDelete()}
              >
                <TrashIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
              </Button>
            )}
          </Show>
        </div>
      </div>
      <Show when={props.permissions?.open}>
        <div id={panelId()} class="px-6 pb-5 pl-20 touch:px-4">
          {props.children}
        </div>
      </Show>
    </div>
  );
}

function AgentAvatar(props: { agent: AgentSummary }) {
  return (
    <Avatar size="lg" class="bg-surface text-accent ring ring-edge-muted">
      <Show
        when={props.agent.avatarUrl}
        fallback={
          <Avatar.Fallback>
            <Show
              when={props.agent.id === MACRO_AGENT_BOT_ID}
              fallback={<AgentIcon class="size-5" />}
            >
              <MacroLogo class="size-5" />
            </Show>
          </Avatar.Fallback>
        }
      >
        {(avatarUrl) => (
          <Avatar.Image
            src={avatarUrl()}
            alt={t('settingsAgents.avatarOf', { name: props.agent.name })}
          />
        )}
      </Show>
    </Avatar>
  );
}

function AgentDeleteDialog(props: {
  agentName: string;
  pending: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !props.pending && props.onClose()}
      position="center"
      visibleScrim
      class="w-[min(480px,calc(100vw-16px))]"
    >
      <Panel depth={2} class="rounded-xl text-ink">
        <Panel.Header class="px-5 py-3">
          <Dialog.Title class="text-sm font-semibold">
            {t('settingsAgents.deleteTitle', { name: props.agentName })}
          </Dialog.Title>
        </Panel.Header>
        <Panel.Body class="p-5">
          <Dialog.Description class="text-sm leading-5 text-ink-muted">
            {t('settingsAgents.deleteDescription')}
          </Dialog.Description>
        </Panel.Body>
        <Panel.Footer class="justify-end gap-2 px-5 py-3">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            disabled={props.pending}
            onClick={props.onClose}
          >
            {t('common.cancel')}
          </Button>
          <Button
            type="button"
            variant="secondary"
            size="sm"
            disabled={props.pending}
            onClick={props.onConfirm}
          >
            <TrashIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
            {props.pending
              ? t('settingsAgents.deleting')
              : t('settingsAgents.deleteAgent')}
          </Button>
        </Panel.Footer>
      </Panel>
    </Dialog>
  );
}

function AgentEditorPage(props: {
  initialKind?: AgentKind;
  /** The machine a new agent starts on under Where it runs. */
  initialHarnessId?: string;
  /**
   * Agents a new one may take its permissions from; set only behind
   * `enable-agent-permissions`, which also shows the Permissions section.
   */
  permissionCandidates?: readonly AgentChoice[];
  agent?: AgentWithHarnessId;
  connectedHarnesses: readonly ConnectedHarness[];
  currentTeamId?: string;
  canShareWithTeam: boolean;
  canMakePrivate: boolean;
  pending: boolean;
  onClose: () => void;
  /** Saves the agent, resolving to its id, or `undefined` when it failed. */
  onSave: (agent: CreateAgentParams) => Promise<string | undefined>;
  onDelete?: () => void;
}) {
  const [name, setName] = createSignal(props.agent?.bot.name ?? '');
  const [tag, setTag] = createSignal(props.agent?.bot.handle ?? '');
  const [tagEdited, setTagEdited] = createSignal(props.agent !== undefined);
  const [avatarUrl, setAvatarUrl] = createSignal<string | undefined>(
    props.agent?.bot.avatar_url ?? undefined
  );
  const uploadAvatar = useUploadAgentAvatarMutation();
  const [uploadingAvatar, setUploadingAvatar] = createSignal(false);
  const busy = () => props.pending || uploadingAvatar();
  const [instructions, setInstructions] = createSignal(
    props.agent?.instructions ?? ''
  );
  const [harnessId, setHarnessId] = createSignal(
    props.agent?.harness_id ??
      props.agent?.harness ??
      props.initialHarnessId ??
      (props.initialKind === 'coder'
        ? props.connectedHarnesses.find((harness) =>
            isCoderHarness(harness.kind === 'macrod' ? 'macrod' : harness.id)
          )?.id
        : undefined) ??
      props.connectedHarnesses[0]?.id ??
      ''
  );
  const modelQueries = useAgentModelsQueries(() =>
    props.connectedHarnesses.map((harness) => harness.target)
  );
  const selectedHarness = () =>
    props.connectedHarnesses.find((harness) => harness.id === harnessId());
  const modelQueryForHarness = (id: string) => {
    const index = props.connectedHarnesses.findIndex(
      (harness) => harness.id === id
    );
    return index >= 0 ? modelQueries[index] : undefined;
  };
  const modelDataForHarness = (id: string) => {
    const query = modelQueryForHarness(id);
    return query?.isSuccess ? query.data : undefined;
  };
  const preferredModelId = (id: string) => {
    const data = modelDataForHarness(id);
    if (data?.status === 'unsupported') return DEFAULT_HARNESS_MODEL;
    if (data?.status !== 'available') return '';
    const current = data.currentModel;
    if (
      current &&
      (data.models.length === 0 ||
        data.models.some((model) => model.id === current))
    ) {
      return current;
    }
    return data.models[0]?.id ?? '';
  };
  const [defaultModelId, setDefaultModelId] = createSignal(
    props.agent ? savedModelId(props.agent) : ''
  );
  const selectedDefaultModelId = () =>
    defaultModelId() || preferredModelId(harnessId());
  const selectedModelQuery = () => modelQueryForHarness(harnessId());
  const selectedModelData = () => modelDataForHarness(harnessId());
  const selectedModelOptions = () => {
    const data = selectedModelData();
    if (data?.status !== 'available') return [];

    const selected = selectedDefaultModelId();
    const saved = props.agent;
    const savedModel =
      saved !== undefined &&
      savedModelId(saved) === selected &&
      (saved.harness_id ?? saved.harness) === harnessId();
    if (
      selected.length === 0 ||
      data.models.some((model) => model.id === selected)
    ) {
      return data.models;
    }
    return [
      ...data.models,
      {
        id: selected,
        name: savedModel
          ? t('settingsAgents.savedModelUnavailable', { model: selected })
          : t('settingsAgents.modelUnavailable', { model: selected }),
        description: undefined,
        group: undefined,
      },
    ];
  };
  const selectedCatalogOptions = () =>
    selectedModelOptions().map((model) => ({
      id: model.id,
      // The built-in runtime reports slugs as names; other runtimes name
      // their own models.
      label:
        harnessId() === IN_MEMORY_HARNESS.id ||
        model.id === DEFAULT_HARNESS_MODEL
          ? modelLabel(model.id, model.name, model.description)
          : model.name,
      description: model.description ?? undefined,
      group: model.group ?? undefined,
    }));
  const [channelMode, setChannelMode] = createSignal<ChannelMode>(
    props.agent?.channel_scope ?? 'all'
  );
  const [selectedChannelIds, setSelectedChannelIds] = createSignal<string[]>(
    props.agent?.channel_ids ?? []
  );
  const [share, setShare] = createSignal<AgentShare>(
    props.agent?.bot.owner?.type === 'team' ? 'Team' : 'Private'
  );
  // The team a Team agent belongs to: its current one, or the viewer's.
  const teamOwnerId = () => {
    const currentOwner = props.agent?.bot.owner;
    return currentOwner?.type === 'team'
      ? currentOwner.team_id
      : props.currentTeamId;
  };
  const harnessServesTeam = () =>
    runtimeServesTeam(selectedHarness(), teamOwnerId());
  const canShareOnHarness = () => props.canShareWithTeam && harnessServesTeam();
  const connections = useConnectors();
  const [mcp, setMcp] = createSignal<AgentMcpServers>(
    integrationMcp(props.agent?.mcp)
  );
  const selectedMcpServers = (): AgentMcpServer[] => {
    const current = mcp();
    return current.scope === 'selected' ? current.servers : [];
  };
  // Picks survive a round trip through "Use my connected apps", so toggling
  // the radio to compare does not throw the list away.
  let rememberedMcpServers: AgentMcpServer[] = selectedMcpServers();
  const setMcpScope = (scope: AgentMcpServers['scope']) => {
    if (scope === 'selected') {
      setMcp({ scope: 'selected', servers: rememberedMcpServers });
    } else {
      rememberedMcpServers = selectedMcpServers();
      setMcp({ scope: 'owner_connections' });
    }
  };
  const setSelectedMcpServers = (servers: AgentMcpServer[]) => {
    rememberedMcpServers = servers;
    setMcp({ scope: 'selected', servers });
  };
  // A Macro computer is the team's own sandbox, so its agents bypass
  // permission prompts unless someone chooses otherwise.
  const [autoAcceptPick, setAutoAcceptChoice] = createSignal<boolean>();
  const autoAcceptChoice = () =>
    autoAcceptPick() ??
    (props.agent
      ? props.agent.auto_accept_permissions === true
      : selectedHarness()?.computer === true);
  const allowPermissionBypass = () =>
    selectedHarness()?.allowPermissionBypass === true;
  const autoAcceptPermissions = () =>
    selectedHarness()?.kind === 'builtin' ||
    (allowPermissionBypass() && autoAcceptChoice());
  // The saved choice, or none: an agent that never chose follows its
  // harness, so a fresh form and a re-picked runtime both start from there.
  const [codingChoice, setCodingChoice] = createSignal<boolean | undefined>(
    props.agent?.is_coding ??
      (props.initialKind ? props.initialKind === 'coder' : undefined)
  );
  const harnessCodes = () => {
    const harness = selectedHarness();
    return isCoderHarness(harness?.kind === 'macrod' ? 'macrod' : harness?.id);
  };
  const isCoding = () => codingChoice() ?? harnessCodes();
  let avatarInputRef: HTMLInputElement | undefined;
  let pageContentRef: HTMLDivElement | undefined;

  const [setup, setSetup] = createSignal<'cursor' | 'pairing'>();
  const [advancedOpen, setAdvancedOpen] = createSignal(false);
  const [permissionsChoice, setPermissionsChoice] =
    createSignal<NewAgentPermissions>(defaultNewAgentPermissions());
  const permissionCandidates = () =>
    props.agent ? undefined : props.permissionCandidates;
  // Once the agent exists: follow the chosen agent, or fill its own policy.
  const savePermissions = async (agentId: string) => {
    if (!permissionCandidates()) return;
    const call = newAgentPolicyCall(agentId, permissionsChoice(), MACRO_IDS);
    if (!call) return;
    const saved = await applyNewAgentPolicy(call);
    if (!saved) toast.failure(t('agentPermissions.newAgentSaveFailed'));
    await refreshAgentPolicies();
  };
  const cursorHarness = () =>
    props.connectedHarnesses.find((harness) => harness.id === 'cursor');
  const macrodHarnesses = () =>
    props.connectedHarnesses.filter(
      (harness) => harness.kind === 'macrod' && !harness.computer
    );
  const computerHarnesses = () =>
    props.connectedHarnesses.filter((harness) => harness.computer);
  // Back from a setup guide, land on what was just set up.
  // Desktop setup of this computer hands back the runtime it connected,
  // which the harness list may not show yet.
  const finishSetup = (connectedHarnessId?: string) => {
    const finished = setup();
    setSetup(undefined);
    if (finished === 'pairing' && connectedHarnessId) {
      fireAndForget(invalidateHarnesses(), 'agent-editor.machine-setup');
      handleHarnessChange(connectedHarnessId);
      return;
    }
    const ready =
      finished === 'cursor' ? cursorHarness() : macrodHarnesses()[0];
    if (ready) handleHarnessChange(ready.id);
  };
  const advancedSummary = () =>
    [
      isCoding()
        ? t('settingsAgents.codingAgent')
        : t('settingsAgents.chatAgent'),
      channelMode() === 'all'
        ? t('settingsAgents.allChannels')
        : t('settingsAgents.channelCount', {
            count: selectedChannelIds().length,
          }),
      mcp().scope === 'owner_connections'
        ? t('settingsAgents.yourConnectedApps')
        : t('settingsAgents.selectedApps', {
            count: selectedMcpServers().length,
          }),
    ].join(' · ');
  const modelsFailedText = () => {
    const machine = selectedHarness()?.name;
    return machine
      ? t('settingsAgents.loadModelsFailed', { machine })
      : t('settingsAgents.loadModelsFailedThisMachine');
  };
  const retryModelsLabel = () => {
    const machine = selectedHarness()?.name;
    return machine
      ? t('settingsAgents.retryModels', { machine })
      : t('settingsAgents.retryModelsThisMachine');
  };
  const modelPicker = () => (
    <div class="flex min-w-0 flex-col gap-1.5">
      <span class="text-xs font-medium text-ink-muted">
        {t('settingsAgents.model')}
      </span>
      <Show
        when={selectedModelQuery()}
        fallback={
          <p class="settings-input text-ink-muted">
            {t('settingsAgents.modelDiscoveryUnavailable')}
          </p>
        }
        keyed
      >
        {(query) => (
          <Show
            when={!query.isPending}
            fallback={
              <SettingsSelectSkeleton
                label={t('settingsAgents.loadingModels')}
              />
            }
          >
            <Show
              when={!query.isError}
              fallback={
                <Show
                  when={
                    !computerHarnesses().some(
                      (harness) => harness.id === harnessId()
                    )
                  }
                  fallback={
                    // A status line, not a field: it wraps on a phone
                    // instead of spilling out of an input's fixed height.
                    <p class="flex min-h-9 not-touch:min-h-8 items-center text-sm text-ink-muted">
                      {t('computers.modelsWhenOn')}
                    </p>
                  }
                >
                  <div class="flex items-center gap-2">
                    <p class="min-w-0 flex-1 text-xs text-negative">
                      {modelsFailedText()}
                    </p>
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      aria-label={retryModelsLabel()}
                      onClick={() =>
                        fireAndForget(query.refetch(), 'agent-settings')
                      }
                    >
                      {t('common.retry')}
                    </Button>
                  </div>
                </Show>
              }
            >
              <Show
                when={selectedModelData()?.status === 'available'}
                fallback={
                  <p class="settings-input text-ink-muted">
                    {t('settingsAgents.modelSelectionUnsupported')}
                  </p>
                }
              >
                <Show
                  when={selectedModelOptions().length > 0}
                  fallback={
                    <p class="settings-input text-ink-muted">
                      {t('settingsAgents.noModels')}
                    </p>
                  }
                >
                  <ModelCatalogPicker
                    value={selectedDefaultModelId()}
                    options={selectedCatalogOptions()}
                    onSelect={setDefaultModelId}
                    ariaLabel={t('settingsAgents.defaultModel')}
                    triggerClass="w-full justify-between"
                    contentClass="overflow-hidden"
                    placement="bottom-start"
                  />
                </Show>
              </Show>
            </Show>
          </Show>
        )}
      </Show>
    </div>
  );
  const modelField = () => <div class="max-w-[280px]">{modelPicker()}</div>;

  // An agent that runs in Macro on an Anthropic or OpenAI model can run on
  // its own API key instead of Macro usage. The key is write-only: a saved
  // one shows masked, and is replaced by typing a new one.
  const apiKey = useAgentApiKeyQuery(() => props.agent?.bot.id);
  const [apiKeyDraft, setApiKeyDraft] = createSignal('');
  const [removingApiKey, setRemovingApiKey] = createSignal(false);
  const keyProvider = () =>
    harnessId() === IN_MEMORY_HARNESS.id
      ? apiKeyProviderOf(selectedDefaultModelId())
      : undefined;
  // A new agent has no id yet, so its query stays disabled; read the data
  // only once it has loaded, or the editor would suspend on it.
  const apiKeyData = () => (apiKey.isSuccess ? apiKey.data : undefined);
  const savedApiKey = () =>
    removingApiKey() ? undefined : (apiKeyData()?.key ?? undefined);
  const apiKeyLocked = () => apiKeyData()?.planAllows === false;
  const apiKeyHelp = (provider: ApiKeyProvider) => {
    const saved = savedApiKey();
    if (apiKeyLocked())
      return saved
        ? t('settingsAgents.apiKeyPlanLockedSaved')
        : t('settingsAgents.apiKeyPlanLocked');
    if (saved && saved.provider !== provider.id)
      return t('settingsAgents.apiKeyOtherProvider', {
        provider: apiKeyProviderName(saved.provider),
      });
    return t('settingsAgents.apiKeyBills', { provider: provider.name });
  };
  // Optional, so it stays a one-line offer until asked for or already set.
  const [apiKeyOpen, setApiKeyOpen] = createSignal(false);
  const apiKeyShown = () =>
    apiKeyOpen() || savedApiKey() !== undefined || apiKeyDraft().length > 0;
  const apiKeyField = () => (
    <Show when={keyProvider()}>
      {(provider) => (
        <Show
          when={apiKeyShown()}
          fallback={
            <div class="flex max-w-[420px] items-center justify-between gap-3">
              <div class="min-w-0">
                <div class="text-xs font-medium text-ink-muted">
                  {t('settingsAgents.apiKeyLabel', {
                    provider: provider().name,
                  })}{' '}
                  <span class="whitespace-nowrap font-normal text-ink-extra-muted">
                    {t('settingsAgents.optional')}
                  </span>
                </div>
                <p class="mt-0.5 text-xs text-ink-extra-muted">
                  {apiKeyLocked()
                    ? apiKeyHelp(provider())
                    : t('settingsAgents.apiKeyOffer')}
                </p>
              </div>
              <Show when={!apiKeyLocked()}>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  class="shrink-0 text-ink"
                  disabled={busy()}
                  onClick={() => setApiKeyOpen(true)}
                >
                  {t('settingsAgents.addKey')}
                </Button>
              </Show>
            </div>
          }
        >
          <div class="flex max-w-[420px] flex-col gap-1.5">
            <span class="text-xs font-medium text-ink-muted">
              {t('settingsAgents.apiKeyLabel', { provider: provider().name })}{' '}
              <span class="whitespace-nowrap font-normal text-ink-extra-muted">
                {t('settingsAgents.optional')}
              </span>
            </span>
            <div class="flex min-w-0 items-center gap-2">
              <ApiKeyInput
                aria-label={t('settingsAgents.apiKeyLabel', {
                  provider: provider().name,
                })}
                class="flex-1"
                prefix={provider().prefix}
                saved={savedApiKey()?.provider === provider().id}
                disabled={busy() || apiKeyLocked()}
                value={apiKeyDraft()}
                onValueChange={setApiKeyDraft}
              />
              <Show
                when={savedApiKey()}
                fallback={
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-label={t('settingsAgents.cancelApiKey')}
                    disabled={busy()}
                    onClick={() => {
                      setApiKeyDraft('');
                      setApiKeyOpen(false);
                    }}
                  >
                    {t('common.cancel')}
                  </Button>
                }
              >
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  disabled={busy()}
                  onClick={() => {
                    setApiKeyDraft('');
                    setApiKeyOpen(true);
                    setRemovingApiKey(true);
                  }}
                >
                  {t('settingsAgents.remove')}
                </Button>
              </Show>
            </div>
            <p class="text-xs text-ink-extra-muted">{apiKeyHelp(provider())}</p>
          </div>
        </Show>
      )}
    </Show>
  );
  // Saved after the agent, which a new agent needs an id from first.
  const saveApiKey = async (agentId: string) => {
    const draft = apiKeyDraft().trim();
    try {
      if (draft.length > 0 && keyProvider()) {
        await saveAgentApiKey(agentId, draft);
      } else if (removingApiKey()) {
        await removeAgentApiKey(agentId);
      }
    } catch (error) {
      toast.failure(
        error instanceof Error && error.message
          ? t('settingsAgents.apiKeyNotSaved', { reason: error.message })
          : t('settingsAgents.apiKeyNotSavedUnknown')
      );
    }
  };

  const close = () => {
    if (!busy()) props.onClose();
  };

  const handleNameInput = (value: string) => {
    setName(value);
    if (!tagEdited()) setTag(slugAgentTag(value));
  };

  const handleHarnessChange = (id: string) => {
    setHarnessId(id);
    // A team agent can't run on a machine its team doesn't share; picking
    // one makes the agent private rather than leave a form that can't save.
    if (share() === 'Team' && !harnessServesTeam() && props.canMakePrivate) {
      setShare('Private');
    }
    setDefaultModelId(preferredModelId(id));
    setAutoAcceptChoice(false);
    setCodingChoice(undefined);
  };

  const handleAvatarInput = async (file: File | undefined) => {
    if (!file || busy()) return;
    setUploadingAvatar(true);
    try {
      setAvatarUrl(await uploadAvatar.mutateAsync(file));
    } catch (error) {
      toast.failure(
        error instanceof Error
          ? error.message
          : t('settingsAgents.uploadAvatarFailed')
      );
    } finally {
      setUploadingAvatar(false);
      if (avatarInputRef) avatarInputRef.value = '';
    }
  };

  const canCreate = () =>
    !busy() &&
    name().trim().length > 0 &&
    tag().trim().length > 0 &&
    selectedHarness() !== undefined &&
    selectedDefaultModelId().length > 0 &&
    (channelMode() === 'all' || selectedChannelIds().length > 0) &&
    (mcp().scope === 'owner_connections' || selectedMcpServers().length > 0) &&
    (share() === 'Private' ? props.canMakePrivate : canShareOnHarness());

  const selectedTeamId = () =>
    share() === 'Private' ? undefined : teamOwnerId();

  const submit = async () => {
    if (!canCreate()) return;

    const harness = selectedHarness();
    const saved = await props.onSave({
      avatarUrl: avatarUrl(),
      channelIds: channelMode() === 'all' ? [] : selectedChannelIds(),
      channelScope: channelMode(),
      defaultModel: selectedDefaultModelId(),
      handle: slugAgentTag(tag()),
      // Registered macrod harnesses send the 'macrod' slug plus their uuid;
      // built-ins keep sending their own slug with no harness id.
      harness: harness?.kind === 'macrod' ? 'macrod' : (harness?.id ?? ''),
      harnessId: harness?.kind === 'macrod' ? harness.id : undefined,
      name: name().trim(),
      instructions: instructions().trim(),
      // Always sent, flag or no flag, so an editor without the Connections
      // section never wipes a selection somebody else made.
      mcp: mcp(),
      teamId: selectedTeamId(),
      autoAcceptPermissions: autoAcceptPermissions(),
      isCoding: isCoding(),
    });
    if (!saved) return;
    await saveApiKey(saved);
    await savePermissions(saved);
    close();
  };

  const teamShareDescription = () => {
    if (!props.canShareWithTeam) return t('settingsAgents.teamNeedsTeam');
    if (!harnessServesTeam()) return t('settingsAgents.teamNeedsSharedMachine');
    return t('settingsAgents.teamDescription');
  };

  const submitLabel = () => {
    if (props.pending)
      return props.agent
        ? t('settingsAgents.saving')
        : t('settingsAgents.creating');
    return props.agent
      ? t('settingsAgents.saveChanges')
      : t('settingsAgents.createAgent');
  };
  const editorTitle = () =>
    props.agent ? t('settingsAgents.editAgent') : t('settingsAgents.newAgent');

  const panel = useSplitPanel();
  if (isTouchDevice()) {
    useSplitBackInterceptor(() => {
      if (panel && !panel.isPanelActive()) return false;
      if (busy()) return true;
      if (setup()) finishSetup();
      else close();
      return true;
    });
  }
  return (
    <Switch>
      <Match when={setup() === 'cursor'}>
        <CursorConnectPage onClose={() => finishSetup()} />
      </Match>
      <Match when={setup() === 'pairing'}>
        <RuntimePairingPage onClose={finishSetup} createsAgent={false} />
      </Match>
      <Match when={!setup()}>
        <SettingsPage
          title={editorTitle()}
          showTitleInSheet
          description={t('settingsAgents.editorDescription')}
          actions={
            <Button variant="ghost" size="sm" onClick={close} disabled={busy()}>
              <ArrowLeftIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />{' '}
              {t('common.back')}
            </Button>
          }
        >
          <section
            aria-label={editorTitle()}
            class="@container"
            ref={pageContentRef}
          >
            <form
              id="agent-form"
              class="flex flex-col gap-6"
              onSubmit={(event) => {
                event.preventDefault();
                fireAndForget(submit(), 'agent-settings');
              }}
            >
              <AgentFormSection
                title={t('settingsAgents.profile')}
                description={t('settingsAgents.profileDescription')}
              >
                <div class="flex items-center gap-3 border-b border-edge-muted pb-4">
                  <button
                    type="button"
                    aria-label={t('settingsAgents.uploadAvatar')}
                    disabled={busy()}
                    class="rounded-full outline-none focus-visible:ring-2 focus-visible:ring-accent"
                    onClick={() => avatarInputRef?.click()}
                  >
                    <AgentAvatar
                      agent={{
                        id: 'draft',
                        name: name() || t('settingsAgents.draftName'),
                        tag: tag(),
                        avatarUrl: avatarUrl(),
                        instructions: '',
                        whereItRuns: '',
                        defaultModel: '',
                        channelSummary: '',
                        share: share(),
                      }}
                    />
                  </button>
                  <div class="min-w-0 flex-1">
                    <div class="text-sm font-medium text-ink">
                      {t('settingsAgents.avatar')}
                    </div>
                    <div class="mt-0.5 text-xs text-ink-muted">
                      {t('settingsAgents.avatarHint')}
                    </div>
                  </div>
                  <input
                    ref={avatarInputRef}
                    type="file"
                    accept="image/*"
                    class="hidden"
                    disabled={busy()}
                    onChange={(event) =>
                      fireAndForget(
                        handleAvatarInput(event.currentTarget.files?.[0]),
                        'agent-settings'
                      )
                    }
                  />
                  <Button
                    type="button"
                    variant="secondary"
                    size="sm"
                    disabled={busy()}
                    onClick={() => avatarInputRef?.click()}
                  >
                    <UploadIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
                    {uploadingAvatar()
                      ? t('settingsAgents.uploading')
                      : t('settingsAgents.upload')}
                  </Button>
                </div>

                <div class="mt-4 grid grid-cols-1 gap-3 @min-[440px]:grid-cols-2">
                  <label class="flex flex-col gap-1.5">
                    <span class="text-xs font-medium text-ink">
                      {t('settingsAgents.name')}
                    </span>
                    <input
                      autofocus
                      class="settings-input w-full"
                      placeholder={t('settingsAgents.namePlaceholder')}
                      value={name()}
                      onInput={(event) =>
                        handleNameInput(event.currentTarget.value)
                      }
                    />
                  </label>
                  <label for="agent-tag" class="flex flex-col gap-1.5">
                    <span class="text-xs font-medium text-ink">
                      {t('settingsAgents.tag')}
                    </span>
                    <div class="flex items-center rounded-lg border border-edge-muted px-2 focus-within:border-accent">
                      <span class="text-sm text-ink-extra-muted">@</span>
                      <input
                        id="agent-tag"
                        aria-label={t('settingsAgents.tag')}
                        class="min-w-0 flex-1 bg-transparent px-1.5 py-2 text-sm text-ink outline-none"
                        placeholder={t('settingsAgents.tagPlaceholder')}
                        value={tag()}
                        onInput={(event) => {
                          setTagEdited(true);
                          setTag(slugAgentTag(event.currentTarget.value));
                        }}
                      />
                    </div>
                  </label>
                </div>
              </AgentFormSection>

              <AgentFormSection
                title={t('settingsAgents.instructions')}
                description={t('settingsAgents.instructionsDescription')}
              >
                <AgentInstructionsEditor
                  markdown={instructions()}
                  onChange={setInstructions}
                  disabled={props.pending}
                  class="rounded-lg border border-edge-muted bg-input px-3 py-2.5 focus-within:border-accent"
                  placeholder={t('settingsAgents.instructionsPlaceholder')}
                />
              </AgentFormSection>

              <AgentFormSection
                title={t('settingsAgents.whereItRuns')}
                description={t('settingsAgents.whereItRunsDescription')}
              >
                {/* A fieldset is min-content wide by default; a long option would widen the phone form. */}
                <fieldset class="flex min-w-0 flex-col gap-2">
                  <legend class="sr-only">
                    {t('settingsAgents.whereItRuns')}
                  </legend>
                  <WhereItRunsOption
                    value="in-memory"
                    title={t('settingsAgents.inMacro')}
                    description={t('settingsAgents.inMacroDescription')}
                    icon={<MacroLogo />}
                    checked={harnessId() === IN_MEMORY_HARNESS.id}
                    onSelect={() => handleHarnessChange(IN_MEMORY_HARNESS.id)}
                  >
                    <div class="flex flex-col gap-3">
                      {modelField()}
                      {apiKeyField()}
                    </div>
                  </WhereItRunsOption>
                  <WhereItRunsOption
                    value="cursor"
                    title={t('settingsAgents.inCursor')}
                    description={
                      cursorHarness()
                        ? t('settingsAgents.inCursorDescription')
                        : t('settingsAgents.inCursorConnectFirst')
                    }
                    icon={<CursorIcon />}
                    checked={harnessId() === 'cursor'}
                    disabled={!cursorHarness()}
                    action={
                      <Show when={!cursorHarness()}>
                        <Button
                          type="button"
                          variant="ghost"
                          size="sm"
                          class="text-ink"
                          aria-label={t('settingsAgents.connectCursor')}
                          disabled={busy()}
                          onClick={() => setSetup('cursor')}
                        >
                          {t('settingsAgents.connect')}
                        </Button>
                      </Show>
                    }
                    onSelect={() => handleHarnessChange('cursor')}
                  >
                    {modelField()}
                  </WhereItRunsOption>
                  <WhereItRunsOption
                    value="harness"
                    title={t('settingsAgents.onYourMachine')}
                    description={t('settingsAgents.onYourMachineDescription')}
                    icon={<TerminalIcon />}
                    checked={macrodHarnesses().some(
                      (harness) => harness.id === harnessId()
                    )}
                    disabled={macrodHarnesses().length === 0}
                    action={
                      <Show when={macrodHarnesses().length === 0}>
                        <Button
                          type="button"
                          variant="ghost"
                          size="sm"
                          class="text-ink"
                          aria-label={t('settingsAgents.setUpYourMachine')}
                          disabled={busy()}
                          onClick={() => setSetup('pairing')}
                        >
                          {t('settingsAgents.setUp')}
                        </Button>
                      </Show>
                    }
                    onSelect={() => {
                      const first = macrodHarnesses()[0];
                      if (first) handleHarnessChange(first.id);
                    }}
                  >
                    <div class="grid grid-cols-1 gap-3 @min-[440px]:grid-cols-[repeat(2,minmax(0,280px))]">
                      <div class="flex min-w-0 flex-col gap-1.5">
                        <span class="text-xs font-medium text-ink-muted">
                          {t('settingsAgents.machine')}
                        </span>
                        <SettingsSelect
                          label={t('settingsAgents.machine')}
                          options={macrodHarnesses()}
                          value={harnessId()}
                          onChange={handleHarnessChange}
                        />
                      </div>
                      {modelPicker()}
                    </div>
                  </WhereItRunsOption>
                  <ComputerWhereItRuns
                    computers={computerHarnesses()}
                    harnessId={harnessId()}
                    checked={computerHarnesses().some(
                      (harness) => harness.id === harnessId()
                    )}
                    busy={busy()}
                    modelPicker={modelPicker()}
                    onSelect={handleHarnessChange}
                  />
                </fieldset>
                <Show when={!keyProvider() ? savedApiKey() : undefined}>
                  {(saved) => (
                    <div class="mt-3 flex items-center justify-between gap-3 text-xs text-ink-muted">
                      <span>
                        {t('settingsAgents.unusedSavedKey', {
                          provider: apiKeyProviderName(saved().provider),
                        })}
                      </span>
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        disabled={busy()}
                        onClick={() => setRemovingApiKey(true)}
                      >
                        {t('settingsAgents.removeKey')}
                      </Button>
                    </div>
                  )}
                </Show>
              </AgentFormSection>

              <AgentFormSection
                title={t('settingsAgents.whoCanUseIt')}
                description={t('settingsAgents.whoCanUseItDescription')}
              >
                <fieldset class="grid grid-cols-1 gap-2 @min-[440px]:grid-cols-2">
                  <legend class="sr-only">{t('settingsAgents.share')}</legend>
                  <ChoiceRow
                    name="agent-share"
                    value="private"
                    checked={share() === 'Private'}
                    title={t('settingsAgents.sharePrivate')}
                    description={
                      props.canMakePrivate
                        ? t('settingsAgents.privateDescription')
                        : t('settingsAgents.privateCreatorOnly')
                    }
                    disabled={!props.canMakePrivate}
                    onChange={() => setShare('Private')}
                  />
                  <ChoiceRow
                    name="agent-share"
                    value="team"
                    checked={share() === 'Team'}
                    title={t('settingsAgents.shareTeam')}
                    description={teamShareDescription()}
                    disabled={!canShareOnHarness()}
                    onChange={() => setShare('Team')}
                  />
                </fieldset>
                <Show when={!props.canShareWithTeam}>
                  <p class="mt-3 border-t border-edge-muted pt-3 text-xs text-ink-extra-muted">
                    {t('settingsAgents.teamNeedsOwner')}
                  </p>
                </Show>
              </AgentFormSection>

              <Show when={permissionCandidates()}>
                {(candidates) => (
                  <AgentFormSection
                    title={t('agentPermissions.permissions')}
                    description=""
                  >
                    <NewAgentPermissionsSection
                      candidates={candidates()}
                      value={permissionsChoice()}
                      disabled={busy()}
                      onChange={setPermissionsChoice}
                    />
                  </AgentFormSection>
                )}
              </Show>

              <AgentFormSection
                title={t('settingsAgents.advanced')}
                description={advancedSummary()}
                expanded={advancedOpen()}
                actions={
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-expanded={advancedOpen()}
                    aria-controls="agent-advanced"
                    onClick={() => setAdvancedOpen((open) => !open)}
                  >
                    {advancedOpen()
                      ? t('settingsAgents.hide')
                      : t('settingsAgents.show')}
                  </Button>
                }
              >
                <Show when={advancedOpen()}>
                  <div id="agent-advanced" class="flex flex-col">
                    <fieldset class="grid gap-2">
                      <legend class="text-xs font-medium text-ink">
                        {t('settingsAgents.answeringAMention')}
                      </legend>
                      <ChoiceRow
                        name="agent-coding"
                        value="coding"
                        title={t('settingsAgents.codingAgent')}
                        description={t('settingsAgents.codingAgentDescription')}
                        checked={isCoding()}
                        onChange={() => setCodingChoice(true)}
                      />
                      <ChoiceRow
                        name="agent-coding"
                        value="chat"
                        title={t('settingsAgents.chatAgent')}
                        description={t('settingsAgents.chatAgentDescription')}
                        checked={!isCoding()}
                        onChange={() => setCodingChoice(false)}
                      />
                    </fieldset>
                    <Show when={selectedHarness()?.kind === 'macrod'}>
                      <fieldset class="mt-4 grid gap-2 border-t border-ink/[0.06] pt-4">
                        <legend class="text-xs font-medium text-ink">
                          {t('settingsAgents.permissionRequests')}
                        </legend>
                        <ChoiceRow
                          name="agent-permission-policy"
                          value="prompt"
                          title={t('settingsAgents.alwaysPrompt')}
                          description={t(
                            'settingsAgents.alwaysPromptDescription'
                          )}
                          checked={!autoAcceptPermissions()}
                          onChange={() => setAutoAcceptChoice(false)}
                        />
                        <Show
                          when={allowPermissionBypass()}
                          fallback={
                            <p class="text-xs text-ink-muted">
                              {t('settingsAgents.machineRequiresPrompts')}
                            </p>
                          }
                        >
                          <ChoiceRow
                            name="agent-permission-policy"
                            value="bypass"
                            title={t('settingsAgents.alwaysBypass')}
                            suggested
                            description={t(
                              'settingsAgents.alwaysBypassDescription'
                            )}
                            checked={autoAcceptPermissions()}
                            onChange={() => setAutoAcceptChoice(true)}
                          />
                        </Show>
                      </fieldset>
                    </Show>

                    <AdvancedGroup
                      title={t('settingsAgents.connections')}
                      description={t('settingsAgents.connectionsDescription')}
                    >
                      <fieldset class="flex flex-col gap-2">
                        <legend class="sr-only">
                          {t('settingsAgents.connections')}
                        </legend>
                        <ChoiceRow
                          name="agent-mcp-mode"
                          value="owner_connections"
                          checked={mcp().scope === 'owner_connections'}
                          title={t('settingsAgents.useMyConnectedApps')}
                          description={t(
                            'settingsAgents.useMyConnectedAppsDescription'
                          )}
                          onChange={() => setMcpScope('owner_connections')}
                        />
                        <ChoiceRow
                          name="agent-mcp-mode"
                          value="selected"
                          checked={mcp().scope === 'selected'}
                          title={t('settingsAgents.specificApps')}
                          description={t(
                            'settingsAgents.specificAppsDescription'
                          )}
                          onChange={() => setMcpScope('selected')}
                        />
                      </fieldset>

                      <Show when={mcp().scope === 'selected'}>
                        <div class="mt-3 border-t border-edge-muted pt-3">
                          <ConnectorAppPicker
                            selected={selectedMcpServers()}
                            onChange={setSelectedMcpServers}
                            connectedSlugs={connections.connectedApps}
                            connectionsReady={connections.ready}
                            connectContainer={() => pageContentRef}
                          />
                        </div>
                      </Show>

                      <Show when={share() === 'Team'}>
                        <p class="mt-3 border-t border-edge-muted pt-3 text-xs text-ink-extra-muted">
                          {t('settingsAgents.connectionsArePersonal')}
                        </p>
                      </Show>
                    </AdvancedGroup>

                    <AdvancedGroup
                      title={t('settingsAgents.channels')}
                      description={t('settingsAgents.channelsDescription')}
                    >
                      <fieldset class="flex flex-col gap-2">
                        <legend class="sr-only">
                          {t('settingsAgents.channels')}
                        </legend>
                        <ChoiceRow
                          name="agent-channel-mode"
                          value="all"
                          checked={channelMode() === 'all'}
                          title={t('settingsAgents.allChannels')}
                          description={t(
                            'settingsAgents.allChannelsDescription'
                          )}
                          onChange={() => setChannelMode('all')}
                        />
                        <ChoiceRow
                          name="agent-channel-mode"
                          value="selected"
                          checked={channelMode() === 'selected'}
                          title={t('settingsAgents.specificChannels')}
                          description={t(
                            'settingsAgents.specificChannelsDescription'
                          )}
                          onChange={() => setChannelMode('selected')}
                        />
                      </fieldset>

                      <Show when={channelMode() === 'selected'}>
                        <div class="mt-3 border-t border-edge-muted pt-3">
                          <ChannelMultiSelect
                            channelIds={selectedChannelIds()}
                            onChange={setSelectedChannelIds}
                          />
                        </div>
                      </Show>
                    </AdvancedGroup>
                  </div>
                </Show>
              </AgentFormSection>
            </form>
            <div class="mt-6 flex flex-wrap items-center gap-2 border-t border-edge-muted pt-4">
              <Show when={props.onDelete}>
                {(onDelete) => (
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    class="text-negative"
                    disabled={busy()}
                    onClick={onDelete()}
                  >
                    <TrashIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />{' '}
                    {t('settingsAgents.deleteAgent')}
                  </Button>
                )}
              </Show>
              <div class="ml-auto flex gap-2">
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  onClick={close}
                  disabled={busy()}
                >
                  {t('common.cancel')}
                </Button>
                <Button
                  type="submit"
                  form="agent-form"
                  variant="secondary"
                  size="sm"
                  disabled={!canCreate()}
                >
                  {submitLabel()}
                </Button>
              </div>
            </div>
          </section>
        </SettingsPage>
      </Match>
    </Switch>
  );
}

function AgentFormSection(props: {
  title: string;
  description: string;
  actions?: JSX.Element;
  expanded?: boolean;
  children: JSX.Element;
}) {
  return (
    <SettingsSection
      title={props.title}
      description={props.description}
      actions={props.actions}
      expanded={props.expanded}
    >
      <div class="pt-2">{props.children}</div>
    </SettingsSection>
  );
}

/** A titled group inside the Advanced section, split by a hairline. */
function AdvancedGroup(props: {
  title: string;
  description: string;
  children: JSX.Element;
}) {
  return (
    <section class="mt-4 border-t border-ink/[0.06] pt-4">
      <h3 class="text-xs font-medium text-ink">{props.title}</h3>
      <p class="mt-0.5 text-xs text-ink-muted">{props.description}</p>
      <div class="mt-2">{props.children}</div>
    </section>
  );
}

function slugAgentTag(value: string): string {
  return value
    .toLowerCase()
    .replace(/^@/, '')
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '');
}
