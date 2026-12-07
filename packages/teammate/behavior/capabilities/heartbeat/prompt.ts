import { instant, isoText, lengthText } from '@macro-inc/muppet/utilities/time';
import { fill } from '../../prompt/fill.ts';
import lateText from './late.md' with { type: 'text' };
import lateDmText from './late-dm.md' with { type: 'text' };
import repositoryText from './repository.md' with { type: 'text' };
import stuckText from './stuck.md' with { type: 'text' };
import tickText from './tick.md' with { type: 'text' };

/**
 * What the agent is asked on a heartbeat wake. It names capabilities, not
 * commands, and every path comes in as a variable. It says what the wake is
 * for and what must not happen, not how to sound: that is the owner's to set.
 */
export const tickRequest = ({
  notes,
  repository,
}: {
  /** The agent's notes, in its shared memory. */
  readonly notes: string;
  /** Whether the snapshot has a section about the repository, which gets its recipes. */
  readonly repository: boolean;
}): string =>
  fill(tickText, {
    notes,
    repository: repository ? `${fill(repositoryText)}\n\n` : '',
  });

const minute = 60_000;

/** How long after `due` it is now, to the minute: `3h20m`. */
const lateness = (due: string, now: Temporal.Instant): string =>
  lengthText(
    Math.max(
      Math.round(
        (now.epochMilliseconds - instant(due).epochMilliseconds) / minute
      ),
      1
    ) * minute
  );

/** A scheduled wake's request, when its schedule fired past its grace: it says so first, and how late. */
export const lateRequest = ({
  request,
  due,
  now,
}: {
  readonly request: string;
  /** When the schedule was due, ISO 8601. */
  readonly due: string;
  readonly now: Temporal.Instant;
}): string =>
  fill(lateText, {
    due,
    now: isoText(now),
    late: lateness(due, now),
    request,
  });

/** A scheduled line to the owner, when its schedule fired past its grace. */
export const lateLine = ({
  text,
  due,
  now,
}: {
  readonly text: string;
  readonly due: string;
  readonly now: Temporal.Instant;
}): string => fill(lateDmText, { due, late: lateness(due, now), text });
/**
 * What the agent is asked when only stale work woke it (`stuck.ts`): a
 * short check that stands alone, with the stuck section after it.
 */
export const stuckRequest = ({
  notes,
}: {
  /** The agent's notes, in its shared memory. */
  readonly notes: string;
}): string => fill(stuckText, { notes });
