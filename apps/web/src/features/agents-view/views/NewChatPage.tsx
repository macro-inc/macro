import { promptActionOf } from '@app/features/block-agent/component/prompt-action';
import { createRecentAgentSelections } from '@app/features/block-agent/context/recent-agent-selections';
import { requestRuntimeAccess } from '@app/features/runtime-sharing/core/request-access';
import { t } from '@app/lib/i18n';
import {
  type InputAttachmentData,
  uploadInputAttachments,
} from '@channel/Input';
import { FloatRegionOrInline } from '@components/app/mobile/float-regions/FloatRegion';
import {
  catalogModelLabel,
  modelLabel,
} from '@core/component/AI/constant/model-label';
import { nativeSpeeds, resolveSpeed } from '@core/component/AI/constant/speed';
import {
  preferredSpeed,
  setPreferredSpeed,
} from '@core/component/AI/signal/speed';
import { chatAttachmentMentionToMarkdown } from '@core/component/AI/util/chatAttachmentMention';
import { ComposerGreeting } from '@core/component/ComposerGreeting';
import { useSettingsState } from '@core/constant/SettingsState';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { uploadFile } from '@core/util/upload';
import type { AgentSessionEntity } from '@entity';
import ChatIcon from '@icon/system/regular/chat-circle.svg';
import CodeIcon from '@icon/system/regular/code.svg';
import { useAgentCapabilitiesQuery } from '@queries/agents/capabilities';
import { chooseAgentMode } from '@queries/agents/mode-choice';
import { useAiBillingSummaryQuery } from '@queries/auth/ai-billing';
import type { PromptAttachment } from '@service-agent-harness/generated/schemas';
import { Button, Tabs } from '@ui';
import { tourTarget } from '@ui/components/Tour';
import {
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  on,
  Show,
} from 'solid-js';
import { AgentUpdatesStack } from '../../agent-updates/views/AgentUpdatesStack';
import {
  type EffortChoice,
  effortConfigOption,
  selectConfigOption,
} from '../../block-agent/state/session-config';
import { ChatComposer } from '../components/ChatComposer';
import { type AgentKind, kindForMode, modeForKind } from '../core/agent-kind';
import { type AgentsMode, agentsModeLabel } from '../core/mode';
import { isAutoModel } from '../core/model-selection';
import { defaultBranchFor, sameRepository } from '../core/repository';
import {
  MACRO_PERSONA_ID,
  type RosterAgent,
  rosterAgentForMention,
} from '../core/roster';
import { UnifiedModelSelector } from '../model-selector';
import {
  createPersistedComposerAttachments,
  createPersistedComposerDraft,
  NEW_CONVERSATION_ATTACHMENTS_KEY,
} from '../primitives/composer-draft';
import { createKeptAgentModels } from '../primitives/kept-agent-model';
import { createPreferredEffort } from '../primitives/preferred-effort';
import { createPreferredInmemModel } from '../primitives/preferred-inmem-model';
import { createPreferredRepository } from '../primitives/preferred-repository';
import { createRecentRepositories } from '../primitives/recent-repositories';
import { createWorkspaceMode } from '../primitives/workspace-mode';
import { createComposerModels } from '../queries/composer-models';
import { createReachableRepositories } from '../queries/reachable-repositories';
import { createRepositoryBranches } from '../queries/repository-branches';
import { AGENTS_TOUR } from '../tour';
import { RepositoryPicker } from './RepositoryPicker';

/** Another surface asking the composer to select an agent. */
export type AgentRequest = { agentId: string; request: string };

/** What the composer hands the workspace to start a session with. */
export type StartConversation = {
  prompt: string;
  attachments?: PromptAttachment[];
  /** Persisted or first-party bot to run; omitted for Macro's default. */
  botId?: string;
  repoUrl?: string;
  repoBranch?: string;
  modelOverride?: string;
  /** The catalog was still loading, so an in-memory agent runs its persona default. */
  modelFallback?: boolean;
  effortOverride?: { configId: string; value: string };
  speedOverride?: { configId: string; value: string };
  onDelivered?: () => void;
  onFailure?: () => void;
};

/** One agent choice determines the session kind, default model, and repository context. */
export function NewChatPage(props: {
  compact?: boolean;
  /** Keep Home's settings row below the composer. */
  homeLayout?: boolean;
  active?: boolean;
  workspaceId?: string;
  draft?: string;
  onDraftChange?: (draft: string) => void;
  /** Override the New conversation attachment store. Home uses its own key. */
  attachmentsKey?: string;
  autoFocus?: boolean;
  registerFocus?: (focus: () => void) => void;
  roster: RosterAgent[];
  /**
   * Chat or Code: the kind of agent that starts. Uncontrolled callers start
   * in Chat.
   */
  mode?: AgentsMode;
  onModeChange?: (mode: AgentsMode) => void;
  /**
   * An agent to select, e.g. one just set up on a Macro computer. Each
   * request selects it again, also after the user picked another; one not in
   * the roster yet is selected once it arrives.
   */
  requestedAgent?: AgentRequest;
  rosterLoading: boolean;
  /** Agents are listed but whether they can start is still unknown. */
  availabilityLoading?: boolean;
  onStart: (start: StartConversation) => void;
  /** Opens the roster page on the given kind's tab. */
  onOpenRoster: (kind: AgentKind) => void;
  updateSessions?: readonly AgentSessionEntity[];
  onOpenUpdateSession?: (sessionId: string) => void;
  showUpdates?: boolean;
  /** Centered under the composer, such as the Agents tutorial pill. */
  belowComposer?: JSX.Element;
}) {
  const userId = useUserId();
  const billing = useAiBillingSummaryQuery();
  const { openSettings } = useSettingsState();
  const recentAgents = createMemo(() => createRecentAgentSelections(userId()));
  const repositories = createRecentRepositories(userId());
  const preferredInmem = createMemo(() => createPreferredInmemModel(userId()));
  const preferredEffort = createMemo(() => createPreferredEffort(userId()));
  const keptModels = createMemo(() => createKeptAgentModels(userId()));
  const ownMode = createWorkspaceMode();
  const mode = () => props.mode ?? ownMode.mode();
  /** No mode switch: the picker offers every agent, and the agent picked sets the mode. */
  const unified = ownMode.unified;
  const optionsFor = (kind: AgentsMode) =>
    props.roster.filter((agent) => agent.kind === kindForMode(kind));
  const options = () => optionsFor(mode());
  /** The agents the picker offers: every agent where unified, else the mode's kind. */
  const pickable = () => (unified() ? props.roster : options());
  const [agentId, setAgentId] = createSignal<string>();
  // A mention made before the roster has loaded is applied once it has,
  // unless something later decides first: another mention, a pick, a mode
  // switch or a requested agent.
  const [pendingMention, setPendingMention] = createSignal<string>();
  createEffect(
    on(
      () => props.requestedAgent,
      (requested) => {
        if (!requested) return;
        setPendingMention(undefined);
        setAgentId(requested.agentId);
      }
    )
  );
  // A switch between Chat and Code; a host's mode can notify without one.
  const agentKind = createMemo(mode);
  createEffect(
    on(agentKind, () => setPendingMention(undefined), { defer: true })
  );
  /** One-shot picks belong to the account and agent that made them. */
  const [modelChoice, setModelChoice] = createSignal<{
    userId: string | undefined;
    agentId: string;
    model: string;
  }>();
  const modelOverride = () => {
    const choice = modelChoice();
    if (choice?.userId !== userId() || choice?.agentId !== selected()?.id)
      return;
    return choice?.model;
  };
  const setModelOverride = (model: string | undefined) => {
    const agent = selected();
    setModelChoice(
      model && agent
        ? { userId: userId(), agentId: agent.id, model }
        : undefined
    );
  };
  const [modelSelectorActive, setModelSelectorActive] = createSignal(false);
  const [repositoryPickerActive, setRepositoryPickerActive] =
    createSignal(false);
  const preferredRepository = createPreferredRepository(userId());
  // An explicit Auto-detect pick must override a saved repository, too.
  const [repositoryOverride, setRepositoryOverride] = createSignal<{
    url?: string;
  }>();
  const persistedDraft = createPersistedComposerDraft(undefined, userId);
  const draft = () => props.draft ?? persistedDraft.draft();
  const setDraft = (text: string) =>
    props.onDraftChange
      ? props.onDraftChange(text)
      : persistedDraft.setDraft(text);
  const [branchOverride, setBranchOverride] = createSignal<{
    repository: string;
    branch: string;
  }>();
  /** The picked agent, else the last one used, else Macro, else any that can start. */
  const preferredAgent = (kind: AgentsMode, picked?: string) => {
    const options = optionsFor(kind);
    // Falling back to Macro before availability is known would open the
    // compact composer, then swap to the last agent's layout once it settles.
    const settling = props.rosterLoading || props.availabilityLoading;
    const recent = recentAgents()
      .ids()
      .find((id) =>
        options.some(
          (agent) => agent.id === id && (settling || !agent.unavailableReason)
        )
      );
    for (const wanted of [picked, recent, MACRO_PERSONA_ID]) {
      const agent = options.find((option) => option.id === wanted);
      if (agent) return agent;
    }
    return options.find((agent) => !agent.unavailableReason) ?? options[0];
  };
  const selected = createMemo(() => preferredAgent(mode(), agentId()));
  const selectedCatalog = createComposerModels(selected);
  const macro = () => pickable().find((agent) => agent.id === MACRO_PERSONA_ID);
  const macroCatalog = createComposerModels(macro);
  /** Kept choices survive sends; only a successful catalog can retire one. */
  createEffect(
    on(
      () => {
        const agent = selected();
        return {
          agent,
          kept: agent && keptModels().model(agent.id),
          available: selectedCatalog.available(),
          models: selectedCatalog.models(),
          preferences: keptModels(),
        };
      },
      ({ agent, kept, available, models, preferences }) => {
        if (!agent || !kept) return;
        if (
          kept === agent.defaultModel ||
          (available && !models.some((option) => option.id === kept))
        ) {
          preferences.forget(agent.id);
        }
      }
    )
  );
  /** In-memory choices come from the owner's catalog; other runtimes keep their rules. */
  const composerModelOverride = () => {
    const agent = selected();
    if (!agent) return;
    const custom = agent.id !== MACRO_PERSONA_ID;
    const kept = custom ? keptModels().model(agent.id) : undefined;
    const preferred = modelOverride() ?? kept;
    // A kept model was selected from a prior catalog. A pending discovery is
    // not retirement and must not replace that choice with the server default.
    if (custom && preferred && !selectedCatalog.available()) return preferred;
    if (agent.harness !== 'macro-inmem' && agent.harness !== 'in-memory') {
      if (
        kept &&
        !modelOverride() &&
        selectedCatalog.available() &&
        !selectedCatalog.models().some((option) => option.id === kept)
      )
        return;
      return preferred;
    }
    const model =
      preferred ?? (custom ? agent.defaultModel : preferredInmem().model());
    const models = selectedCatalog.models();
    if (models.some((option) => option.id === model)) return model;

    // With no remembered model on offer, the unified composer starts Macro on
    // Auto where the plan offers it.
    const autoModel =
      unified() && !custom
        ? models.find((option) => isAutoModel(option.id))
        : undefined;
    return autoModel?.id ?? selectedCatalog.currentModel();
  };
  const capabilityTarget = () => {
    const agent = selected();
    const harness =
      agent?.harness === 'macro-inmem' ? 'in-memory' : agent?.harness;
    if (harness !== 'in-memory' && harness !== 'cursor') return undefined;
    return {
      harness,
      model:
        composerModelOverride() ??
        (harness === 'in-memory' ? undefined : agent?.defaultModel),
    } as const;
  };
  const capabilities = useAgentCapabilitiesQuery(capabilityTarget);
  const effort = () =>
    effortConfigOption(
      capabilities.isSuccess ? capabilities.data.configOptions : []
    );
  /** The selected model's tier option, when Macro's agent offers more than standard. */
  const speedOption = () => {
    if (capabilityTarget()?.harness !== 'in-memory') return;
    const option = selectConfigOption(
      capabilities.isSuccess ? capabilities.data.configOptions : [],
      'speed',
      'speed'
    );
    const offered = nativeSpeeds(
      option?.options.map((choice) => choice.value) ?? []
    );
    return option && offered ? { option, offered } : undefined;
  };
  const speedOverride = () => {
    const tiers = speedOption();
    if (!tiers) return;
    return {
      configId: tiers.option.id,
      value: resolveSpeed(preferredSpeed(), tiers.offered),
    };
  };
  /** The last effort picked for the selected runtime and model, while it is still offered. */
  const selectedEffort = () => {
    const target = capabilityTarget();
    if (!target) return;
    const choice = preferredEffort().effort(JSON.stringify(target));
    const config = effort();
    // Retain it while the selected model's discovery refreshes; startup
    // revalidates against the runtime.
    if (!choice || !config) return choice;
    return config.id === choice.configId &&
      config.options.some((option) => option.value === choice.value)
      ? choice
      : undefined;
  };
  const rememberEffort = (choice: EffortChoice) => {
    const target = capabilityTarget();
    if (target) preferredEffort().remember(JSON.stringify(target), choice);
  };
  const effortOverride = () => {
    const config = effort();
    const minimum =
      billing.isSuccess &&
      (billing.data.tier === 'free' || billing.data.tier === 'premium')
        ? config?.options[0]
        : undefined;
    const selection =
      selectedEffort() ??
      (minimum && config
        ? { configId: config.id, value: minimum.value, name: minimum.name }
        : undefined);
    return selection
      ? { configId: selection.configId, value: selection.value }
      : undefined;
  };
  const coding = () => mode() === 'code';
  /**
   * The unified composer on Auto: Macro on its Auto model, where the backend
   * also picks Chat or Code for each prompt. False until Macro's models have
   * loaded: a prompt sent before then goes to Macro on the server's default
   * model, as it does with the mode switch.
   */
  const auto = () =>
    unified() &&
    !coding() &&
    selected()?.id === MACRO_PERSONA_ID &&
    isAutoModel(composerModelOverride());
  // Auto holds the send while the backend picks Chat or Code.
  const [choosingMode, setChoosingMode] = createSignal(false);
  const localRuntime = () => selected()?.harness === 'macrod';
  const canSelectRepository = () =>
    selected()?.harness === 'cursor' || localRuntime();
  const blocked = () => {
    if (choosingMode()) return 'Choosing Chat or Code…';
    const agent = selected();
    if (!agent) return 'Choose an agent to start';
    if (agent.unavailableReason) return agent.unavailableReason;
    // A paid tier would otherwise be dropped silently while the model's
    // options are still loading.
    if (
      capabilityTarget()?.harness === 'in-memory' &&
      capabilities.isPending &&
      preferredSpeed() !== 'standard'
    ) {
      return t('agentControls.loadingTiers');
    }
    if (canSelectRepository() && repoUrl()) {
      if (reachable.loading()) return 'Loading repositories';
      if (reachable.error()) return 'Retry loading repositories before sending';
    }
    return undefined;
  };
  // Listed only while the drawer can show them: chat agents never ask.
  const reachable = createReachableRepositories(coding);
  const repoUrl = () => {
    const override = repositoryOverride();
    if (override) return override.url;
    const preferred = preferredRepository.repository();
    if (!preferred) return undefined;
    // Keep the saved label while loading; never submit a stale default.
    if (reachable.loading() || reachable.error()) return preferred;
    return reachable
      .repositories()
      .find((repo) => sameRepository(repo.url, preferred))?.url;
  };
  // Listed only while a repository is chosen: listing costs a GitHub call.
  const reachableBranches = createRepositoryBranches(() =>
    coding() && !localRuntime() ? repoUrl() : undefined
  );
  // A chosen branch, or where the selected repository's own clones start.
  const repoBranch = () => {
    if (localRuntime()) return 'main';
    const override = branchOverride();
    return override && override.repository === repoUrl()
      ? override.branch
      : defaultBranchFor(reachable.repositories(), repoUrl());
  };
  const selectBranch = (branch: string) => {
    const repository = repoUrl();
    if (repository) setBranchOverride({ repository, branch });
  };
  const selectRepository = (url: string | undefined) => {
    // Another repository starts on its own default branch, not the last one's.
    if (url !== repoUrl()) setBranchOverride(undefined);
    setRepositoryOverride({ url });
    if (url) repositories.remember(url);
  };

  const connect = (agent: RosterAgent) => {
    if (agent.needsRuntimeAccess && agent.harnessId) {
      fireAndForget(
        requestRuntimeAccess(agent.harnessId),
        'runtime-sharing.request'
      );
      return;
    }
    // Both land on Settings → Runtimes: Cursor to save an API key, macrod to
    // re-pair its runtime.
    if (agent.harness === 'cursor' || agent.harness === 'macrod') {
      openSettings('Harness');
    }
  };

  // Parents may own the text draft without owning files; those still persist here.
  const attachmentTracker = createMemo(() =>
    createPersistedComposerAttachments(
      props.attachmentsKey ?? NEW_CONVERSATION_ATTACHMENTS_KEY,
      userId()
    )
  );
  const attachFiles = (files: File[]) =>
    fireAndForget(
      uploadInputAttachments({
        files,
        tracker: attachmentTracker(),
        uploadFile: (file) =>
          uploadFile(file, 'static', { hideProgressIndicator: true }),
      }),
      'agents-view'
    );

  const send = (prompt: string, attachments: InputAttachmentData[]) => {
    if (
      (!prompt.trim() && attachments.length === 0) ||
      !selected() ||
      blocked() ||
      attachmentTracker().hasPending()
    )
      return;
    if (auto()) fireAndForget(sendAuto(prompt, attachments), 'agents-view');
    else start(prompt, attachments);
  };

  /** The user's usual coding agent, when Auto could start it. */
  const autoCoder = () => {
    const coder = preferredAgent('code');
    return coder?.unavailableReason ? undefined : coder;
  };

  /** Starts the user's usual coding agent when the prompt needs one, else the chat agent. */
  const sendAuto = async (
    prompt: string,
    attachments: InputAttachmentData[]
  ) => {
    if (!prompt.trim() || !autoCoder()) {
      start(prompt, attachments);
      return;
    }
    const submittedUserId = userId();
    setChoosingMode(true);
    const chosen = await chooseAgentMode(prompt);
    setChoosingMode(false);
    // A different account signed in meanwhile; this prompt was not theirs.
    if (userId() !== submittedUserId) return;
    // An agent, model, or mode picked while the choice was pending wins over
    // it, and gets the checks a send to it would. When one fails (its
    // repositories are still loading, say), the prompt returns to the input,
    // ahead of anything typed since.
    if (blocked()) {
      setDraft(draft().trim() ? `${prompt}\n\n${draft()}` : prompt);
      return;
    }
    // Read now: the coding agent may have stopped being available meanwhile.
    const coder = chosen === 'code' && auto() ? autoCoder() : undefined;
    start(prompt, attachments, coder);
  };

  /**
   * Starts the selected agent with the composer's model, effort, speed, and
   * repository, or Auto's `coder` with its own defaults.
   */
  const start = (
    prompt: string,
    attachments: InputAttachmentData[],
    coder?: RosterAgent
  ) => {
    const persona = coder ?? selected();
    if (!persona) return;
    recentAgents().remember(persona.id);
    const repo = !coder && canSelectRepository() ? repoUrl() : undefined;
    if (repo) repositories.remember(repo);
    const model = coder ? undefined : composerModelOverride();
    const inMemory =
      persona.harness === 'macro-inmem' || persona.harness === 'in-memory';
    const submittedTracker = attachmentTracker();
    const submittedUserId = userId();
    props.onStart({
      prompt,
      onFailure: () => {
        if (userId() === submittedUserId && !draft()) setDraft(prompt);
      },
      ...(attachments.length > 0
        ? {
            attachments: promptActionOf(prompt, attachments).attachments,
            onDelivered: () => {
              const tracker =
                userId() === submittedUserId
                  ? attachmentTracker()
                  : submittedTracker;
              for (const attachment of attachments) {
                tracker.removeAttachment(attachment.id);
              }
            },
          }
        : {}),
      botId: persona.botId,
      repoUrl: repo,
      ...(repo ? { repoBranch: repoBranch() } : {}),
      ...(model ? { modelOverride: model } : {}),
      ...(inMemory && !model && (coder || selectedCatalog.pending())
        ? { modelFallback: true }
        : {}),
      effortOverride: coder ? undefined : effortOverride(),
      ...(inMemory && speedOverride()
        ? { speedOverride: speedOverride() }
        : {}),
    });
    // Clear only the one-shot choice; account-scoped kept models and effort stay.
    if (modelOverride()) setModelOverride(undefined);
  };

  const selectAgent = (
    agent: RosterAgent,
    model?: string,
    selection?: EffortChoice
  ) => {
    // The latest pick wins over a mention still waiting for the roster.
    setPendingMention(undefined);
    setAgentId(agent.id);
    if (agent.id === MACRO_PERSONA_ID) {
      if (model) preferredInmem().remember(model);
      // Still set the override so the trigger updates when Macro was
      // already selected (agent id unchanged would otherwise skip a render).
      setModelOverride(model);
    } else {
      setModelOverride(model);
    }
    if (selection) rememberEffort(selection);
  };

  // A fresh model pick starts from its advertised defaults, not a remembered
  // setting for a previous visit. Reopening the card never resets a setting.
  const selectPickerModel = (agent: RosterAgent, model: string) => {
    selectAgent(agent, model);
    if (agent.id !== MACRO_PERSONA_ID) {
      if (model === agent.defaultModel) keptModels().forget(agent.id);
      else if (keptModels().model(agent.id)) keptModels().keep(agent.id, model);
    }
    const harness =
      agent.harness === 'macro-inmem' ? 'in-memory' : agent.harness;
    if (harness === 'in-memory' || harness === 'cursor') {
      preferredEffort().forget(JSON.stringify({ harness, model }));
    }
    if (harness === 'in-memory') setPreferredSpeed('standard');
  };

  /** Selects an agent of either kind, switching to its mode first. */
  const selectInItsMode = (agent: RosterAgent) => {
    const agentMode = modeForKind(agent.kind);
    if (mode() !== agentMode) setMode(agentMode);
    selectAgent(agent);
  };

  // An @mentioned agent becomes the active one, switching to its mode, as
  // mentioning it in a channel starts it; the mention stays in the prompt.
  // An unavailable one is selected too, so the send is blocked with its
  // reason instead of going to another agent. The last agent picked wins.
  // Mentioning the agent already active changes nothing, so a model picked
  // for it stays.
  const activateMentioned = (agent: RosterAgent) => {
    if (agent.id === selected()?.id && mode() === modeForKind(agent.kind))
      return;
    selectInItsMode(agent);
  };
  const selectMentionedAgent = (mentionedId: string) => {
    // Only agents select; a person mentioned meanwhile keeps a pending one.
    if (!mentionedId.startsWith('bot|')) return;
    const agent = rosterAgentForMention(props.roster, mentionedId);
    if (agent) {
      setPendingMention(undefined);
      activateMentioned(agent);
    } else if (props.rosterLoading || props.availabilityLoading)
      setPendingMention(mentionedId);
  };
  createEffect(
    on(
      () => [props.roster, props.rosterLoading] as const,
      ([roster, loading]) => {
        const mentionedId = pendingMention();
        if (!mentionedId) return;
        const agent = rosterAgentForMention(roster, mentionedId);
        if (agent || !loading) setPendingMention(undefined);
        if (agent) activateMentioned(agent);
      }
    )
  );

  let focusInput: (() => void) | undefined;
  const chatAboutUpdate = (sessionId: string, sessionName: string) => {
    const mention = chatAttachmentMentionToMarkdown({
      documentId: sessionId,
      documentName: sessionName,
      blockName: 'agent',
    });
    setDraft(
      `${draft().trim()}${draft().trim() ? '\n\n' : ''}${mention}\nAbout this update: `
    );
    focusInput?.();
  };
  const restoreInputFocus = (event: Event) => {
    event.preventDefault();
    focusInput?.();
  };
  // Keep catalog identities stable when capability discovery updates the menu.
  // Recreating option objects remounts their discovery observers and restarts requests.
  const catalogModels = createMemo(() =>
    selectedCatalog.models().map((option) => ({
      id: option.id,
      label: modelLabel(option.id, option.name, option.description),
      group: option.group ?? undefined,
    }))
  );
  // Auto says what it picks only where it also picks Chat or Code.
  const autoDescription = createMemo(() =>
    unified() && macro() && autoCoder()
      ? t('agentControls.autoDescription')
      : undefined
  );
  const suggestedModels = createMemo(() =>
    (macro() ? macroCatalog.models() : selectedCatalog.models()).map(
      (option) => ({
        id: option.id,
        label: modelLabel(option.id, option.name, option.description),
        group: option.group ?? undefined,
        description: isAutoModel(option.id) ? autoDescription() : undefined,
      })
    )
  );
  const agentSelector = () => (
    <UnifiedModelSelector
      state={{
        agent: selected(),
        agents: pickable().filter((agent) => agent.id !== MACRO_PERSONA_ID),
        model:
          composerModelOverride() ??
          selected()?.defaultModel ??
          selectedCatalog.currentModel(),
        models: catalogModels(),
        suggestedModels: suggestedModels(),
        suggestedDisabled: Boolean((macro() ?? selected())?.unavailableReason),
        suggestedSelected: selected()?.id === MACRO_PERSONA_ID,
        autoFirst: unified(),
        loading: props.rosterLoading,
        effort: effort(),
        effortValue: effortOverride()?.value,
        defaultEffortValue: effort()?.currentValue,
        speeds: speedOption()?.option.options.map((option) => option.value),
        speedValue: speedOverride()?.value,
        suggestedHarness: macro()?.harness ?? selected()?.harness,
        suggestedSpeeds:
          selected()?.id === MACRO_PERSONA_ID &&
          composerModelOverride() &&
          speedOption()
            ? { [composerModelOverride()!]: speedOption()!.offered }
            : undefined,
        modelKept: Boolean(
          selected() &&
            keptModels().model(selected()!.id) &&
            keptModels().model(selected()!.id) === composerModelOverride()
        ),
        onKeepModel: (keep) => {
          const agent = selected();
          const model = composerModelOverride();
          if (!agent || agent.id === MACRO_PERSONA_ID) return;
          if (keep && model && model !== agent.defaultModel)
            keptModels().keep(agent.id, model);
          else keptModels().forget(agent.id);
        },
        onModel: (model) => {
          const agent = selected();
          if (!agent) return false;
          selectPickerModel(agent, model);
          return true;
        },
        onSuggestedModel: (model) => {
          const agent = macro() ?? selected();
          if (!agent || agent.unavailableReason) return false;
          // Macro's models are chat models: picking one from Code leaves Code.
          const agentMode = modeForKind(agent.kind);
          if (mode() !== agentMode) setMode(agentMode);
          selectPickerModel(agent, model);
          return true;
        },
        onAgent: (agent) => selectInItsMode(agent),
        onConnect: connect,
        onCreate: () => props.onOpenRoster(coding() ? 'coder' : 'agent'),
        onEffort: rememberEffort,
        onSpeed: setPreferredSpeed,
        onFocusScopeChange: setModelSelectorActive,
        onCloseAutoFocus: restoreInputFocus,
      }}
    />
  );

  const setMode = (next: AgentsMode) => {
    setPendingMention(undefined);
    // A model picked for the other mode's agent does not carry over.
    setModelOverride(undefined);
    if (props.onModeChange) props.onModeChange(next);
    else ownMode.setMode(next);
  };

  const phoneComposer = () => !!props.compact && isTouchDevice();
  // Full new-session views share Home's below-composer settings row.
  // Only the collapsed phone accessory keeps its compact upper drawer.
  const homeLayout = () => Boolean(props.homeLayout || !props.compact);
  const modeSwitch = () => (
    <div
      ref={tourTarget(AGENTS_TOUR.modeSwitch)}
      // Home's row doesn't wrap, so its switch shrinks to fit narrow windows.
      class={homeLayout() ? 'min-w-0' : 'shrink-0'}
    >
      <Tabs
        aria-label="Conversation mode"
        options={[
          { value: 'chat', label: agentsModeLabel('chat'), icon: ChatIcon },
          { value: 'code', label: agentsModeLabel('code'), icon: CodeIcon },
        ]}
        {...(homeLayout()
          ? {
              variant: 'track' as const,
              fullWidth: true,
              class: 'w-56 max-w-full touch:w-24',
            }
          : {
              variant: 'grouped' as const,
              touch: 'inset' as const,
              size: isTouchDevice() ? ('composer' as const) : ('sm' as const),
            })}
        // Phones keep the icons; the name stays for assistive tech.
        iconOnly={isTouchDevice()}
        value={mode()}
        onChange={setMode}
      />
    </div>
  );

  // The unified composer's way into Code, beside picking a coding agent.
  const repositoryToggle = () => (
    <div ref={tourTarget(AGENTS_TOUR.repositoryToggle)}>
      <Button
        variant="ghost"
        size="icon-md"
        aria-label={t('agentControls.workInRepository')}
        aria-pressed={coding()}
        tooltip={t('agentControls.workInRepository')}
        // Auto is deciding the mode for a prompt already sent.
        disabled={choosingMode()}
        // Keep the editor's focus, and with it the keyboard, through the press.
        onMouseDown={(event: MouseEvent) => {
          if (event.button === 0) event.preventDefault();
        }}
        onClick={() => setMode(coding() ? 'chat' : 'code')}
      >
        <CodeIcon class="pointer-events-none size-5 shrink-0 touch:size-6" />
      </Button>
    </div>
  );

  const repositoryPicker = () => (
    <RepositoryPicker
      compactPhone={phoneComposer()}
      onFocusScopeChange={setRepositoryPickerActive}
      repoUrl={repoUrl()}
      branch={repoBranch()}
      branchLocked={localRuntime()}
      repositories={reachable.repositories()}
      repositoriesLoading={reachable.loading()}
      repositoriesError={reachable.error()}
      recentRepositories={repositories.urls()}
      onRetryRepositories={reachable.retry}
      branches={reachableBranches.branches()}
      branchesLoading={reachableBranches.loading()}
      branchesError={reachableBranches.error()}
      onRetryBranches={reachableBranches.retry}
      onConnectGitHub={() => openSettings('Connected')}
      onSelectRepository={selectRepository}
      onSelectBranch={selectBranch}
    />
  );

  const composer = () => (
    <ChatComposer
      autoFocus={props.autoFocus}
      collapseOnBlur={props.compact}
      phoneLayout={phoneComposer()}
      settingsPlacement={homeLayout() ? 'below' : 'inside'}
      controlsOpen={repositoryPickerActive() || modelSelectorActive()}
      registerFocus={(focus) => {
        focusInput = focus;
        props.registerFocus?.(focus);
      }}
      draft={draft()}
      onDraftChange={setDraft}
      blockedReason={blocked()}
      selector={
        <div
          ref={tourTarget(AGENTS_TOUR.picker)}
          class="flex min-w-0 items-center gap-1"
        >
          {agentSelector()}
        </div>
      }
      leadingControls={<Show when={unified()}>{repositoryToggle()}</Show>}
      drawer={
        <div
          class="flex min-w-0 items-center gap-2"
          classList={{
            'w-full': isTouchDevice() || homeLayout(),
            'flex-wrap not-touch:justify-end': !homeLayout(),
          }}
        >
          <Show when={!unified()}>{modeSwitch()}</Show>
          <Show when={coding()}>
            <div
              class="min-w-0"
              classList={{
                'w-60 max-w-full': !phoneComposer() && !homeLayout(),
                'flex-1': homeLayout(),
                // Beside the mode switch the picker hugs the far edge.
                'touch:[&>div]:justify-end': homeLayout() && !unified(),
                'w-fit': phoneComposer(),
                'max-w-[calc(100%_-_96px)]': phoneComposer() && !unified(),
                'max-w-full': phoneComposer() && unified(),
              }}
            >
              {repositoryPicker()}
            </div>
          </Show>
        </div>
      }
      // Without a mode switch only the repository row opens the drawer.
      drawerOpen={!unified() || coding()}
      roomy
      placeholder={coding() ? 'Describe what you want to build' : undefined}
      onSend={send}
      onMentionUser={selectMentionedAgent}
      modelName={catalogModelLabel(
        composerModelOverride(),
        selectedCatalog.models()
      )}
      supportsImages={
        selectedCatalog
          .models()
          .find((model) => model.id === composerModelOverride())?.supportsImages
      }
      attachments={attachmentTracker().attachments()}
      onAttachFiles={attachFiles}
      onRemoveAttachment={(attachment) =>
        attachmentTracker().removeAttachment(attachment.id)
      }
    />
  );

  return (
    <Show when={!props.compact} fallback={composer()}>
      <section class="page newchat" data-active aria-label="New conversation">
        <div ref={tourTarget(AGENTS_TOUR.composer)} class="col">
          <div class="greeting">
            <ComposerGreeting wireframe={coding()}>
              <Show when={mode()} keyed>
                {(currentMode) => (
                  <span class="greeting-text">
                    {currentMode === 'code'
                      ? 'What should we build?'
                      : 'What should we work on?'}
                  </span>
                )}
              </Show>
            </ComposerGreeting>
          </div>
          <FloatRegionOrInline
            region="accessory"
            active={() => props.active !== false}
          >
            <div
              data-agent-new-composer={props.workspaceId}
              class="agents-view-portal agents-scope touch:px-(--mobile-chrome-gutter) pointer-events-auto min-w-0"
            >
              {composer()}
            </div>
          </FloatRegionOrInline>
          {props.belowComposer}
          <Show
            when={
              props.showUpdates &&
              props.updateSessions &&
              props.onOpenUpdateSession
            }
          >
            <AgentUpdatesStack
              home
              sessions={props.updateSessions ?? []}
              onOpenSession={(id) => props.onOpenUpdateSession?.(id)}
              onChatAbout={chatAboutUpdate}
            />
          </Show>
        </div>
      </section>
    </Show>
  );
}
