/**
 * What every model session's system prompt says the time is, as its
 * `<current_time>` section (`agent/pi/time.ts`): now in UTC, and in the
 * owner's time zone when Macro knows it. To the minute, so a prompt cached
 * this minute stays cached.
 */
import knownText from './current-time.md' with { type: 'text' };
import unknownText from './current-time-unknown.md' with { type: 'text' };
import utcText from './current-time-utc.md' with { type: 'text' };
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

/**
 * The time section for `now`. `ownerZone` is the owner's IANA zone, or
 * undefined while Macro knows none; `askOwner` is whether this session talks
 * for the owner's teammate (a wake or a call), which asks them for it, or is
 * a side run, which is only told the time.
 */
export const currentTime = (
  now: Temporal.Instant,
  ownerZone: string | undefined,
  askOwner: boolean
): string => {
  const utc = spelled(now, 'UTC');
  if (ownerZone !== undefined)
    return fill(knownText, {
      utc,
      zone: ownerZone,
      local: spelled(now, ownerZone),
    });
  return fill(askOwner ? unknownText : utcText, { utc });
};

/**
 * The time section while Macro can't be read for the owner's zone (and no
 * earlier answer is known): the time in UTC alone. That isn't Macro saying it
 * knows none, so nobody is asked for it.
 */
export const currentTimeUnavailable = (now: Temporal.Instant): string =>
  fill(utcText, { utc: spelled(now, 'UTC') });
