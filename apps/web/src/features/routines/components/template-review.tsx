import { t } from '@app/lib/i18n';
import ClockCounterIcon from '@icon/system/regular/clock-counter-clockwise.svg';
import { Button } from '@ui';
import { Show } from 'solid-js';
import { RoutineSurface } from './routine-editor';

/**
 * A routine opened from someone's shared template, above its page: whose
 * template it is and, once nothing is left to pick, Create routine with
 * everything the template filled in.
 */
export function TemplateReview(props: {
  authorName: string;
  /** How many of the author's items the viewer must still pick their own for. */
  remaining: number;
  pending: boolean;
  onCreate(): void;
}) {
  const heading = () =>
    t('routineTemplates.fromTemplateHeading', { name: props.authorName });
  return (
    <section aria-label={heading()}>
      <RoutineSurface class="flex-row items-center gap-3 px-6 py-4 @max-[600px]/routine:flex-wrap @max-[600px]/routine:px-4">
        <ClockCounterIcon class="size-4 shrink-0 text-ink-muted" />
        <div class="grid min-w-0 flex-1 gap-0.5">
          <span class="text-base font-medium text-ink">{heading()}</span>
          <Show when={props.remaining}>
            {(count) => (
              <span class="text-sm text-ink-muted" role="status">
                {t('routineTemplates.pickRemaining', { count: count() })}
              </span>
            )}
          </Show>
        </div>
        <Show when={!props.remaining}>
          <Button
            variant="primary"
            size="sm"
            class="shrink-0 @max-[600px]/routine:ml-7"
            disabled={props.pending}
            onClick={() => props.onCreate()}
          >
            {props.pending
              ? t('routineTemplates.creating')
              : t('routineTemplates.createRoutine')}
          </Button>
        </Show>
      </RoutineSurface>
    </section>
  );
}
