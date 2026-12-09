import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Spinner } from '@ui/components/Spinner';
import { Show } from 'solid-js';
import { CREATOR_STEPS, type CreatorStep, stepNumber } from '../core/steps';

/**
 * The creator's footer: how the agent is paid for and the step, then Back
 * and the step's action (Next, or Add agent on the last step). The action
 * submits the creator's form.
 */
export function CreatorFooter(props: {
  step: CreatorStep;
  /** Adding on the last step; saving the face's picture before it. */
  busy: boolean;
  onBack: () => void;
  /** Back is off while adding, and once the agent was added. */
  canGoBack: boolean;
  /** Dismisses the creator from the first step. */
  onCancel?: () => void;
  /** False only while an Add request is in flight. */
  canDismiss?: boolean;
  /** Says which step this is; off where the header already says it. */
  showStep: boolean;
}) {
  const last = () => props.step === CREATOR_STEPS[CREATOR_STEPS.length - 1];
  return (
    <div
      data-agent-creator-footer
      class="flex items-center justify-between gap-3"
    >
      <div class="flex min-w-0 flex-col">
        <span class="text-sm font-medium text-ink">
          {t('agentCreator.payAsItWorks')}
        </span>
        <Show when={props.showStep}>
          <span class="text-xs text-ink-muted">
            {t('agentCreator.stepOf', {
              step: stepNumber(props.step),
              count: CREATOR_STEPS.length,
            })}
          </span>
        </Show>
      </div>
      <div class="flex shrink-0 items-center gap-2">
        <Show
          when={stepNumber(props.step) > 1}
          fallback={
            <Show when={props.onCancel}>
              {(cancel) => (
                <Button
                  type="button"
                  variant="ghost"
                  disabled={props.canDismiss === false}
                  onClick={() => cancel()()}
                >
                  {t('agentCreator.cancel')}
                </Button>
              )}
            </Show>
          }
        >
          <Button
            type="button"
            variant="ghost"
            disabled={!props.canGoBack}
            onClick={() => props.onBack()}
          >
            {t('agentCreator.back')}
          </Button>
        </Show>
        <Button
          type="submit"
          variant="primary"
          // Pressable while adding, so focus stays; the form ignores presses.
          aria-disabled={props.busy || undefined}
          aria-busy={props.busy || undefined}
          data-disabled={props.busy ? '' : undefined}
        >
          {/* Busy says so here, in place of a status line that would move the card. */}
          <Show
            when={props.busy}
            fallback={last() ? t('agentCreator.add') : t('agentCreator.next')}
          >
            <Spinner decorative class="size-4" />
            {last() ? t('agentCreator.adding') : t('agentCreator.saving')}
          </Show>
        </Button>
      </div>
    </div>
  );
}
