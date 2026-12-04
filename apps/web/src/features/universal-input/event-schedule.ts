import { t } from '@app/lib/i18n';
import type { CreateCalendarEventRequest } from '@service-calendar/generated/schemas/createCalendarEventRequest';
import { eventDateValidationError } from '../calendar/components/composer/event-form-model';
import { composerRangeInstants } from '../calendar/primitives/composer-time-zone';
import { buildRecurrenceLines } from '../calendar/utils/recurrence';
import type { InputFields } from './core/input';
import { parseRecurrenceDraft } from './core/recurrence';

/**
 * A drafted event's time and repeat rule. Its start and end are clock times in
 * `timeZone`, the person's own, and the rule repeats there, so a weekly series
 * keeps its hour across a daylight-saving change. Undefined for a range that
 * zone can't hold.
 */
export function draftEventSchedule(
  fields: Pick<InputFields, 'start' | 'end' | 'recurrence'>,
  timeZone: string
): Pick<CreateCalendarEventRequest, 'time' | 'recurrenceLines'> | undefined {
  const instants = composerRangeInstants(
    { allDay: false, start: fields.start, end: fields.end },
    timeZone
  );
  if (!instants) return undefined;
  const recurrence = parseRecurrenceDraft(fields.recurrence);
  return {
    time: {
      kind: 'timed',
      startsAt: instants.start.toISOString(),
      endsAt: instants.end.toISOString(),
      timeZone,
    },
    recurrenceLines: recurrence
      ? buildRecurrenceLines(recurrence, false, timeZone)
      : undefined,
  };
}

/**
 * What keeps a drafted event from being created, in the interface language:
 * its title, its times in `timeZone`, or its repeat rule.
 */
export function draftEventProblem(
  fields: Pick<InputFields, 'title' | 'start' | 'end' | 'recurrence'>,
  timeZone: string
): string | undefined {
  if (!fields.title.trim()) return t('calendar.draftAddTitle');
  const dates = eventDateValidationError({
    allDay: false,
    start: fields.start,
    end: fields.end,
  });
  if (dates) return dates;
  if (!draftEventSchedule(fields, timeZone))
    return new Date(fields.end) <= new Date(fields.start)
      ? t('calendar.endTimeBeforeStart')
      : t('calendar.invalidTimeZoneRange');
  if (fields.recurrence && !parseRecurrenceDraft(fields.recurrence))
    return t('calendar.draftInvalidRepeat');
}
