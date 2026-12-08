/**
 * The tests digest: one line per check land ran on a branch,
 * `state/jobs/tests/<yyyy-mm-dd>.jsonl`, committed with the job digests so
 * the owner's Activity sees whether the agent's own code was tested before
 * it landed, and which tests failed. The raw output stays in the `tests` log
 * (`state/log/tests.jsonl`), which isn't committed.
 */
import { createHash } from 'node:crypto';
import { z } from 'zod';
import { type Disk, jsonLine } from '../../context/disk.ts';
import { maxDetailBytes, type WorkLogRow } from '../work-log/wire.ts';

/** A stable UUID for `text`, so a retried write is the same row. */
export const idOf = (text: string): string => {
  const hex = createHash('sha256').update(text).digest('hex').slice(0, 32);
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-4${hex.slice(13, 16)}-8${hex.slice(17, 20)}-${hex.slice(20, 32)}`;
};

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

const bytes = (value: unknown): number =>
  new TextEncoder().encode(JSON.stringify(value)).length;

/** The most of a failing name or a reason kept, in characters. */
const keptName = 200;
const keptReason = 500;

/**
 * The line as the work log's Activity row: a summary a person reads, and the
 * detail the harness takes (`sha`, `outcome`, counts, failing names, `reason`).
 * The harness refuses a detail past `maxDetailBytes`, so failing names are
 * dropped from the end until it fits. The id is the commit and outcome's, so a
 * check repeated on the same commit writes one row.
 */
export const workLogRow = (
  line: TestLine
): Extract<WorkLogRow, { readonly kind: 'tests' }> => {
  const reason = line.reason?.slice(0, keptReason);
  const failing = line.failing.map((name) => name.slice(0, keptName));
  const detail = (names: readonly string[]) => ({
    sha: line.sha,
    outcome: line.outcome,
    pass: line.pass,
    fail: line.fail,
    skip: line.skip,
    failing: names,
    ...(reason === undefined ? {} : { reason }),
  });
  let kept = failing.length;
  while (kept > 0 && bytes(detail(failing.slice(0, kept))) > maxDetailBytes)
    kept -= 1;
  return {
    id: idOf(`tests:${line.sha}:${line.outcome}`),
    kind: 'tests',
    entities: [],
    summary:
      line.outcome === 'untested'
        ? `untested: ${reason ?? 'no test beside new code'}`.slice(0, 200)
        : `${line.pass} passed, ${line.fail} failed`,
    detail: detail(failing.slice(0, kept)),
  };
};
