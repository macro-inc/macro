import { t } from '@app/lib/i18n';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import { propertyPillClasses } from '@property/extractors/property-pill-classes';
import { type JSX, Match, Show, Switch, splitProps } from 'solid-js';
import { formatLength } from '../core/format-length';
import { formatNextPlan } from './plan-text';

type TimePillProps = Omit<
  JSX.ButtonHTMLAttributes<HTMLButtonElement>,
  'children'
> & {
  /** The task's Time logged, in minutes. */
  minutes: number;
  /** When the person's next planned session on the task starts. */
  next?: Date;
};

/** The task's Time logged as a pill in its property row; opens the Time panel. */
export function TimePill(props: TimePillProps): JSX.Element {
  const [local, rest] = splitProps(props, ['minutes', 'next', 'class']);
  const logged = () => local.minutes > 0;
  const length = () => formatLength(local.minutes);
  const next = () =>
    local.next ? formatNextPlan(local.next, new Date()) : undefined;
  const label = () => {
    const planned = next();
    if (logged() && planned) {
      return t('timeTracking.pillPlannedLabel', {
        length: length(),
        next: planned,
      });
    }
    if (planned)
      return t('timeTracking.pillPlannedOnlyLabel', { next: planned });
    if (logged()) return t('timeTracking.pillLabel', { length: length() });
    return t('timeTracking.pillEmptyLabel');
  };
  return (
    <button
      type="button"
      aria-haspopup="dialog"
      aria-label={label()}
      class={propertyPillClasses({
        variant: 'secondary',
        size: 'xs',
        empty: !logged() && !next(),
        class: local.class,
      })}
      {...rest}
    >
      <span class="inline-flex min-w-0 items-center gap-1">
        <Show when={logged() || !next()}>
          <ClockIcon class="size-3 touch:size-4 shrink-0" aria-hidden="true" />
        </Show>
        <Switch fallback={t('timeTracking.pill')}>
          <Match when={logged() && next()}>
            {(planned) => (
              <>
                <span class="tabular-nums">{length()}</span>
                <span aria-hidden="true">·</span>
                <PlannedMark />
                <span class="min-w-0 truncate">{planned()}</span>
              </>
            )}
          </Match>
          <Match when={next()}>
            {(planned) => (
              <>
                <PlannedMark />
                <span class="min-w-0 truncate">{planned()}</span>
              </>
            )}
          </Match>
          <Match when={logged()}>
            <span class="tabular-nums">{length()}</span>
          </Match>
        </Switch>
      </span>
    </button>
  );
}

function PlannedMark(): JSX.Element {
  return (
    <CalendarIcon class="size-3 touch:size-4 shrink-0" aria-hidden="true" />
  );
}
