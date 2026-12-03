import { t } from '@app/lib/i18n';
import ClockCounterIcon from '@icon/system/regular/clock-counter-clockwise.svg';
import { Button } from '@ui';
import { Show } from 'solid-js';
import type { MissingValue } from '../core/template-draft';
import { RoutineSurface } from './routine-editor';
import { MissingValueList } from './template-missing';

/**
 * A routine opened from someone's shared template, above its page: whose
 * template it is, how many of its values were filled in from the viewer's
 * workspace, and either what still needs their attention or Create routine
 * with everything as filled in. `updating`: the viewer's own routine
 * brought up to the template's new version, saved by Update routine.
 */
export function TemplateReview(props: {
  updating?: boolean;
  authorName: string;
  /** Every value the template sets. */
  total: number;
  /** Values it couldn't fill in, which the viewer fills in. */
  asked: number;
  missing: readonly MissingValue[];
  pending: boolean;
  onCreate(): void;
  onShow(fields: readonly string[]): void;
}) {
  const heading = () =>
    props.updating
      ? t('routineTemplates.updateHeading', { name: props.authorName })
      : t('routineTemplates.fromTemplateHeading', { name: props.authorName });
  const inferred = () =>
    t('routineTemplates.valuesInferred', {
      count: Math.max(0, props.total - props.asked),
    });
  const summary = () => {
    if (props.updating)
      return props.missing.length
        ? t('routineTemplates.updateAttention', {
            count: props.missing.length,
          })
        : t('routineTemplates.updateKept');
    if (props.missing.length)
      return t('routineTemplates.attentionSummary', {
        count: props.missing.length,
        inferred: inferred(),
      });
    if (props.asked)
      return t('routineTemplates.filledSummary', {
        count: props.asked,
        inferred: inferred(),
      });
    return t('routineTemplates.allInferred', { count: props.total });
  };
  return (
    <section aria-label={heading()}>
      <RoutineSurface>
        <div class="flex min-w-0 items-start gap-3 px-6 py-4 @max-[600px]/routine:flex-wrap @max-[600px]/routine:px-4">
          <ClockCounterIcon class="mt-0.5 size-4 shrink-0 text-ink-muted" />
          <div class="grid min-w-0 flex-1 gap-1.5 @max-[600px]/routine:basis-[calc(100%-1.75rem)]">
            <span class="text-base font-medium text-ink">{heading()}</span>
            <span class="text-sm text-ink-muted" role="status">
              {summary()}
            </span>
            <Show when={props.missing.length}>
              <MissingValueList missing={props.missing} onShow={props.onShow} />
            </Show>
          </div>
          <Show when={!props.missing.length}>
            <Button
              variant="primary"
              size="sm"
              class="shrink-0 @max-[600px]/routine:ml-7"
              disabled={props.pending}
              onClick={() => props.onCreate()}
            >
              <Show
                when={props.updating}
                fallback={
                  props.pending
                    ? t('routineTemplates.creating')
                    : t('routineTemplates.createRoutine')
                }
              >
                {props.pending
                  ? t('routineTemplates.updating')
                  : t('routineTemplates.updateRoutine')}
              </Show>
            </Button>
          </Show>
        </div>
      </RoutineSurface>
    </section>
  );
}
