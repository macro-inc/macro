import { t } from '@app/lib/i18n';
import { For } from 'solid-js';

type StepId = 'set-up' | 'place-fields' | 'review';

const STEPS: readonly StepId[] = ['set-up', 'place-fields', 'review'];

function stepLabel(step: StepId): string {
  if (step === 'set-up') return t('contracts.stepSetUp');
  if (step === 'place-fields') return t('contracts.placeFields');
  return t('contracts.reviewAndSend');
}

/** Where a new packet is in its three steps, as a page header shows it. */
export function PacketSteps(props: { current: StepId }) {
  return (
    <ol
      aria-label={t('contracts.packetSteps')}
      class="flex items-center gap-2.5 text-sm font-medium"
    >
      <For each={STEPS}>
        {(step, index) => {
          const current = () => step === props.current;
          return (
            <>
              {index() > 0 && (
                <li aria-hidden="true" class="h-px w-5 shrink-0 bg-edge" />
              )}
              <li
                aria-current={current() ? 'step' : undefined}
                class="flex items-center gap-2"
                classList={{
                  'text-ink': current(),
                  'text-ink-extra-muted': !current(),
                }}
              >
                <span
                  class="flex size-5 shrink-0 items-center justify-center rounded-full text-xs tabular-nums"
                  classList={{
                    'bg-ink font-semibold text-surface': current(),
                    'border border-edge': !current(),
                  }}
                >
                  {index() + 1}
                </span>
                {stepLabel(step)}
              </li>
            </>
          );
        }}
      </For>
    </ol>
  );
}
