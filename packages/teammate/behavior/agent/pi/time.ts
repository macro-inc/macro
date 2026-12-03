/**
 * The current time in every Pi session's system prompt: wakes, calls and
 * side runs alike, since every session is opened by `context/pi.ts`. Pi
 * asks before each prompt it is sent (a wake, each run of a job's session,
 * each line of a call), and the `<current_time>` section is set then. Pi
 * keeps sections apart, so a session already under way gets only this
 * section's new text, and its cached prompt stays.
 */
import type { ExtensionFactory } from '@earendil-works/pi-coding-agent';
import { currentTime } from '../../prompt/current-time.ts';

/** Where the time comes from: the clock, and the owner's zone as `agent.json` has it now. */
export type Now = {
  readonly now: () => Temporal.Instant;
  readonly ownerZone: () => Promise<string | undefined>;
};

/** The section's name, and so its tag: `<current_time>`. */
export const timeSection = 'current_time';

export const currentTimeHook =
  ({ now, ownerZone }: Now): ExtensionFactory =>
  (pi) => {
    pi.on('before_agent_start', async ({ systemPromptOptions }) => {
      systemPromptOptions.sections[timeSection] = currentTime(
        now(),
        await ownerZone()
      );
    });
  };
