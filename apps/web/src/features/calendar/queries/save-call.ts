import { fireAndForget } from '@core/util/fireAndForget';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { CalendarMutationError } from '@queries/calendar/graphql/mutations';
import { invalidateCalendarEventPreviews } from '@queries/calendar/mention-preview';
import type { UpdateCalendarEventArgs } from '@queries/calendar/mutations';
import { invalidateCalendarOccurrences } from '@queries/calendar/occurrences';
import { CalendarMutationErrorCode } from '@service-calendar/generated/schemas/calendarMutationErrorCode';
import { emailClient } from '@service-email/client';

/** Only a confirmed call-mint failure permits retrying without the requested call. */
export function isCalendarCallCreationRejected(error: unknown) {
  return (
    thrownResultErrorHasCode(
      error,
      CalendarMutationErrorCode.macro_call_failed
    ) ||
    (error instanceof CalendarMutationError &&
      error.code === CalendarMutationErrorCode.macro_call_failed)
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
