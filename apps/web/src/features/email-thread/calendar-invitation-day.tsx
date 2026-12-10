import { useUserId } from '@core/context/user';
import {
  createCalendarOccurrenceQueryRange,
  useCalendarOccurrencesQuery,
} from '@queries/calendar/occurrences';
import type { CalendarOccurrenceItem } from '@service-storage/generated/schemas/calendarOccurrenceItem';
import type { CalendarSyncStatus } from '@service-storage/generated/schemas/calendarSyncStatus';
import { Button } from '@ui/components/Button';
import { Skeleton } from '@ui/components/Skeleton';
import { createMemo, For, Show } from 'solid-js';
import {
  type CalendarInvitation,
  invitationSchedule,
} from '../email-message/core/calendar-invitation';
import {
  deduplicateDayOccurrences,
  invitationConflicts,
  isInvitationOccurrence,
  occurrenceAtInvitationTime,
} from './queries/invitation-conflict';

export interface CalendarInvitationDayQueryState {
  readonly isPending: boolean;
  readonly isLoading: boolean;
  readonly isSuccess: boolean;
  readonly isError: boolean;
  readonly data:
    | {
        readonly items: readonly CalendarOccurrenceItem[];
        readonly syncStatus: CalendarSyncStatus;
      }
    | undefined;
}

function invitationDayRange(invitation: CalendarInvitation) {
  const start = invitation.start;
  if (!start || start.kind === 'unresolved') return;
  const day =
    start.kind === 'date'
      ? new Date(`${start.value}T00:00:00`)
      : new Date(start.value);
  if (!Number.isFinite(day.getTime())) return;
  day.setHours(0, 0, 0, 0);
  const end = new Date(day);
  end.setDate(end.getDate() + 1);
  return createCalendarOccurrenceQueryRange(day, end);
}

/**
 * A local-day agenda using the same occurrence cache as the calendar. The
 * viewer's copy of the event, at the invitation's time, is the invitation's
 * row in its time slot; the invitation's own time stands above the list only
 * while no such row is in it.
 */
export function CalendarInvitationDay(props: {
  invitation: CalendarInvitation;
  eventId: string;
  occurrenceKey: string;
  hour12: boolean;
  onClose: () => void;
}) {
  const userId = useUserId();
  const range = createMemo(() => invitationDayRange(props.invitation));
  const query = useCalendarOccurrencesQuery(() => ({
    userId: userId(),
    range: range(),
  }));

  return <CalendarInvitationDayView {...props} query={query} />;
}

export function CalendarInvitationDayView(props: {
  invitation: CalendarInvitation;
  eventId: string;
  occurrenceKey: string;
  hour12: boolean;
  onClose: () => void;
  query: CalendarInvitationDayQueryState;
}) {
  const range = createMemo(() => invitationDayRange(props.invitation));
  const data = () => (props.query.isSuccess ? props.query.data : undefined);
  const dedupedItems = createMemo(() =>
    deduplicateDayOccurrences(data()?.items ?? [], props.invitation, props)
  );
  const items = () => dedupedItems().slice(0, 20);
  const isEvent = (item: CalendarOccurrenceItem) =>
    isInvitationOccurrence(props.invitation, item, props);
  const isInvitation = (item: CalendarOccurrenceItem) =>
    isEvent(item) && occurrenceAtInvitationTime(props.invitation, item);
  const invitationListed = () => items().some(isInvitation);
  const label = (value: string) =>
    new Intl.DateTimeFormat(undefined, {
      hour: 'numeric',
      minute: '2-digit',
      hour12: props.hour12,
    }).format(new Date(value));
  return (
    <section
      aria-label="Your day"
      class="mb-4 rounded-lg border border-edge-muted p-4 text-sm"
    >
      <div class="flex items-center justify-between">
        <h4 class="font-medium">Your day</h4>
        <Button variant="ghost" class="min-h-11" onClick={props.onClose}>
          Close
        </Button>
      </div>
      <Show when={!props.query.isLoading && !invitationListed()}>
        <p class="my-3 rounded-md bg-accent-bg p-3 text-ink">
          <span class="mr-2 font-medium">This invitation</span>
          {
            invitationSchedule(
              props.invitation,
              props.hour12,
              Intl.DateTimeFormat().resolvedOptions().timeZone
            ).when
          }
        </p>
      </Show>
      <Show
        when={range()}
        fallback={
          <p role="status">
            This invitation's time is unresolved, so conflicts could not be
            checked.
          </p>
        }
      >
        <Show when={props.query.isPending}>
          <AgendaSkeleton label="Loading calendar" />
        </Show>
      </Show>
      <Show when={props.query.isError}>
        <p role="status">
          Calendar unavailable. Conflicts could not be checked.
        </p>
      </Show>
      <Show when={data()?.syncStatus === 'syncing'}>
        <p role="status">Calendar is syncing. This agenda may be incomplete.</p>
      </Show>
      <Show
        when={dedupedItems().length === 0 && data()?.syncStatus !== 'syncing'}
      >
        <p>No events found for this day.</p>
      </Show>
      <ul class="mt-3 flex flex-col gap-2">
        <For each={items()}>
          {(item) => (
            <li
              aria-current={isEvent(item) ? 'true' : undefined}
              class="rounded-md p-2 [overflow-wrap:anywhere]"
              classList={{ 'bg-accent-bg': isEvent(item) }}
            >
              <span class="mr-3 text-ink-muted">
                {item.occurrence.time.kind === 'timed'
                  ? `${label(item.occurrence.time.startsAt)}–${label(item.occurrence.time.endsAt)}`
                  : 'All day'}
              </span>
              {item.event.title}
              <Show when={isInvitation(item)}>
                <span class="ml-2 font-medium">This invitation</span>
              </Show>
              <Show when={invitationConflicts(props.invitation, item, props)}>
                <span class="ml-2 text-ink-muted">
                  Overlaps this invitation
                </span>
              </Show>
            </li>
          )}
        </For>
      </ul>
      <Show when={dedupedItems().length > 20}>
        <p class="mt-2 text-ink-muted">
          More events are available in your calendar.
        </p>
      </Show>
    </section>
  );
}

/** Agenda rows, time then title, while the day's events load. */
export function AgendaSkeleton(props: { label: string }) {
  return (
    <Skeleton.Root label={props.label} class="mt-3 flex flex-col gap-2">
      <For each={['1/2', '2/3', '2/5'] as const}>
        {(width) => (
          <span class="flex gap-3 p-2">
            <Skeleton.Line width={64} />
            <Skeleton.Line width={width} />
          </span>
        )}
      </For>
    </Skeleton.Root>
  );
}
