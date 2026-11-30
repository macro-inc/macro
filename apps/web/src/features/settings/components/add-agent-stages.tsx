import { t } from '@app/lib/i18n';
import CheckIcon from '@icon/system/regular/check.svg';
import { cn, Spinner } from '@ui';
import { For, Match, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { ADD_AGENT_STAGES, type AddAgentStage } from '../core/team-agent-add';

type StageState = 'done' | 'current' | 'upcoming';

function stageLabel(stage: AddAgentStage, name: string): string {
  return match(stage)
    .with('purchase', () => t('teamAgents.stagePurchase'))
    .with('computer', () => t('teamAgents.stageComputer'))
    .with('agent', () => t('teamAgents.stageAgent', { name }))
    .exhaustive();
}

/**
 * The create's stages, from buying the computer to the agent coming online:
 * done ones with a check, the current one with a spinner. Ready isn't a
 * stage: the dialog closes into the agent's DM when it is.
 */
export function AddAgentStages(props: { stage: AddAgentStage; name: string }) {
  const stateOf = (stage: AddAgentStage): StageState => {
    const at = ADD_AGENT_STAGES.indexOf(props.stage);
    const index = ADD_AGENT_STAGES.indexOf(stage);
    if (index < at) return 'done';
    return index === at ? 'current' : 'upcoming';
  };

  return (
    <ol
      aria-label={t('teamAgents.stagesLabel')}
      data-add-agent-stage={props.stage}
      class="flex flex-col gap-2 text-sm"
    >
      <For each={ADD_AGENT_STAGES}>
        {(stage) => (
          <li
            class={cn(
              'flex items-center gap-2',
              stateOf(stage) === 'current' && 'text-ink',
              stateOf(stage) === 'done' && 'text-ink-muted',
              stateOf(stage) === 'upcoming' && 'text-ink-extra-muted'
            )}
            aria-current={stateOf(stage) === 'current' ? 'step' : undefined}
          >
            <span class="flex size-3.5 shrink-0 items-center justify-center">
              <Switch
                fallback={
                  <span
                    aria-hidden="true"
                    class="size-1.5 shrink-0 rounded-full border border-ink-extra-muted"
                  />
                }
              >
                <Match when={stateOf(stage) === 'done'}>
                  <CheckIcon
                    aria-hidden="true"
                    class="size-3.5 shrink-0 text-ink-muted"
                  />
                </Match>
                <Match when={stateOf(stage) === 'current'}>
                  <Spinner size="sm" decorative class="size-3.5 text-ink" />
                </Match>
              </Switch>
            </span>
            <span class="min-w-0 flex-1">{stageLabel(stage, props.name)}</span>
          </li>
        )}
      </For>
    </ol>
  );
}
