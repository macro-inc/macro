import { createPlugin } from '@fullcalendar/core';
import { NamedTimeZoneImpl } from '@fullcalendar/core/internal';
import {
  zonedOffsetMinutesForArray,
  zonedTimestampToArray,
} from './calendar-date';

/**
 * Resolves IANA time zones through `Intl.DateTimeFormat` so FullCalendar can
 * re-project events, move the current-time line, and convert dragged rows
 * whenever the active time zone changes without reloading the page.
 */
class IntlNamedTimeZone extends NamedTimeZoneImpl {
  timestampToArray(ms: number): number[] {
    return zonedTimestampToArray(ms, this.timeZoneName);
  }

  offsetForArray(a: number[]): number {
    return zonedOffsetMinutesForArray(a, this.timeZoneName);
  }
}

export const intlTimeZonePlugin = createPlugin({
  name: 'calendar-intl-time-zone',
  namedTimeZonedImpl: IntlNamedTimeZone,
});
