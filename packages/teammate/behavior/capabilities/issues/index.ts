/**
 * Issue reports: telling Macro's engineers that Macro is broken where you
 * hit it, with the trace that shows it. Your code files some on its own (an
 * email that comes back empty, a task blocked by Macro); you file the rest.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { IssuesContext } from './context.ts';
import { type Filed, fileIssue, type IssueCategory } from './wire.ts';

type Needs = Pick<IssuesContext, 'issues'>;

/** Longest summary, in characters (`MAX_SUMMARY_CHARS` in the crate). */
const SUMMARY_MAX = 300;
/** Longest "what I was doing" and "what I tried" (`MAX_STORY_CHARS`). */
const STORY_MAX = 1000;

const bounded = (name: string, text: string, max: number): string => {
  const trimmed = text.trim();
  if (trimmed.length === 0 || trimmed.length > max)
    throw new Error(`${name} is 1 to ${max} characters`);
  return trimmed;
};

/**
 * Tells Macro's engineers that something in Macro is broken and you can't
 * fix it yourself: a Macro service erroring, empty or garbled data from
 * Macro, something your work needs that Macro gives you no way to do, or a
 * refusal that stops your work. A site outside Macro blocking you is
 * `externalSiteBlocked`. `summary` is one line (at most 300 characters);
 * `whatIWasDoing` and `whatITried` a sentence or two each. Name the
 * function that failed as `capability` (`mailbox.readMyEmail`). The trace
 * of this wake goes with it. Never put message contents, passwords, codes,
 * your owner's content or anyone's personal details in it: say what kind of
 * thing broke, not what it held. The same problem reported again within a
 * day is counted, not posted again. `outcome` is `posted` (your owner is
 * told), `repeated`, `recorded` (no channel here), `rateLimited`, or why it
 * didn't get through.
 */
export const reportIssue = async (
  { issues }: Needs,
  input: {
    readonly summary: string;
    readonly category: IssueCategory;
    readonly whatIWasDoing: string;
    readonly whatITried: string;
    readonly capability?: string;
    readonly traceId?: string;
  }
): Promise<Filed> =>
  fileIssue(
    issues,
    {
      ...input,
      summary: bounded('summary', input.summary, SUMMARY_MAX),
      whatIWasDoing: bounded('whatIWasDoing', input.whatIWasDoing, STORY_MAX),
      whatITried: bounded('whatITried', input.whatITried, STORY_MAX),
    },
    'agent'
  );

export const issuesModule = module({
  name: 'issues',
  summary:
    "Tell Macro's engineers when Macro is broken and you can't fix it yourself.",
  file: import.meta.path,
  functions: { reportIssue },
});

export const issuesCapabilities =
  behavior<IssuesContext>().capability(issuesModule);
