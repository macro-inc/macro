import { t } from '@app/lib/i18n';
import CheckIcon from '@icon/system/regular/check.svg';
import { cn } from '@ui';
import { For, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { CREATOR_STEPS, type CreatorStep } from '../core/steps';

export function stepLabel(step: CreatorStep): string {
  return match(step)
    .with('name', () => t('agentCreator.stepName'))
    .with('confirm', () => t('agentCreator.stepConfirm'))
    .exhaustive();
}

/**
 * Where the creator is: each step, done ones checked and the current one
 * marked. Not a control; Back and Next move between steps.
 */
export function CreatorSteps(props: { step: CreatorStep }) {
  const current = () => CREATOR_STEPS.indexOf(props.step);
  return (
    <ol
      aria-label={t('agentCreator.steps')}
      class="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm"
    >
      <For each={CREATOR_STEPS}>
        {(step, index) => (
          <li
            aria-current={index() === current() ? 'step' : undefined}
            class={cn(
              'flex items-center gap-1.5',
              index() === current() ? 'font-medium text-ink' : 'text-ink-muted'
            )}
          >
            <Show
              when={index() < current()}
              fallback={
                <span
                  aria-hidden="true"
                  class={cn(
                    'flex size-4 items-center justify-center rounded-full text-[10px] leading-none',
                    index() === current()
                      ? 'bg-ink text-surface'
                      : 'border border-edge-muted text-ink-muted'
                  )}
                >
                  {index() + 1}
                </span>
              }
            >
              <CheckIcon aria-hidden="true" class="size-4 text-accent" />
            </Show>
            {stepLabel(step)}
          </li>
        )}
      </For>
    </ol>
  );
}
