/**
 * What land asks of a branch's tests, besides that `bun run check` is green:
 * a new capability, skill or migration comes with a test beside it, and a
 * changed one has a test beside it. Pure:
 * they take what the branch changed and say what is missing. A commit
 * waives the rule with a `No-Test: <why>` trailer on its tip.
 */

/** One path a branch changes, and how (`A` added, `M` modified, ...). */
export type Change = { readonly status: string; readonly path: string };

/** The changes in `git diff --name-status` output. */
export const changesOf = (text: string): readonly Change[] =>
  text.split('\n').flatMap((line) => {
    const [status, ...paths] = line.split('\t');
    const path = paths.at(-1);
    return status === undefined || status === '' || path === undefined
      ? []
      : [{ status: status.slice(0, 1), path }];
  });

const isTest = (path: string): boolean =>
  /(^|\/)test\/[^/]+\.ts$/.test(path) ||
  /\.test\.ts$/.test(path) ||
  /(^|\/)\.migrations\/[^/]+\/test\//.test(path);

/**
 * Where the tests of a new source file live, or undefined when the file needs
 * none: a capability's file under `capabilities/<name>/` (an agent's own) or
 * `behavior/capabilities/<area>/` (the package's) has its directory's `test/`, a skill's `skills/<name>/skill.ts` has `skills/<name>/test/`,
 * and a migration `.migrations/<NN>/main.ts` has cases under
 * `.migrations/<NN>/test/` (`before/` and `after/` trees).
 */
const testsFor = (path: string): string | undefined => {
  if (isTest(path)) return undefined;
  const area = /^((?:behavior\/)?capabilities\/[^/]+)\/[^/]+\.ts$/.exec(path);
  if (area?.[1] !== undefined) return `${area[1]}/`;
  const skill = /^(skills\/[^/]+)\/skill\.ts$/.exec(path);
  if (skill?.[1] !== undefined) return `${skill[1]}/`;
  const migration =
    /^(?:packages\/teammate\/)?(\.migrations\/[^/]+)\/main\.ts$/.exec(path);
  if (migration?.[1] !== undefined) return `${migration[1]}/test/`;
  return undefined;
};

/** The trailer that waives the rule, with its reason. */
export const waiverOf = (tipMessage: string): string | undefined => {
  const found = /^No-Test:\s*(\S.*)$/m.exec(tipMessage);
  return found?.[1]?.trim();
};

/**
 * What is wrong with the tests of a branch: each added source file whose
 * tests directory has no test changed in the same branch, and each changed
 * one whose tests directory has no test at all in the commit (`files`, every
 * path in it), so code that was never tested can't keep growing untested.
 * Nothing is wrong when the tip commit carries a `No-Test` trailer saying why.
 */
export const untestedProblems = (
  changes: readonly Change[],
  tipMessage: string,
  files: readonly string[]
): readonly string[] => {
  if (waiverOf(tipMessage) !== undefined) return [];
  const changedTests = changes
    .filter(({ path }) => isTest(path))
    .map(({ path }) => path);
  const tests = files.filter(isTest);
  return changes.flatMap(({ status, path }) => {
    if (status !== 'A' && status !== 'M') return [];
    const where = testsFor(path);
    if (where === undefined) return [];

    if (status === 'A') {
      return changedTests.some((test) => test.startsWith(where))
        ? []
        : [
            `${path} is new and nothing under ${where} is tested: add a test beside it (test/<name>.test.ts), or say why in a No-Test: trailer on the last commit.`,
          ];
    }

    return tests.some((test) => test.startsWith(where))
      ? []
      : [
          `${path} changed and nothing under ${where} has a test: add one beside it (test/<name>.test.ts), or say why in a No-Test: trailer on the last commit.`,
        ];
  });
};

/** What `bun test` reported. */
export type TestSummary = {
  readonly pass: number;
  readonly fail: number;
  readonly skip: number;
  /** Names of the tests that failed. */
  readonly failing: readonly string[];
};

const count = (text: string, label: string): number | undefined => {
  const found = new RegExp(`^\\s*(\\d+) ${label}\\b`, 'm').exec(text)?.[1];
  return found === undefined ? undefined : Number(found);
};

/**
 * The summary in `bun test`'s output (stdout and stderr together); undefined
 * when there is none, because the check died before the tests ran.
 */
export const summaryOf = (output: string): TestSummary | undefined => {
  const pass = count(output, 'pass');
  const fail = count(output, 'fail');
  if (pass === undefined && fail === undefined) return undefined;
  return {
    pass: pass ?? 0,
    fail: fail ?? 0,
    skip: count(output, 'skip') ?? 0,
    failing: [
      ...output.matchAll(/^\(fail\) (.+?)(?: \[[\d.]+m?s\])?$/gm),
    ].flatMap((found) => (found[1] === undefined ? [] : [found[1]])),
  };
};
