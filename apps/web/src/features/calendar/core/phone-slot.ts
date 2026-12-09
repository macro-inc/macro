import { addDays, addMinutes } from 'date-fns';
import { CALENDAR_SLOT_MINUTES } from './composer-timing';

/** A phone slot tap selects a quarter hour, or one exclusive calendar day. */
export function phoneSlotRange(start: Date, allDay: boolean) {
  return {
    start,
    end: allDay ? addDays(start, 1) : addMinutes(start, CALENDAR_SLOT_MINUTES),
    allDay,
  };
}
