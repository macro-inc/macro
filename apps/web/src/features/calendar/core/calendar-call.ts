import { calendarGeneratedMacroCallUrl as calendarMacroCallUrl } from '../utils/macro-call-link';

export type CalendarCallKind = 'macro' | 'google_meet' | 'microsoft_teams';
export type CalendarCallChoice = CalendarCallKind | 'none';
export type CalendarCall = { kind: CalendarCallKind; url: string };

/** What a call's link starts with, shown until the provider makes the link. */
export const CALENDAR_CALL_LINK_STUBS: Record<CalendarCallKind, string> = {
  macro: 'macro.com/meet/…',
  google_meet: 'meet.google.com/…',
  microsoft_teams: 'teams.microsoft.com/…',
};

type CallEvent = {
  conferenceProvider?: string | null;
  conferenceUrl?: string | null;
  description?: string | null;
  location?: string | null;
};

export function getCalendarCall(event: CallEvent): CalendarCall | undefined {
  const macroUrl = calendarMacroCallUrl(event);
  if (macroUrl) return { kind: 'macro', url: macroUrl };
  if (
    event.conferenceProvider !== 'google_meet' &&
    event.conferenceProvider !== 'microsoft_teams'
  )
    return undefined;
  if (!event.conferenceUrl) return undefined;
  try {
    const url = new URL(event.conferenceUrl);
    if (url.protocol !== 'https:' || url.username || url.password)
      return undefined;
    const host = url.hostname.toLowerCase();
    const providerHost =
      event.conferenceProvider === 'google_meet'
        ? host === 'meet.google.com'
        : [
            'teams.microsoft.com',
            'teams.live.com',
            'teams.cloud.microsoft',
            'teams.microsoft.us',
          ].some((domain) => host === domain || host.endsWith(`.${domain}`));
    if (!providerHost) return undefined;
    return { kind: event.conferenceProvider, url: url.toString() };
  } catch {
    return undefined;
  }
}

export function availableCalendarCalls(
  macroEnabled: boolean,
  provider: 'google_meet' | 'microsoft_teams' | 'other' | null | undefined
): CalendarCallKind[] {
  const choices: CalendarCallKind[] = [];
  if (macroEnabled) choices.push('macro');
  if (provider === 'google_meet' || provider === 'microsoft_teams') {
    choices.push(provider);
  }
  return choices;
}

/** A call reads as upcoming, with Join emphasized, this long before it starts. */
const CALL_UPCOMING_LEAD_MS = 10 * 60_000;
/** The longest delay a browser timer holds (2^31 - 1 ms). */
const MAX_TIMER_DELAY_MS = 2_147_483_647;

export function calendarCallIsUpcoming(
  start: string,
  end: string,
  now: number | Date
): boolean {
  const startsAt = Date.parse(start);
  const endsAt = Date.parse(end);
  return (
    Number.isFinite(startsAt) &&
    Number.isFinite(endsAt) &&
    (typeof now === 'number' ? now : now.getTime()) >=
      startsAt - CALL_UPCOMING_LEAD_MS &&
    (typeof now === 'number' ? now : now.getTime()) <= endsAt
  );
}

/** Schedule only the next styling boundary, bounded by the browser timer limit. */
export function calendarCallNextCheck(
  start: string,
  end: string,
  now: number
): number | undefined {
  const startsAt = Date.parse(start) - CALL_UPCOMING_LEAD_MS;
  const endsAt = Date.parse(end) + 1;
  if (!Number.isFinite(startsAt) || !Number.isFinite(endsAt)) return undefined;
  const next = startsAt > now ? startsAt : endsAt;
  if (!Number.isFinite(next) || next <= now) return undefined;
  return Math.min(next - now, MAX_TIMER_DELAY_MS);
}
