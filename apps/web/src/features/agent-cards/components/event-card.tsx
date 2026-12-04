import {
  type CalendarEventOpenTarget,
  openCalendarEventSplit,
} from '@app/features/calendar-view/open-calendar-event';
import { fireAndForget } from '@core/util/fireAndForget';
import CalendarBlank from '@icon/system/regular/calendar-blank.svg';
import { useCalendarMentionPreviewQuery } from '@queries/calendar/mention-preview';
import { queryReadyGate } from '@queries/gate';
import type { CalendarMentionEvent } from '@service-storage/generated/schemas/calendarMentionEvent';
import { Item } from '@ui';
import { Show } from 'solid-js';
import { dayLabel, eventSchedule } from '../core/event-time';
import { Card, type CardPlacement, CardSingle } from './kit/card';
import { DateTile } from './kit/parts';
import { OpenArrow } from './reference-card';

/**
 * Where opening an event goes for this viewer: their own copy of the
 * meeting. One shared with them through a channel but on none of their
 * calendars has nothing to open.
 */
export function eventOpenTarget(
  occurrenceKey: string | undefined,
  event: CalendarMentionEvent
): Omit<CalendarEventOpenTarget, 'openInNewSplit'> | undefined {
  if (!event.viewerEventId) return undefined;
  return {
    eventId: event.viewerEventId,
    occurrenceKey: occurrenceKey ?? event.occurrenceKey ?? undefined,
    // The preview's time locates only the instance it previewed.
    time:
      !occurrenceKey || occurrenceKey === event.occurrenceKey
        ? event.time
        : undefined,
  };
}

/** One line about who and where: the place, else the people. */
export function eventDetail(event: CalendarMentionEvent): string | undefined {
  if (event.location) return event.location;
  if (event.attendeeCount > 1) return `${event.attendeeCount} guests`;
  return event.organizerName ?? event.organizerEmail ?? undefined;
}

/**
 * An event as a card, from values already worked out: its day as a
 * calendar tile, its title, and when and where.
 */
export function EventCardView(props: {
  /** Its day, for the tile; absent while unknown, which shows the kind. */
  day?: Date;
  past?: boolean;
  title: string;
  meta: string;
  onOpen?: (event: MouseEvent) => void;
  muted?: boolean;
  placement?: CardPlacement;
}) {
  return (
    <Card
      width="compact"
      height={72}
      placement={props.placement}
      onOpen={props.onOpen}
      label={`Open ${props.title}`}
      muted={props.muted}
      data-agent-card="event"
    >
      <CardSingle
        media={
          <Show
            when={props.day}
            fallback={
              <Item.Media class="grid size-10 shrink-0 place-items-center rounded-md bg-ink/5 text-ink-muted">
                <CalendarBlank class="size-5" aria-hidden="true" />
              </Item.Media>
            }
          >
            {(day) => <DateTile date={day()} past={props.past} />}
          </Show>
        }
        title={props.title}
        description={props.meta}
        trailing={
          <Show when={props.onOpen}>
            <OpenArrow />
          </Show>
        }
      />
    </Card>
  );
}

/**
 * A calendar event, from the viewer's own copy of the meeting: its day as a
 * calendar tile, its title, and when and where on one line.
 */
export function EventCard(props: {
  eventId: string;
  occurrenceKey?: string;
  placement?: CardPlacement;
}) {
  const query = useCalendarMentionPreviewQuery(() => ({
    eventId: props.eventId,
    occurrenceKey: props.occurrenceKey,
  }));
  const event = () => (queryReadyGate(query) ? query.data : undefined);
  const schedule = () => {
    const loaded = event();
    return loaded ? eventSchedule(loaded.time) : undefined;
  };
  const target = () => {
    const loaded = event();
    return loaded ? eventOpenTarget(props.occurrenceKey, loaded) : undefined;
  };
  const unavailable = () => queryReadyGate(query) && query.data === null;
  const title = () => event()?.title || 'Event';
  const meta = () => {
    const when = schedule();
    if (!when) {
      if (unavailable()) return 'Event · Not on your calendar';
      return query.isError ? "Event · Couldn't load" : 'Event · Loading…';
    }
    const loaded = event();
    return [
      `${dayLabel(when.day)} ${when.time}`,
      loaded ? eventDetail(loaded) : undefined,
    ]
      .filter(Boolean)
      .join(' · ');
  };
  const open = () => {
    const to = target();
    return to
      ? (click: MouseEvent) =>
          fireAndForget(
            openCalendarEventSplit({ ...to, openInNewSplit: click.shiftKey }),
            'agent-cards'
          )
      : undefined;
  };

  return (
    <EventCardView
      day={schedule()?.day}
      past={schedule()?.past ?? true}
      title={title()}
      meta={meta()}
      onOpen={open()}
      muted={unavailable()}
      placement={props.placement}
    />
  );
}
