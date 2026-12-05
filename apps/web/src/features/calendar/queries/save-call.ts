import { fireAndForget } from '@core/util/fireAndForget';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { CalendarMutationError } from '@queries/calendar/graphql/mutations';
import { invalidateCalendarEventPreviews } from '@queries/calendar/mention-preview';
import type { UpdateCalendarEventArgs } from '@queries/calendar/mutations';
import { invalidateCalendarOccurrences } from '@queries/calendar/occurrences';
import { CalendarMutationErrorCode } from '@service-calendar/generated/schemas/calendarMutationErrorCode';
import { emailClient } from '@service-email/client';

/** Only definite rejections permit a second create without risking a duplicate event. */
export function isCalendarCallCreationRejected(error: unknown) {
  return [
    CalendarMutationErrorCode.macro_call_failed,
    CalendarMutationErrorCode.provider_rejected,
  ].some(
    (code) =>
      thrownResultErrorHasCode(error, code) ||
      (error instanceof CalendarMutationError && error.code === code)
  );
}

/** A call is an online operation: await the provider, not local queue acceptance. */
export async function saveCalendarCall(args: UpdateCalendarEventArgs) {
  try {
    return await throwOnErr(() =>
      emailClient.updateCalendarEvent(args.eventId, {
        ...args.patch,
        calendarId: args.calendarId,
        scope: args.scope,
        recurrenceId: args.recurrenceId,
      })
    );
  } finally {
    invalidateCalendarEventPreviews(args.eventId);
    fireAndForget(invalidateCalendarOccurrences(), 'calendar.call.refresh');
  }
}
