import { formatLocale, t } from '@app/lib/i18n';
import { Key } from '@solid-primitives/keyed';
import { type JSX, Match, Show, Switch } from 'solid-js';
import { formatLength } from '../core/format-length';
import { groupPlannedByDay, type PlannedSpan } from '../core/planned-days';
import { dayLabel, type EntryPerson } from './entry-list';

type PlannedListProps<T extends PlannedSpan> = {
  sessions: readonly T[];
  /** The device's calendar day, `YYYY-MM-DD`. */
  today: string;
  /** Whose plans these are: plans are each person's own. */
  viewerId: string;
  person: EntryPerson;
  /** Wraps one session's row with the actions the view offers for it. */
  row?: (session: T, content: JSX.Element) => JSX.Element;
  /** Controls placed at the end of a session's row. */
  actions?: (session: T) => JSX.Element;
};

function clockSpan(session: PlannedSpan): string {
  return new Intl.DateTimeFormat(formatLocale(), {
    hour: 'numeric',
    minute: '2-digit',
  }).formatRange(new Date(session.startsAt), new Date(session.endsAt));
}

/** One planned session, laid out like a logged entry's row. */
function PlannedRow<T extends PlannedSpan>(props: {
  session: T;
  viewerId: string;
  person: EntryPerson;
  actions?: (session: T) => JSX.Element;
}): JSX.Element {
  return (
    <div class="grid w-full grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-x-2 px-2 py-1.5 text-sm touch:min-h-[44px]">
      <div class="flex h-7 shrink-0 items-center">
        {props.person.avatar(props.viewerId)}
      </div>
      <span class="min-w-0 truncate text-ink-muted tabular-nums">
        {clockSpan(props.session)}
      </span>
      <div class="flex h-7 items-center gap-1">
        <span class="shrink-0 tabular-nums text-ink">
          {formatLength(props.session.minutes)}
        </span>
        <Show when={props.actions}>
          {(actions) => (
            <div class="flex size-7 shrink-0 items-center justify-center">
              {actions()(props.session)}
            </div>
          )}
        </Show>
      </div>
    </div>
  );
}

/** The person's planned sessions on a task by day, earliest first. */
export function PlannedList<T extends PlannedSpan>(
  props: PlannedListProps<T>
): JSX.Element {
  const days = () => groupPlannedByDay(props.sessions);
  return (
    <div class="flex flex-col gap-2">
      <Key each={days()} by={(day) => day.day}>
        {(day) => (
          <section class="flex flex-col">
            <h3 class="px-2 py-1 text-xs font-medium text-ink-muted">
              {t('timeTracking.plannedDayTotal', {
                day: dayLabel(day().day, props.today),
                length: formatLength(day().minutes),
              })}
            </h3>
            <Key each={day().sessions} by={(session) => session.id}>
              {(session) => {
                const content = (
                  <PlannedRow
                    session={session()}
                    viewerId={props.viewerId}
                    person={props.person}
                    actions={props.actions}
                  />
                );
                return (
                  <Switch fallback={content}>
                    <Match when={props.row}>
                      {(row) => row()(session(), content)}
                    </Match>
                  </Switch>
                );
              }}
            </Key>
          </section>
        )}
      </Key>
    </div>
  );
}
