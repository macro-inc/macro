/**
 * The current time in every Pi session's system prompt: wakes, calls and
 * side runs alike, since every session is opened by `context/pi.ts`. Pi
 * asks before each prompt it is sent (a wake, each run of a job's session,
 * each line of a call), and the `<current_time>` section is set then. Pi
 * keeps sections apart, so a session already under way gets only this
 * section's new text, and its cached prompt stays.
 */
import type { ExtensionFactory } from '@earendil-works/pi-coding-agent';
import {
  currentTime,
  currentTimeUnavailable,
} from '../../prompt/current-time.ts';

/** Where the time comes from: the clock, and the owner's zone as Macro answers it (`context/owner-time-zone.ts`). */
export type Now = {
  readonly now: () => Temporal.Instant;
  readonly ownerZone: () => Promise<string | undefined>;
  /** Whether a session that doesn't know the zone is told to ask the owner (wakes and calls), or only told the time (side runs). */
  readonly askOwner: boolean;
};

/** The section's name, and so its tag: `<current_time>`. */
export const timeSection = 'current_time';

export const currentTimeHook =
  ({ now, ownerZone, askOwner }: Now): ExtensionFactory =>
  (pi) => {
    pi.on('before_agent_start', async ({ systemPromptOptions }) => {
      // A zone that can't be read leaves the time in UTC alone, never the
      // ask: only Macro answering that it knows none means unknown. A throw
      // here would drop the section from a session under way.
      const answer = await ownerZone().then(
        (zone) => ({ zone }),
        () => undefined
      );
      systemPromptOptions.sections[timeSection] =
        answer === undefined
          ? currentTimeUnavailable(now())
          : currentTime(now(), answer.zone, askOwner);
    });
  };
