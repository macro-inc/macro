import type {
  CalendarEvent,
  CalendarTimeFormat,
} from '@app/features/calendar/types';
import {
  eventDisplayTitle,
  eventForwardSummary,
} from '@app/features/calendar/utils/event-forward-summary';
import { EMAIL_COMPOSE_TO_INPUT_SELECTOR } from '@app/features/email-compose/core/constants';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { toast } from '@core/component/Toast/Toast';
import { triggerFocusNewElement } from '@core/directive/focusInput';
import { Telemetry } from '@macro-inc/observability';
import { fetchCalendarEventIcs } from '@queries/calendar/ics';

/**
 * Opens a new email from the open copy's inbox that passes the event on, as
 * Gmail forwards an invitation: no recipients, the title as subject, a summary
 * in the body and the event's `.ics` attached. Like Email guests, it closes
 * the details first, since closing hands focus back to the calendar chip and
 * the composer's To field has to win that exchange. Without the file there is
 * nothing to forward, so a failed fetch opens no composer and shows a toast,
 * as a failed Download .ics does.
 */
export function forwardEventEmail(
  deps: {
    openWithSplit: ReturnType<typeof useSplitLayout>['openWithSplit'];
    fetchIcs?: typeof fetchCalendarEventIcs;
    onFailure?: (message: string) => void;
  },
  event: CalendarEvent,
  options: { timeFormat: CalendarTimeFormat; closeDetails: () => void }
) {
  const fetchIcs = deps.fetchIcs ?? fetchCalendarEventIcs;
  const onFailure = deps.onFailure ?? ((message) => toast.failure(message));

  return Telemetry.span('calendar.forward_event', async (span) => {
    span.setAttr('calendar.event_id', event.eventId);
    options.closeDetails();
    // The composer mounts after the file arrives; the focus waits for it.
    triggerFocusNewElement(EMAIL_COMPOSE_TO_INPUT_SELECTOR);
    const ics = await fetchIcs(event.eventId);
    if (ics.isErr()) {
      span.error('Calendar event .ics fetch failed');
      onFailure(t('calendar.forwardEventFailed'));
      return;
    }
    span.setAttr('calendar.ics_bytes', ics.value.size);
    const title = eventDisplayTitle(event);
    deps.openWithSplit(
      {
        type: 'component',
        id: 'email-compose',
        params: {
          initialInboxId: event.calendar.emailLinkId,
          initialSubject: title,
          initialBodyText: eventForwardSummary(event, options.timeFormat),
          initialAttachments: [
            new File([ics.value], `${title}.ics`, { type: 'text/calendar' }),
          ],
        },
        preserveParams: true,
      },
      // A composer already open holds another message; reusing it would
      // drop this one's subject, body and file.
      { preferNewSplit: true, allowDuplicate: true }
    );
  });
}

export function useForwardEventEmail() {
  const { openWithSplit } = useSplitLayout();

  return (
    event: CalendarEvent,
    options: { timeFormat: CalendarTimeFormat; closeDetails: () => void }
  ) => forwardEventEmail({ openWithSplit }, event, options);
}
