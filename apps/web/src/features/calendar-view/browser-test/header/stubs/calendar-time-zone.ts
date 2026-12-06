import type { useCalendarTimeZone as readCalendarTimeZone } from '../../../../../features/calendar-time-zone/calendar-time-zone';
import type { TimeZoneSettings } from '../../../../../lib/service-clients/service-calendar/generated/schemas/timeZoneSettings';

export * from '../../../../../features/calendar-time-zone/calendar-time-zone';

const SETTINGS = {
  askToUpdate: true,
  timeZone: { timeZone: 'America/New_York', source: 'setting' },
} satisfies TimeZoneSettings;

// The person keeps time in New York and asks to hear when the device is elsewhere.
export function useCalendarTimeZone(): ReturnType<typeof readCalendarTimeZone> {
  return {
    enabled: () => true,
    settings: () => SETTINGS,
    pending: false,
    error: false,
    known: true,
    retry: () => Promise.resolve(undefined as never),
    timeZone: () => SETTINGS.timeZone.timeZone,
    setTimeZone: () => {},
    setAskToUpdate: () => {},
    prefill: () => {},
  };
}
