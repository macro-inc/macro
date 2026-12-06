import { usePending } from '@app/observability/flow';
import { usePeopleBusy } from '@queries/calendar/team-availability';
import { createSignal, onCleanup } from 'solid-js';
import { useCalendarComposer } from '../context/calendar-composer-context';
import { composerGuestKey } from '../core/composer-guests';
import { composerAvailabilityRange } from './composer-availability-range';

export type GuestBusyMarks = {
  busy: (id: string) => boolean;
  /** Asks about a person while their picker row is on screen. */
  show: (id: string) => void;
};

/**
 * Busy marks for the guest picker: the rows on screen first, then the
 * event's known people, checked against the composer's range. Rows shown
 * together are asked for in one request, and answers are cached per person
 * and range. Unreported people stay unknown, never free.
 */
export function createGuestBusyMarks(): GuestBusyMarks {
  const model = useCalendarComposer();
  const [shown, setShown] = createSignal<readonly string[]>([]);
  const people = usePeopleBusy(
    () => composerAvailabilityRange(model.range, model.timeZone()),
    () => [...shown(), ...model.guests.options().map(composerGuestKey)]
  );
  usePending('calendar.guest-availability', people.isLoading);
  return {
    busy: people.busy,
    show: (id) => {
      setShown((list) => (list.includes(id) ? list : [...list, id]));
      onCleanup(() => setShown((list) => list.filter((item) => item !== id)));
    },
  };
}
