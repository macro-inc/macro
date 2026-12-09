import { kindForMode } from '@app/features/agents-view/core/agent-kind';
import {
  type ConversationDefaultProblem,
  defaultModelChoice,
  defaultModelLabel,
  resolveConversationDefault,
} from '@app/features/agents-view/core/conversation-defaults';
import type { AgentsMode } from '@app/features/agents-view/core/mode';
import {
  MACRO_PERSONA_ID,
  type RosterAgent,
} from '@app/features/agents-view/core/roster';
import { createAgentRosterSource } from '@app/features/agents-view/queries/agent-roster-source';
import { createComposerModels } from '@app/features/agents-view/queries/composer-models';
import {
  type ConversationDefaultsSource,
  createConversationDefaults,
} from '@app/features/agents-view/queries/conversation-defaults';
import { AgentModelPicker } from '@app/features/agents-view/views/agent-model-picker';
import { t } from '@app/lib/i18n';
import { useHasPaidAccess } from '@core/auth/license';
import { PAID_MODELS } from '@core/component/AI/constant';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button } from '@ui';
import { Show } from 'solid-js';
import { SettingsCard, SettingsRow, SettingsSection } from '../primitives';

type Hosts = {
  onConnect: (agent: RosterAgent) => void;
  onCreate: () => void;
};

/**
 * Settings › Agents › Defaults: the model or agent new conversations start
 * with, per composer mode. The composer's own selector picks either a model
 * (on Macro, or on the row's agent) or an agent (which fixes the runtime it
 * runs on). A model is saved as its release channel, so the default
 * follows the line's newest release; the picker leads with the channels.
 * Saves on pick; the composer still lets a conversation switch without
 * changing it.
 */
export function ConversationDefaultsSetting(props: Hosts) {
  const roster = createAgentRosterSource();
  const defaults = createConversationDefaults();
  return (
    <Show when={defaults.enabled()}>
      <SettingsSection
        title={t('agentControls.defaultsTitle')}
        target="Defaults"
        description={t('agentControls.defaultsDescription')}
      >
        <SettingsCard class="@container">
          <DefaultRow
            mode="chat"
            roster={roster.roster()}
            settling={roster.loading() || roster.availabilityLoading()}
            defaults={defaults}
            {...props}
          />
          <DefaultRow
            mode="code"
            roster={roster.roster()}
            settling={roster.loading() || roster.availabilityLoading()}
            defaults={defaults}
            {...props}
          />
        </SettingsCard>
      </SettingsSection>
    </Show>
  );
}

function DefaultRow(
  props: Hosts & {
    mode: AgentsMode;
    roster: RosterAgent[];
    settling: boolean;
    defaults: ConversationDefaultsSource;
  }
) {
  const hasPaidAccess = useHasPaidAccess();
  const agents = () =>
    props.roster.filter((agent) => agent.kind === kindForMode(props.mode));
  const saved = () => props.defaults.defaults()[props.mode];
  const savedAgent = () =>
    agents().find((agent) => agent.id === saved()?.agentId);
  /** Unset, it shows what a fresh account would start on. */
  const shown = () =>
    savedAgent() ??
    (saved()
      ? undefined
      : (agents().find((agent) => agent.id === MACRO_PERSONA_ID) ??
        agents().find((agent) => !agent.unavailableReason) ??
        agents()[0]));
  const catalog = createComposerModels(savedAgent);
  const resolved = () =>
    resolveConversationDefault({
      saved: saved(),
      agents: agents(),
      settling: props.settling,
      catalog: { available: catalog.available(), models: catalog.models() },
      paidModels: PAID_MODELS,
      hasPaidAccess: hasPaidAccess(),
    });

  const problemText = (problem: ConversationDefaultProblem) => {
    if (problem.kind === 'agent-missing')
      return t('agentControls.defaultAgentMissing');
    if (problem.kind === 'agent-unavailable')
      return problem.agent.unavailableReason ?? '';
    const model = defaultModelLabel(problem.model, catalog.models());
    return problem.needsPlan
      ? t('agentControls.defaultModelNeedsPlan', { model })
      : t('agentControls.defaultModelRetired', { model });
  };

  const save = async (agent: RosterAgent | undefined, model?: string) => {
    try {
      // Picking only an agent saves its own default, which then follows it.
      // A model is saved as its channel, so the default follows the
      // channel's newest release.
      const known = agent?.id === savedAgent()?.id ? catalog.models() : [];
      const value = agent
        ? {
            agentId: agent.id,
            model: model ? defaultModelChoice(model, known) : undefined,
          }
        : undefined;
      if (!(await props.defaults.save(props.mode, value))) return;
      toast.success(t('agentControls.defaultUpdated'));
    } catch {
      toast.failure(t('agentControls.defaultUpdateFailed'));
    }
  };

  const label = () =>
    props.mode === 'code'
      ? t('agentControls.defaultsCode')
      : t('agentControls.defaultsChat');
  const description = () => {
    const problem = resolved()?.problem;
    if (problem)
      return <span class="text-negative">{problemText(problem)}</span>;
    if (!saved())
      return props.mode === 'code'
        ? t('agentControls.defaultsNotSetCode')
        : t('agentControls.defaultsNotSetChat');
    const agent = savedAgent();
    return agent
      ? t('agentControls.defaultsRunsOn', { runtime: agent.runtime.label })
      : undefined;
  };

  return (
    <SettingsRow label={label()} description={description()} stackOnNarrow>
      <div
        role="group"
        aria-label={
          props.mode === 'code'
            ? t('agentControls.defaultsPickerCode')
            : t('agentControls.defaultsPickerChat')
        }
        class="flex min-w-0 items-center gap-2 @[460px]:justify-end"
      >
        <Show when={saved()}>
          <Button
            variant="ghost"
            size="sm"
            onClick={() =>
              fireAndForget(save(undefined), 'settings.conversation-defaults')
            }
          >
            {t('agentControls.defaultsReset')}
          </Button>
        </Show>
        <AgentModelPicker
          agents={agents()}
          selected={shown()}
          modelOverride={saved()?.model}
          loading={props.settling}
          openOnList
          onSelect={(agent, model) =>
            fireAndForget(save(agent, model), 'settings.conversation-defaults')
          }
          onConnect={props.onConnect}
          onCreate={props.onCreate}
        />
      </div>
    </SettingsRow>
  );
}
