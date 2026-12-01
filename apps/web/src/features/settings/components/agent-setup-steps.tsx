import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import WarningCircleIcon from '@icon/system/regular/warning-circle.svg';
import { cn, Spinner } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import type { AgentSetupStage } from '../core/team-agent-setup';

/**
 * An agent's setup as a list of steps: done ones checked, the current one
 * spinning, a failed one marked, and the rest waiting.
 */
export function AgentSetupSteps(props: { stages: readonly AgentSetupStage[] }) {
  return (
    <ol class="flex w-full flex-col gap-3">
      <For each={props.stages}>
        {(stage) => (
          <li
            data-setup-stage={stage.id}
            data-setup-state={stage.state}
            aria-current={stage.state === 'current' ? 'step' : undefined}
            class="flex items-start gap-3"
          >
            <span class="flex size-5 shrink-0 items-center justify-center">
              <Switch
                fallback={
                  <span
                    aria-hidden="true"
                    class="size-4 rounded-full border border-edge-muted"
                  />
                }
              >
                <Match when={stage.state === 'done'}>
                  <CheckCircleIcon
                    aria-hidden="true"
                    class="size-5 text-success"
                  />
                </Match>
                <Match when={stage.state === 'current'}>
                  <Spinner size="sm" decorative />
                </Match>
                <Match when={stage.state === 'failed'}>
                  <WarningCircleIcon
                    aria-hidden="true"
                    class="size-5 text-failure"
                  />
                </Match>
              </Switch>
            </span>
            <span class="flex min-w-0 flex-col">
              <span
                class={cn(
                  'text-sm',
                  stage.state === 'upcoming' || stage.state === 'skipped'
                    ? 'text-ink-muted'
                    : 'text-ink'
                )}
              >
                {stage.label}
              </span>
              <Show when={stage.detail}>
                <span class="text-xs text-ink-muted">{stage.detail}</span>
              </Show>
            </span>
          </li>
        )}
      </For>
    </ol>
  );
}
