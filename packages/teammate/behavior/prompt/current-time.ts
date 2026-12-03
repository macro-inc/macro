/**
 * What every model session's system prompt says the time is, as its
 * `<current_time>` section (`agent/pi/time.ts`): now in UTC, and in the
 * owner's time zone once they have said which it is. To the minute, so a
 * prompt cached this minute stays cached.
 */
import knownText from './current-time.md' with { type: 'text' };
import unknownText from './current-time-unknown.md' with { type: 'text' };
import { fill } from './fill.ts';

/** `Thursday, December 3, 2026 at 5:04 PM UTC`, on the clock of `timeZone`. */
const spelled = (now: Temporal.Instant, timeZone: string): string =>
  now.toLocaleString('en-US', {
    timeZone,
    weekday: 'long',
    year: 'numeric',
    month: 'long',
    day: 'numeric',
    hour: 'numeric',
    minute: '2-digit',
    timeZoneName: 'short',
  });

/** The time section for `now`; `ownerZone` is the owner's IANA zone, or undefined while it isn't known. */
export const currentTime = (
  now: Temporal.Instant,
  ownerZone: string | undefined
): string => {
  const utc = spelled(now, 'UTC');
  if (ownerZone === undefined) return fill(unknownText, { utc });
  return fill(knownText, {
    utc,
    zone: ownerZone,
    local: spelled(now, ownerZone),
  });
};
