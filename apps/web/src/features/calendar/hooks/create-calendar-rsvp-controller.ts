import { inEnglishWhen, t } from '@app/lib/i18n';
import { useRsvpCalendarEventMutation } from '@queries/calendar/mutations';
import type { CalendarRsvpScope } from '@service-email/client';
import { type Accessor, createSignal } from 'solid-js';

export type CalendarRsvpTarget = {
  eventId: string;
  respondingEmail?: string;
  occurrenceKey: string;
  recurrenceId?: string;
  recurring: boolean;
};
export type CalendarRsvpResponse = 'accepted' | 'tentative' | 'declined';

/**
 * Shared response/scope interaction; optimistic ownership lives in the
 * mutation. `english` keeps its messages English, for the email invitation
 * card, which isn't translated yet.
 */
export function createCalendarRsvpController(
  target: Accessor<CalendarRsvpTarget | undefined>,
  options: { english?: boolean } = {}
) {
  const [pendingResponse, setPendingResponse] =
    createSignal<CalendarRsvpResponse>();
  const [scope, setScope] = createSignal<CalendarRsvpScope>('this_event');
  const [error, setError] = createSignal<'offline' | 'failed'>();
  const mutation = useRsvpCalendarEventMutation();
  const submit = (response: CalendarRsvpResponse, scope: CalendarRsvpScope) => {
    const event = target();
    if (!event) return;
    if (!navigator.onLine) {
      setError('offline');
      return;
    }
    setError(undefined);
    // Only the latest mutate call's callbacks fire, so older failures stay silent.
    mutation.mutate(
      {
        eventId: event.eventId,
        respondingEmail: event.respondingEmail,
        response,
        scope,
        recurrenceId:
          scope === 'all'
            ? undefined
            : (event.recurrenceId ?? event.occurrenceKey),
        occurrenceKey: scope === 'all' ? undefined : event.occurrenceKey,
      },
      {
        onError: () => setError('failed'),
      }
    );
  };
  return {
    pending: () => mutation.isPending,
    error: () => {
      const failure = error();
      if (!failure) return undefined;
      return inEnglishWhen(options.english, () =>
        failure === 'offline'
          ? t('calendar.rsvpOffline')
          : t('calendar.rsvpFailed')
      );
    },
    scope,
    setScope,
    scopeOpen: () => pendingResponse() !== undefined,
    closeScope: () => setPendingResponse(undefined),
    respond: (response: CalendarRsvpResponse) => {
      const event = target();
      if (!event) return;
      if (!event.recurring) {
        submit(response, 'all');
        return;
      }
      setScope('this_event');
      setPendingResponse(response);
    },
    confirmScope: () => {
      const response = pendingResponse();
      if (!response) return;
      submit(response, scope());
      setPendingResponse(undefined);
    },
  };
}
