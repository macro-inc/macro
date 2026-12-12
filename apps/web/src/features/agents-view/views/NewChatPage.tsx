import { promptActionOf } from '@app/features/block-agent/component/prompt-action';
import { createRecentAgentSelections } from '@app/features/block-agent/context/recent-agent-selections';
import { requestRuntimeAccess } from '@app/features/runtime-sharing/core/request-access';
import { LocalRuntimePrompt } from '@app/features/settings/components/local-runtime-prompt';
import { t } from '@app/lib/i18n';
import {
  type InputAttachmentData,
  uploadInputAttachments,
} from '@channel/Input';
import { FloatRegionOrInline } from '@components/app/mobile/float-regions/FloatRegion';
import { PAID_MODELS } from '@core/component/AI/constant';
import {
  isChannelRef,
  resolveSelection,
  selectionChannel,
  selectionForModel,
} from '@core/component/AI/constant/model-channels';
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
import { toast } from '@core/component/Toast/Toast';
import { usePaywallState } from '@core/constant/PaywallState';
import { useSettingsState } from '@core/constant/SettingsState';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { uploadFile } from '@core/util/upload';
import type { AgentSessionEntity } from '@entity';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import ChatIcon from '@icon/system/regular/chat-circle.svg';
import CodeIcon from '@icon/system/regular/code.svg';
import AutoIcon from '@icon/system/regular/sparkle.svg';
import { useAgentCapabilitiesQuery } from '@queries/agents/capabilities';
import { chooseAgentMode } from '@queries/agents/mode-choice';
import { useAiBillingSummaryQuery } from '@queries/auth/ai-billing';
import type { PromptAttachment } from '@service-agent-harness/generated/schemas';
import { Tabs } from '@ui';
import { tourTarget } from '@ui/components/Tour';
import {
  children,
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
import { createChatUsage } from '../../usage/chat-usage';
import { ChatComposer } from '../components/ChatComposer';
import type { SelectorDefaultsState } from '../components/unified-model-selector/root';
import {
  type AgentKind,
  composerModeForAgent,
  kindForMode,
  modeForKind,
} from '../core/agent-kind';
import {
  type ConversationDefault,
  type ConversationDefaultProblem,
  defaultModelChoice,
  defaultModelLabel,
  isOnDefault,
  resolveConversationDefault,
} from '../core/conversation-defaults';
import {
  type AgentsMode,
  agentsModeLabel,
  type ComposerMode,
} from '../core/mode';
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
import { createConversationDefaults } from '../queries/conversation-defaults';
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
  /** A concrete model id: a channel selection is resolved before it gets here. */
  modelOverride?: string;
  /** The release channel the model was chosen through, for the create's trace. */
  modelChannel?: string;
  /** The catalog was still loading, so an in-memory agent runs its persona default. */
  modelFallback?: boolean;
  effortOverride?: { configId: string; value: string };
  speedOverride?: { configId: string; value: string };
  onDelivered?: () => void;
  onFailure?: () => void;
};

/** Whether the catalog can run a selection: a pinned model it lists, or a channel it has a member of. */
function offers(
  models: readonly { id: string }[],
  selection: string | undefined
): boolean {
  const id = resolveSelection(selection, models);
  return id !== undefined && models.some((option) => option.id === id);
}

/** One agent choice determines the session kind, default model, and repository context. */
export function NewChatPage(props: {
  /** The phone accessory: collapses on blur, settings drawer inside. */
  compact?: boolean;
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
   * Auto, Chat, or Code; Chat and Code also limit the agents offered.
   * Uncontrolled callers start in Auto.
   */
  mode?: ComposerMode;
  onModeChange?: (mode: ComposerMode) => void;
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
  /**
   * A notice in the space above the greeting, such as the integrations outage
   * notice: it showing or going away never moves the composer.
   */
  notice?: JSX.Element;
}) {
  const userId = useUserId();
  const billing = useAiBillingSummaryQuery();
  const usage = createChatUsage();
  const notice = children(() => props.notice);
  const { openSettings } = useSettingsState();
  const { showPaywall } = usePaywallState();
  const conversationDefaults = createConversationDefaults();
  const recentAgents = createMemo(() => createRecentAgentSelections(userId()));
  const repositories = createRecentRepositories(userId());
  const preferredInmem = createMemo(() => createPreferredInmemModel(userId()));
  const preferredEffort = createMemo(() => createPreferredEffort(userId()));
  const keptModels = createMemo(() => createKeptAgentModels(userId()));
  const ownMode = createWorkspaceMode();
  const mode = () => props.mode ?? ownMode.mode();
  const auto = () => mode() === 'auto';
  /** Auto shows and prepares the chat agent; a prompt it sends to Code starts the coding agent. */
  const agentsMode = (): AgentsMode => (mode() === 'code' ? 'code' : 'chat');
  const optionsFor = (kind: AgentsMode) =>
    props.roster.filter((agent) => agent.kind === kindForMode(kind));
  const options = () => optionsFor(agentsMode());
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
  // A switch between Chat and Code, not Auto appearing once the flags load.
  const agentKind = createMemo(agentsMode);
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
  /**
   * The user's saved default for a mode, checked against the agents they can
   * start. `catalog` is the default agent's model catalog when it is loaded;
   * without one the saved model is kept as is.
   */
  const resolvedDefault = (
    kind: AgentsMode,
    catalog?: { available: boolean; models: readonly { id: string }[] }
  ) =>
    resolveConversationDefault({
      saved: conversationDefaults.defaults()[kind],
      agents: optionsFor(kind),
      settling: Boolean(props.rosterLoading || props.availabilityLoading),
      catalog: catalog ?? { available: false, models: [] },
      paidModels: PAID_MODELS,
      hasPaidAccess: billing.isSuccess && billing.data.tier !== 'free',
    });

  /**
   * The picked agent, else the saved default, else the last one used, else
   * Macro, else any that can start.
   */
  const preferredAgent = (kind: AgentsMode, picked?: string) => {
    const options = optionsFor(kind);
    // Falling back to Macro before availability is known would open the
    // compact composer, then swap to the last agent's layout once it settles.
    const settling = props.rosterLoading || props.availabilityLoading;
    const saved = resolvedDefault(kind)?.agent?.id;
    const recent = recentAgents()
      .ids()
      .find((id) =>
        options.some(
          (agent) => agent.id === id && (settling || !agent.unavailableReason)
        )
      );
    for (const wanted of [picked, saved, recent, MACRO_PERSONA_ID]) {
      const agent = options.find((option) => option.id === wanted);
      if (agent) return agent;
    }
    return options.find((agent) => !agent.unavailableReason) ?? options[0];
  };
  const selected = createMemo(() => preferredAgent(agentsMode(), agentId()));
  const selectedCatalog = createComposerModels(selected);
  // Auto starts the coding default with its own catalog; loaded only when a
  // saved coding default names a model that the catalog could retire.
  const autoCoderCatalog = createComposerModels(() =>
    auto() && conversationDefaults.defaults().code?.model
      ? preferredAgent('code')
      : undefined
  );
  /** The coding default's model choice for an Auto send to `coder`, while it is offered. */
  const autoCoderSelection = (coder: RosterAgent) => {
    const resolved = resolvedDefault('code', {
      available: autoCoderCatalog.available(),
      models: autoCoderCatalog.models(),
    });
    return resolved?.agent?.id === coder.id ? resolved.model : undefined;
  };
  /** That choice as the model to send: a channel becomes its newest release now. */
  const autoCoderModel = (coder: RosterAgent) =>
    resolveSelection(autoCoderSelection(coder), autoCoderCatalog.models());
  const macro = () => options().find((agent) => agent.id === MACRO_PERSONA_ID);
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
          (available && !offers(models, kept))
        ) {
          preferences.forget(agent.id);
        }
      }
    )
  );
  /** The mode's saved default, checked against the selected agent's catalog. */
  const currentDefault = () =>
    resolvedDefault(agentsMode(), {
      available: selectedCatalog.available(),
      models: selectedCatalog.models(),
    });
  /**
   * The saved default's model when the selected agent is the default one; it
   * replaces the remembered choices (kept pins, the last Macro model) that
   * otherwise start a conversation. `undefined` when no default applies.
   */
  const appliedDefault = (): { model?: string } | undefined => {
    const resolved = currentDefault();
    if (!resolved?.agent || resolved.agent.id !== selected()?.id) return;
    return { model: resolved.model };
  };
  /** What the user picked for the selected agent, a channel or a pinned model, if anything. */
  const pickedSelection = () => {
    const agent = selected();
    if (!agent) return;
    const applied = appliedDefault();
    if (applied) return modelOverride() ?? applied.model;
    if (agent.id === MACRO_PERSONA_ID)
      return modelOverride() ?? preferredInmem().model();
    return modelOverride() ?? keptModels().model(agent.id);
  };
  /**
   * The selection the composer sends, before a channel is resolved to its
   * newest model. In-memory choices come from the owner's catalog; other
   * runtimes keep their rules.
   */
  const composerSelection = createMemo(() => {
    const agent = selected();
    if (!agent) return;
    const custom = agent.id !== MACRO_PERSONA_ID;
    const applied = appliedDefault();
    const kept = custom && !applied ? keptModels().model(agent.id) : undefined;
    const preferred = modelOverride() ?? applied?.model ?? kept;
    const models = selectedCatalog.models();
    // A kept model was selected from a prior catalog. A pending discovery is
    // not retirement and must not replace that choice with the server default.
    if (custom && preferred && !selectedCatalog.available()) return preferred;
    if (agent.harness !== 'macro-inmem' && agent.harness !== 'in-memory') {
      if (
        kept &&
        !modelOverride() &&
        selectedCatalog.available() &&
        !offers(models, kept)
      )
        return;
      return preferred;
    }
    const model =
      preferred ??
      (custom || applied ? agent.defaultModel : preferredInmem().model());
    return offers(models, model) ? model : selectedCatalog.currentModel();
  });
  /** The concrete model to send: a channel becomes its newest model in the live catalog. */
  const composerModelOverride = createMemo(() =>
    resolveSelection(composerSelection(), selectedCatalog.models())
  );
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
  // Auto holds the send while the backend picks Chat or Code.
  const [choosingMode, setChoosingMode] = createSignal(false);
  const localRuntime = () => selected()?.harness === 'macrod';
  // A resident (a chat agent on a machine) takes no repository.
  const canSelectRepository = () =>
    selected()?.kind === 'coder' &&
    (selected()?.harness === 'cursor' || localRuntime());
  const blocked = () => {
    if (choosingMode()) return 'Choosing Chat or Code…';
    const agent = selected();
    if (!agent) return 'Choose an agent to start';
    if (agent.unavailableReason) return agent.unavailableReason;
    // A channel resolves against the live catalog; sending before it loads
    // would silently run the server default instead.
    if (isChannelRef(pickedSelection()) && selectedCatalog.pending())
      return t('agentControls.loadingModels');
    // A session started with no model runs the agent's saved default
    // (Cursor's account default, a machine's own), so a channel whose model
    // list failed to load must not send.
    if (isChannelRef(composerSelection()) && !composerModelOverride())
      return t('agentControls.modelsUnavailable');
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
    // restart the local runtime (one click on desktop) or re-pair it.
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

  /** Starts the user's usual coding agent when the prompt needs one, else the chat agent. */
  const sendAuto = async (
    prompt: string,
    attachments: InputAttachmentData[]
  ) => {
    const coder = preferredAgent('code');
    if (!prompt.trim() || !coder || coder.unavailableReason) {
      start(prompt, attachments);
      return;
    }
    const submittedUserId = userId();
    setChoosingMode(true);
    const chosen = await chooseAgentMode(prompt);
    setChoosingMode(false);
    // A different account signed in meanwhile; this prompt was not theirs.
    if (userId() !== submittedUserId) return;
    start(prompt, attachments, chosen === 'code' ? coder : undefined);
  };

  /** The release channel a sent model was picked through, for the create's trace. */
  const modelChannel = (model: string | undefined) =>
    model ? selectionChannel(composerSelection()) : undefined;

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
    const model = coder ? autoCoderModel(coder) : composerModelOverride();
    // The coding default's channel resolves against the coder's own list;
    // without that list the session would run the coder's own default, so
    // the prompt goes back to the composer instead.
    if (
      coder &&
      isChannelRef(autoCoderSelection(coder)) &&
      !model &&
      !autoCoderCatalog.available()
    ) {
      if (!draft()) setDraft(prompt);
      toast.failure(
        autoCoderCatalog.pending()
          ? t('agentControls.loadingModels')
          : t('agentControls.modelsUnavailable')
      );
      return;
    }
    const channel = coder
      ? selectionChannel(autoCoderSelection(coder))
      : modelChannel(model);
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
      ...(channel ? { modelChannel: channel } : {}),
      ...(inMemory && !model && (coder || selectedCatalog.pending())
        ? { modelFallback: true }
        : {}),
      effortOverride: coder ? undefined : effortOverride(),
      ...(inMemory && speedOverride()
        ? { speedOverride: speedOverride() }
        : {}),
    });
    // Clear only the one-shot choices; account-scoped kept models and effort
    // stay. With a saved default, the next conversation starts from it again.
    if (modelOverride()) setModelOverride(undefined);
    if (conversationDefaults.defaults()[agentsMode()]) setAgentId(undefined);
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
    // Effort is remembered per concrete model, so a channel forgets its latest's.
    const catalog =
      agent.id === MACRO_PERSONA_ID && macro()
        ? macroCatalog.models()
        : selectedCatalog.models();
    const resolved = resolveSelection(model, catalog);
    if (resolved && (harness === 'in-memory' || harness === 'cursor')) {
      preferredEffort().forget(JSON.stringify({ harness, model: resolved }));
    }
    if (harness === 'in-memory') setPreferredSpeed('standard');
  };

  /** A selector pick, switching modes when the agent is of the other kind. */
  const pickAgent = (agent: RosterAgent) => {
    const next = composerModeForAgent(mode(), agent.kind);
    if (next !== mode()) setMode(next);
    selectAgent(agent);
  };

  // An @mentioned agent becomes the active one, switching to its mode, as
  // mentioning it in a channel starts it; the mention stays in the prompt.
  // An unavailable one is selected too, so the send is blocked with its
  // reason instead of going to another agent. The last agent picked wins.
  // Mentioning the agent already active changes nothing, so a model picked
  // for it stays.
  const activateMentioned = (agent: RosterAgent) => {
    const agentMode = modeForKind(agent.kind);
    if (agent.id === selected()?.id && mode() === agentMode) return;
    if (mode() !== agentMode) setMode(agentMode);
    selectAgent(agent);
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
  const suggestedModels = createMemo(() =>
    (macro() ? macroCatalog.models() : selectedCatalog.models()).map(
      (option) => ({
        id: option.id,
        label: modelLabel(option.id, option.name, option.description),
        group: option.group ?? undefined,
      })
    )
  );
  /** The sentence for a default that isn't the one starting, by why. */
  const problemNotice = (problem: ConversationDefaultProblem) => {
    if (problem.kind === 'agent-missing')
      return t('agentControls.defaultAgentMissing');
    if (problem.kind === 'agent-unavailable')
      return t('agentControls.defaultAgentUnavailable', {
        agent: problem.agent.name,
      });
    const model = defaultModelLabel(problem.model, selectedCatalog.models());
    return problem.needsPlan
      ? t('agentControls.defaultModelNeedsPlan', { model })
      : t('agentControls.defaultModelRetired', { model });
  };
  /** A default's name as the trigger shows it: the agent, or Macro's model. */
  const defaultLabel = (saved: ConversationDefault) => {
    const agent = optionsFor(agentsMode()).find(
      (option) => option.id === saved.agentId
    );
    if (!agent) return;
    if (agent.id !== MACRO_PERSONA_ID) return agent.name;
    const model = saved.model ?? agent.defaultModel;
    return model
      ? defaultModelLabel(model, selectedCatalog.models())
      : catalogModelLabel(model, selectedCatalog.models());
  };
  const saveDefault = async (
    mode: AgentsMode,
    value: ConversationDefault | undefined,
    previous: ConversationDefault | undefined
  ) => {
    try {
      if (!(await conversationDefaults.save(mode, value))) return false;
    } catch {
      toast.failure(t('agentControls.defaultUpdateFailed'));
      return false;
    }
    toast.success(t('agentControls.defaultUpdated'), {
      dismissStyle: 'icon',
      actionLayout: 'inline',
      actions: [
        {
          label: t('agentControls.undo'),
          icon: ArrowCounterClockwise,
          onClick: () =>
            fireAndForget(
              saveDefault(mode, previous, value),
              'agents.conversation-defaults'
            ),
        },
      ],
    });
    return true;
  };
  /** Saves the composer's agent and model as the default for its mode. */
  const setCurrentAsDefault = () => {
    const agent = selected();
    if (!agent) return false;
    const mode = agentsMode();
    const model = composerModelOverride();
    // A model picked here is saved as its channel, so the default follows
    // the channel's newest release. Otherwise the agent's own default is
    // saved as such, so the default follows the agent's.
    const choice =
      modelOverride() ?? (model !== agent.defaultModel ? model : undefined);
    const value = {
      agentId: agent.id,
      model: choice
        ? defaultModelChoice(choice, selectedCatalog.models())
        : undefined,
    };
    const saving = saveDefault(
      mode,
      value,
      conversationDefaults.defaults()[mode]
    );
    // An older release saves as its channel, so the conversation moves onto
    // the default it just saved rather than reading as a swap away from it.
    if (value.model === choice) return saving;
    const settle = async () => {
      const saved = await saving;
      if (saved) setModelOverride(undefined);
      return saved;
    };
    return settle();
  };
  /** Back to the saved default, dropping this conversation's picks. */
  const useDefault = () => {
    setPendingMention(undefined);
    setAgentId(undefined);
    setModelOverride(undefined);
  };
  const defaultsState = (): SelectorDefaultsState | undefined => {
    if (!conversationDefaults.enabled() || !conversationDefaults.loaded())
      return;
    const mode = agentsMode();
    const resolved = currentDefault();
    const base = {
      mode,
      onSetDefault: setCurrentAsDefault,
      onUseDefault: useDefault,
      onOpenSettings: () => openSettings('Agents'),
      onUpgrade: () => showPaywall(),
    };
    if (!resolved) return { ...base, status: 'unset' };
    const agent = selected();
    // A pick moves off a default that can't start; only then is it a swap.
    const picked = agentId() !== undefined || modelOverride() !== undefined;
    const onDefault =
      (!picked && appliedDefault() !== undefined && !resolved.problem) ||
      (agent !== undefined &&
        isOnDefault(
          resolved.saved,
          { agentId: agent.id, model: composerModelOverride() },
          agent.defaultModel,
          selectedCatalog.models()
        ));
    if (resolved.problem && !picked) {
      return {
        ...base,
        status: 'unavailable',
        notice: problemNotice(resolved.problem),
        needsPlan:
          resolved.problem.kind === 'model-unavailable' &&
          resolved.problem.needsPlan,
      };
    }
    if (onDefault) return { ...base, status: 'current' };
    return { ...base, status: 'swapped', label: defaultLabel(resolved.saved) };
  };
  /** Said under the composer while the default can't start as saved. */
  const defaultNotice = () => {
    const state = defaultsState();
    return state?.status === 'unavailable' ? state.notice : undefined;
  };

  /**
   * What the selector checks: the user's own pick as they made it, else the
   * model the composer falls back to, read as its channel while it is the
   * channel's newest.
   */
  const selectorSelection = createMemo(() => {
    const selection = composerSelection();
    if (selection && selection === pickedSelection()) return selection;
    const model =
      composerModelOverride() ??
      selected()?.defaultModel ??
      selectedCatalog.currentModel();
    // Read the model against the selected agent's own catalog (Cursor's list
    // for Cursor), not Macro's suggestions.
    return model ? selectionForModel(model, catalogModels()) : undefined;
  });
  const agentSelector = () => (
    <UnifiedModelSelector
      state={{
        agent: selected(),
        // Every agent, whatever the mode: picking one of the other kind
        // switches to its mode, as an @mention does.
        agents: props.roster.filter((agent) => agent.id !== MACRO_PERSONA_ID),
        model:
          composerModelOverride() ??
          selected()?.defaultModel ??
          selectedCatalog.currentModel(),
        selection: selectorSelection(),
        models: catalogModels(),
        suggestedModels: suggestedModels(),
        suggestedDisabled: Boolean((macro() ?? selected())?.unavailableReason),
        suggestedSelected: selected()?.id === MACRO_PERSONA_ID,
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
            keptModels().model(selected()!.id) === composerSelection()
        ),
        onKeepModel: (keep) => {
          const agent = selected();
          const model = composerSelection();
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
          const agent =
            options().find((option) => option.id === MACRO_PERSONA_ID) ??
            selected();
          if (!agent || agent.unavailableReason) return false;
          selectPickerModel(agent, model);
          return true;
        },
        onAgent: (agent) => pickAgent(agent),
        onConnect: connect,
        onCreate: () => props.onOpenRoster(coding() ? 'coder' : 'agent'),
        onEffort: rememberEffort,
        onSpeed: setPreferredSpeed,
        onFocusScopeChange: setModelSelectorActive,
        onCloseAutoFocus: restoreInputFocus,
        defaults: defaultsState(),
      }}
    />
  );

  const setMode = (next: ComposerMode) => {
    setPendingMention(undefined);
    // A model picked for the other mode's agent does not carry over.
    setModelOverride(undefined);
    if (props.onModeChange) props.onModeChange(next);
    else ownMode.setMode(next);
  };

  const phoneComposer = () => !!props.compact && isTouchDevice();
  // Full new-session views share Home's below-composer mode/repository row.
  // Only the collapsed phone accessory keeps its compact upper drawer.
  const homeLayout = () => !props.compact;
  const modeSwitch = () => (
    <div
      ref={tourTarget(AGENTS_TOUR.modeSwitch)}
      // Home's row doesn't wrap, so its switch shrinks to fit narrow windows.
      class={homeLayout() ? 'min-w-0' : 'shrink-0'}
    >
      <Tabs
        aria-label={t('agentsView.conversationMode')}
        options={[
          ...(ownMode.autoAvailable()
            ? [
                {
                  value: 'auto' as const,
                  label: agentsModeLabel('auto'),
                  icon: AutoIcon,
                },
              ]
            : []),
          { value: 'chat', label: agentsModeLabel('chat'), icon: ChatIcon },
          { value: 'code', label: agentsModeLabel('code'), icon: CodeIcon },
        ]}
        {...(homeLayout()
          ? {
              variant: 'track' as const,
              fullWidth: true,
              class: ownMode.autoAvailable()
                ? 'w-72 max-w-full touch:w-36'
                : 'w-56 max-w-full touch:w-24',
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
      controlsOpen={
        repositoryPickerActive() || modelSelectorActive() || usage.open()
      }
      registerFocus={(focus) => {
        focusInput = focus;
        props.registerFocus?.(focus);
      }}
      draft={draft()}
      onDraftChange={setDraft}
      blockedReason={blocked()}
      selector={
        // Auto picks the agent per prompt, so it has no agent, model, or effort to choose.
        <div class="flex min-w-0 items-center gap-1">
          {usage.meter()}
          <div class="flex min-w-0 items-center gap-1" hidden={auto()}>
            {agentSelector()}
          </div>
        </div>
      }
      drawer={
        <div
          class="flex min-w-0 items-center gap-2"
          classList={{
            'w-full': isTouchDevice() || homeLayout(),
            'flex-wrap not-touch:justify-end': !homeLayout(),
          }}
        >
          {modeSwitch()}
          <Show when={coding()}>
            <div
              class="min-w-0"
              classList={{
                'w-60 max-w-full': !phoneComposer() && !homeLayout(),
                'flex-1 touch:[&>div]:justify-end': homeLayout(),
                'w-fit max-w-[calc(100%_-_96px)]': phoneComposer(),
              }}
            >
              {repositoryPicker()}
            </div>
          </Show>
        </div>
      }
      drawerOpen
      placeholder={coding() ? t('agentsView.describeBuild') : undefined}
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
    <Show
      when={!props.compact}
      fallback={
        <>
          {usage.notice()}
          {composer()}
        </>
      }
    >
      <section
        class="page newchat"
        data-active
        aria-label={t('agentsView.newConversation')}
      >
        <Show when={notice()}>
          <div class="notice">{notice()}</div>
        </Show>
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
              {usage.notice()}
              <LocalRuntimePrompt />
              {composer()}
            </div>
          </FloatRegionOrInline>
          <Show when={!auto() && defaultNotice()}>
            {(notice) => (
              <p
                role="status"
                class="px-2 text-xs text-ink-muted touch:px-(--mobile-chrome-gutter)"
              >
                {notice()}
              </p>
            )}
          </Show>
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
