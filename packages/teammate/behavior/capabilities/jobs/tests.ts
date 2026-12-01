/**
 * The tests digest: one line per check land ran on a branch,
 * `state/jobs/tests/<yyyy-mm-dd>.jsonl`, committed with the job digests so
 * the owner's Activity sees whether the agent's own code was tested before
 * it landed, and which tests failed. The raw output stays in the `tests` log
 * (`state/log/tests.jsonl`), which isn't committed.
 */
import { z } from 'zod';
import { type Disk, jsonLine } from '../../context/disk.ts';

export const TestLine = z.object({
  /** The commit that was checked. */
  sha: z.string(),
  /** `passed`: green; `failed`: tests or types failed; `untested`: refused for a missing test. */
  outcome: z.enum(['passed', 'failed', 'untested']),
  pass: z.number().int().nonnegative(),
  fail: z.number().int().nonnegative(),
  skip: z.number().int().nonnegative(),
  /** Names of the failing tests, at most 20. */
  failing: z.array(z.string()).max(20),
  /** Why it was refused, when it was. */
  reason: z.string().optional(),
  at: z.string(),
});
export type TestLine = z.infer<typeof TestLine>;

/** The file a day's lines go in. */
export const testsFile = (
  directory: string,
  join: (...parts: readonly string[]) => string,
  at: string
): string => join(directory, 'tests', `${at.slice(0, 10)}.jsonl`);

/** Adds a line to the digest. */
export const recordTests = async (
  disk: Pick<Disk, 'append'>,
  file: string,
  line: TestLine
): Promise<void> => disk.append(file, jsonLine(TestLine.parse(line)));
