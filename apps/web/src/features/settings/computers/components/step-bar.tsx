import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import MinusIcon from '@icon/system/regular/minus.svg';
import { cn } from '@ui';
import { For, type JSX, Show } from 'solid-js';

/** Where a step of a multi-step flow is. */
export type StepBarState = 'done' | 'current' | 'upcoming' | 'skipped';

export type StepBarStep = {
  label: string;
  state: StepBarState;
  /** After the label, such as "Skipped"; hidden on phones by the caller. */
  note?: JSX.Element;
};

/**
 * A flow's steps on one line: done ones carry a check, the current one is in
 * ink with an accent dot, and a skipped one is muted with a dash. Not a
 * control; the flow's own buttons move between steps.
 */
export function StepBar(props: {
  label: string;
  steps: readonly StepBarStep[];
}) {
  return (
    <ol
      aria-label={props.label}
      class="flex flex-wrap items-center gap-x-1.5 gap-y-1 text-xs"
    >
      <For each={props.steps}>
        {(step, index) => (
          <li
            class={cn(
              'flex items-center gap-1.5',
              step.state === 'current' && 'font-medium text-ink',
              step.state === 'done' && 'text-ink-muted',
              (step.state === 'upcoming' || step.state === 'skipped') &&
                'text-ink-extra-muted'
            )}
            aria-current={step.state === 'current' ? 'step' : undefined}
          >
            <Show when={index() > 0}>
              <CaretRightIcon
                aria-hidden="true"
                class="size-3 shrink-0 text-ink-extra-muted"
              />
            </Show>
            {/* Skipped, not cancelled: a dash, never struck through. */}
            <Show
              when={step.state !== 'skipped'}
              fallback={
                <MinusIcon
                  aria-hidden="true"
                  class="size-3 shrink-0 text-ink-extra-muted"
                />
              }
            >
              <Show
                when={step.state === 'done'}
                fallback={
                  <span
                    aria-hidden="true"
                    class={cn(
                      'size-1.5 shrink-0 rounded-full',
                      step.state === 'current'
                        ? 'bg-accent'
                        : 'border border-ink-extra-muted'
                    )}
                  />
                }
              >
                <CheckIcon aria-hidden="true" class="size-3 shrink-0" />
              </Show>
            </Show>
            <span>
              {step.label}
              {step.note}
            </span>
          </li>
        )}
      </For>
    </ol>
  );
}
