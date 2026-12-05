import { addDays, addMinutes } from 'date-fns';

/** A phone slot tap selects a quarter hour, or one exclusive calendar day. */
export function phoneSlotRange(start: Date, allDay: boolean) {
  return {
    start,
    end: allDay ? addDays(start, 1) : addMinutes(start, 15),
    allDay,
  };
}
