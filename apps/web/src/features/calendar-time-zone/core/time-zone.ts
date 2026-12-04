import type { TimeZoneSettings } from '@service-calendar/generated/schemas/timeZoneSettings';

/** The device's IANA zone as the browser reports it. */
export function deviceTimeZone(): string | undefined {
  return Intl.DateTimeFormat().resolvedOptions().timeZone || undefined;
}

/**
 * The browser's own name for `zone`; `undefined` for a name it does not know.
 * Chromium resolves a link to its zone (`US/Eastern` to `America/New_York`),
 * so two names for one zone compare equal there. WebKit keeps the name it was
 * given, so there a link and its zone differ and the prompt can ask once
 * about the zone the person is already in.
 */
function canonicalTimeZone(zone: string): string | undefined {
  try {
    return new Intl.DateTimeFormat('en-US', {
      timeZone: zone,
    }).resolvedOptions().timeZone;
  } catch {
    return undefined;
  }
}

/**
 * Whether two IANA names are the same zone. Compares names, never UTC offsets:
 * two zones can share an offset today and differ tomorrow, and a browser with
 * older tz data reports some zones an hour off.
 */
export function isSameTimeZone(first: string, second: string): boolean {
  if (first === second) return true;
  const canonical = canonicalTimeZone(first);
  return canonical !== undefined && canonical === canonicalTimeZone(second);
}

/** A zone's place, as people say it: `America/New_York` is New York. */
export function timeZonePlace(zone: string): string {
  return (zone.split('/').at(-1) ?? zone).replaceAll('_', ' ');
}

/**
 * Whether a zone needs its place named beside its abbreviation: away from the
 * device's zone, times no longer match the grid, and an abbreviation alone
 * (MST) does not say which zone it is.
 */
export function isAwayFromDevice(zone: string): boolean {
  const device = deviceTimeZone();
  return device !== undefined && !isSameTimeZone(zone, device);
}

/** The key a device zone's prompt is remembered under. */
export function timeZonePromptKey(deviceZone: string): string {
  return canonicalTimeZone(deviceZone) ?? deviceZone;
}

/** What the device-zone prompt should do now. */
export type TimeZonePromptState =
  | { kind: 'waiting' }
  /** No zone is known yet: the device's becomes the setting. */
  | { kind: 'prefill'; deviceZone: string }
  /** The device is somewhere else: offer to switch. */
  | { kind: 'ask'; deviceZone: string; timeZone: string }
  | { kind: 'settled' };

/**
 * Decide from the person's settings and the device's zone. Nothing happens
 * until both are known.
 */
export function timeZonePromptState(
  settings: TimeZoneSettings | undefined,
  deviceZone: string | undefined
): TimeZonePromptState {
  if (!settings || !deviceZone) return { kind: 'waiting' };

  const current = settings.timeZone;
  if (!current) return { kind: 'prefill', deviceZone };

  if (!settings.askToUpdate) return { kind: 'settled' };
  if (isSameTimeZone(current.timeZone, deviceZone)) return { kind: 'settled' };
  return { kind: 'ask', deviceZone, timeZone: current.timeZone };
}
