import { createDeviceTimeZone } from '@app/features/calendar-time-zone/device-time-zone';
import { formatLocale, t } from '@app/lib/i18n';
import { parseLocalDate } from '@core/util/local-date';
import { createMemo, For, Show } from 'solid-js';
import type { CalendarEvent, CalendarTimeFormat } from '../../calendar/types';
import { isTimedPointEvent } from '../../calendar/utils/calendar-date';
import { sanitizeCalendarDescription } from '../../calendar/utils/calendar-description';
import { safeConferenceUrl } from '../../calendar/utils/conference-link';

/** A separate content surface deliberately exposes no event mutation or mention actions. */
export function TeamEventDetails(props: {
  event: CalendarEvent;
  timeFormat: CalendarTimeFormat;
  onOpenLink: (url: string) => void;
}) {
  const description = createMemo(() =>
    sanitizeCalendarDescription(props.event.description ?? '')
  );
  const conference = () => safeConferenceUrl(props.event.conferenceUrl);
  const deviceZone = createDeviceTimeZone();
  const schedule = () => {
    deviceZone();
    const event = props.event;
    const start = event.allDay
      ? parseLocalDate(event.start)
      : new Date(event.start);
    const endDate = event.allDay
      ? parseLocalDate(event.end)
      : new Date(event.end);
    if (
      !start ||
      !endDate ||
      Number.isNaN(start.getTime()) ||
      Number.isNaN(endDate.getTime())
    )
      return t('calendar.teamTimeUnavailable');
    const end = event.allDay ? new Date(endDate.getTime() - 1) : endDate;
    const format = new Intl.DateTimeFormat(formatLocale(), {
      dateStyle: 'medium',
      ...(event.allDay
        ? {}
        : {
            timeStyle: 'short' as const,
            hour12: props.timeFormat === '12-hour',
          }),
    });
    if (isTimedPointEvent(event))
      return t('calendar.teamNoDuration', { date: format.format(start) });
    const range = { start: format.format(start), end: format.format(end) };
    return event.allDay
      ? t('calendar.teamAllDayRange', range)
      : t('calendar.teamRange', range);
  };
  return (
    <section
      aria-label={t('calendar.sharedEventDetails')}
      class="flex flex-col gap-3 p-2 text-sm text-ink"
    >
      <h2 class="select-text text-lg font-semibold">{props.event.title}</h2>
      <p class="select-text text-xs text-ink-muted">{schedule()}</p>
      <p class="text-xs text-ink-muted">{t('calendar.sharedReadOnly')}</p>
      <Show
        when={
          props.event.teamProjection?.contributesToAvailability !== undefined
        }
      >
        <p class="text-xs text-ink-muted">
          {props.event.teamProjection?.contributesToAvailability
            ? t('calendar.teamBusy')
            : t('calendar.teamNotBusy')}
        </p>
      </Show>
      <Show when={props.event.location}>
        <p class="select-text">{props.event.location}</p>
      </Show>
      <Show when={conference()}>
        {(url) => (
          <button
            type="button"
            class="self-start text-accent underline"
            onClick={() => props.onOpenLink(url())}
          >
            {t('calendar.joinMeeting')}
          </button>
        )}
      </Show>
      <Show when={description()}>
        {(html) => (
          <div
            class="select-text text-ink-muted [&_a]:text-link [&_a:hover]:text-link-hover [&_a:visited]:text-link-visited [&_a]:underline"
            innerHTML={html()}
            onClick={(event) => {
              const anchor = (event.target as Element | null)?.closest(
                'a[href]'
              );
              if (!(anchor instanceof HTMLAnchorElement)) return;
              event.preventDefault();
              props.onOpenLink(anchor.href);
            }}
          />
        )}
      </Show>
      <Show when={props.event.organizerName || props.event.organizerEmail}>
        <p class="select-text text-xs text-ink-muted">
          {t('calendar.teamOrganizer', {
            name: props.event.organizerName || props.event.organizerEmail || '',
          })}
        </p>
      </Show>
      <Show when={props.event.attendees.length > 0}>
        <div class="flex flex-col gap-1 border-t border-edge-muted pt-3 text-xs">
          <p class="text-ink-muted">{t('calendar.teamGuests')}</p>
          <For each={props.event.attendees}>
            {(attendee) => (
              <p class="select-text">
                {attendee.isSelf
                  ? t('calendar.attendeeYou', {
                      name: attendee.displayName || attendee.email,
                    })
                  : attendee.displayName || attendee.email}
              </p>
            )}
          </For>
        </div>
      </Show>
    </section>
  );
}
