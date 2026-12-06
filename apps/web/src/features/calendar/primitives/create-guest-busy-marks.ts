import { usePending } from '@app/observability/flow';
import { useTeamAvailabilityQuery } from '@queries/calendar/team-availability';
import { createMemo, createSignal, onCleanup } from 'solid-js';
import { useCalendarComposer } from '../context/calendar-composer-context';
import { composerGuestKey } from '../core/composer-guests';
import { composerAvailabilityRange } from './composer-availability-range';

/** The availability endpoint answers for at most this many people. */
const MAX_AVAILABILITY_PEOPLE = 100;

export type GuestBusyMarks = {
  busy: (id: string) => boolean;
  /** Asks about a person while their picker row is on screen. */
  show: (id: string) => void;
};

/**
 * Busy marks for the guest picker: the event's known people and everyone a
 * search lists, checked against the composer's range. Unreported people stay
 * unknown, never free.
 */
export function createGuestBusyMarks(): GuestBusyMarks {
  const model = useCalendarComposer();
  const [shown, setShown] = createSignal<readonly string[]>([]);
  const ids = createMemo(
    () =>
      [
        ...new Set([
          ...model.guests.options().map(composerGuestKey),
          ...shown(),
        ]),
      ].slice(0, MAX_AVAILABILITY_PEOPLE),
    undefined,
    {
      equals: (a, b) =>
        a.length === b.length && a.every((id, index) => id === b[index]),
    }
  );
  const availability = useTeamAvailabilityQuery(
    () => composerAvailabilityRange(model.range, model.timeZone()),
    ids
  );
  usePending('calendar.guest-availability', () => availability.isLoading);
  const busyIds = createMemo(
    () =>
      new Set(
        availability.isSuccess
          ? availability.data.members
              .filter((member) => member.busy.length > 0)
              .map((member) => member.userId)
          : []
      )
  );
  return {
    busy: (id) => busyIds().has(id),
    show: (id) => {
      setShown((list) => (list.includes(id) ? list : [...list, id]));
      onCleanup(() => setShown((list) => list.filter((item) => item !== id)));
    },
  };
}
