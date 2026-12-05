// Finds what turned `main` red and proposes the way back. `main_guard.yml`
// runs it in up to three jobs per suite, each with `main` checked out with
// its history, so that no code from the repository runs beside a token that
// can write:
//
// find (`main`): the suite set up, no secret.
// 1. The failing tests come from the red run's JUnit reports (MAIN_GUARD_REPORTS):
//    Vitest files for the web suite, nextest tests (by binary) for the
//    workspace suite. A failure no report names (a functional or browser
//    suite, the Deno or OpenSearch runs, a job that failed before its tests)
//    cannot be narrowed down, so the guard stops and says so.
// 2. It runs those tests twice at the red commit. If either run passes, the
//    failure is a flake: nothing is reverted, and the message says so.
// 3. It checks that they pass at the last green commit, then bisects the
//    first-parent history between the two with `git bisect run`, running only
//    those tests, to the first commit that fails them. A commit the suite
//    cannot be set up or built at is skipped. Each run starts from a clean
//    tree, and the prepare step resets the suite's services.
// 4. A culprit that touches a path no revert can undo (PROTECTED: migrations,
//    infrastructure, workflows, Worker configs) is never reverted: the
//    message asks its author to fix forward.
//
// agent (`agentStep`): only when MAIN_GUARD_AGENT names an agent command. It
// holds the agent's key and nothing else; the guard runs no test there. The
// agent gets MAIN_GUARD_AGENT_MINUTES, and what it changed becomes
// `agent.patch`.
//
// propose (`proposeStep`): the suite set up again, no secret.
// 5. If the failing tests already pass on `main`, nothing is proposed.
// 6. The agent's patch is applied to `main` and kept only if it edits files
//    the culprit changed and no test, adds no skip, removes no assertion, and
//    the failing tests pass with exactly that tree.
// 7. Otherwise the culprit is reverted on a branch off `main`, and kept only
//    if the failing tests pass with the revert. A revert that conflicts is
//    abandoned and the message asks for a fix by hand.
//
// None of them pushes. Each writes what it found to MAIN_GUARD_OUT
// (`outcome`, `message.md`, the `culprit` and its `pr`, and for a revert or
// fix the `branch`, the commit it starts from in `onto`, the pull request's
// `title` and `body.md`, and the commit as `change.patch`). The workflow's
// report job checks the patch again, pushes the branch and opens the pull
// request through the normal flow.

import { spawnSync } from 'node:child_process';
import {
  appendFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';

/** The suites the guard knows how to narrow down. */
export type Suite = 'web' | 'cloud';

/** A failing test, as its JUnit report names it. */
export type Target = { file: string; test: string };

/** What the guard found. */
export type Outcome =
  | { kind: 'unknown'; reason: string }
  | { kind: 'flake'; passes: number }
  | { kind: 'inconclusive'; reason: string }
  | { kind: 'protected'; culprit: string; paths: string[] }
  | { kind: 'culprit'; culprit: string }
  | { kind: 'recovered'; culprit: string }
  | { kind: 'unresolved'; culprit: string; reason: string }
  | { kind: 'fix'; culprit: string; branch: string }
  | { kind: 'revert'; culprit: string; branch: string; agent?: string }
  | { kind: 'conflict'; culprit: string };

/**
 * Paths whose change a revert cannot undo: a migration has already run on
 * dev (a database's, or code that moves stored state forward, such as a
 * Durable Object's or a backfill script: any path naming a migration or a
 * backfill), a stack has already been
 * applied, a Worker's Durable Object migrations have run, and a workflow
 * change needs a token with the workflows scope. A culprit touching one is
 * fixed forward. The report job checks the same list
 * (`main_guard_report.sh`).
 */
export const PROTECTED: RegExp[] = [
  /(^|\/)[^/]*(migrat|backfill)[^/]*(\/|$)/i,
  /^infra\//,
  /^\.github\/workflows\//,
  /^\.github\/services-config\.json$/,
  /(^|\/)wrangler(\.[\w-]+)?\.(toml|jsonc?)$/,
];

/**
 * Changes an agent's fix may never make: test files and their setup, skips,
 * removed assertions. A file with tests in it is off limits too
 * (`TEST_CODE`): a changed expected value weakens a test without touching
 * its assertion. The report job checks the same patterns as ERE
 * (`main_guard_report.sh`); change both.
 */
export const TEST_FILE =
  /((^|\/)([^/]*[._-])?(tests?|testing|specs?|fixtures?|setup|mocks?)([._-][^/]*)?$|(^|\/)(tests?|testing|test[_-]?(utils?|helpers?|support)|testutils?|__tests__|fixtures?|snapshots?|__snapshots__|__mocks__)\/|(^|\/)(vitest|playwright|jest)\.[\w.]*config\.[cm]?[jt]s$|(^|\/)\.config\/nextest\.toml$)/i;
const WEAKENING =
  /^\+.*(\.(skip|only|todo|fails)\(|\.skipIf\(|\.runIf\(|\bxit\(|\bxdescribe\(|#\[ignore\b|#\[should_panic\b|expect\.soft\b|\bcfg\(not\(test\)\))/m;
const REMOVED_ASSERTION = /^-(?!--).*(\bassert\w*!?\s*\(|\bexpect\s*\(|\.should\b|\bdebug_assert\w*!)/m;
export const TEST_CODE = /#\[(\w+::)?test\b|#\[cfg\(test\)\]|(^|[^.\w])(describe|it|test|bench)(\.\w+)?\s*\(/m;

/** Whether `text`, a file's contents, has a test in it: Rust or Vitest. */
export function hasTests(text: string): boolean {
  return TEST_CODE.test(text);
}

function unescapeXml(text: string): string {
  return text
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&');
}

/**
 * The failing test cases of a JUnit report. Vitest names the file in
 * `classname` and the test in `name`; nextest names the binary
 * (`<package>` or `<package>::<binary>`) in `classname` and the test path in
 * `name`.
 */
export function junitTargets(xml: string): Target[] {
  const targets: Target[] = [];
  for (const match of xml.matchAll(/<testcase\b([^>]*?)(\/>|>([\s\S]*?)<\/testcase>)/g)) {
    if (!/<(failure|error)\b/.test(match[3] ?? '')) {
      continue;
    }
    const attribute = (name: string) =>
      unescapeXml(new RegExp(`\\b${name}="([^"]*)"`).exec(match[1])?.[1] ?? '');
    targets.push({ file: attribute('classname'), test: attribute('name') });
  }
  return targets;
}

/** Every `.xml` file under `dir`, or none when it is missing. */
export function xmlFiles(dir: string): string[] {
  if (!existsSync(dir)) {
    return [];
  }
  return readdirSync(dir).flatMap((name) => {
    const path = `${dir}/${name}`;
    return statSync(path).isDirectory() ? xmlFiles(path) : name.endsWith('.xml') ? [path] : [];
  });
}

/**
 * The reports under `dir` the guard can reproduce for `suite`: every Vitest
 * report, and only the main nextest run's (`nextest.xml`), since the Deno
 * and OpenSearch runs need a runtime and a search service the guard does
 * not set up.
 */
export function suiteReports(dir: string, suite: Suite): string[] {
  return xmlFiles(dir).filter((file) => suite === 'web' || basename(file) === 'nextest.xml');
}

/** Quotes `text` as one shell word. */
export function shellQuote(text: string): string {
  return `'${text.replace(/'/g, `'\\''`)}'`;
}

/**
 * The command that runs only `targets`: Vitest over their files, nextest
 * over their packages with an exact filter on each test in its binary. A
 * nextest selection that matches no test fails, so a deleted test is not a
 * pass. Vitest exits 1 for a failed test and for a config or import error
 * alike, so a Vitest run that fails with no failed test in its JSON report
 * is untestable (125), not a failure. Vitest runs every test in the files,
 * not only the targets.
 */
export function testCommand(suite: Suite, targets: Target[]): string {
  if (suite === 'web') {
    const files = [...new Set(targets.map((target) => target.file))].sort();
    return [
      'cd apps/web || exit 125',
      'report=$(mktemp) || exit 125',
      'status=0',
      `bunx vitest run --reporter=default --reporter=json --outputFile.json="$report" ${files.map(shellQuote).join(' ')} || status=$?`,
      `[ "$status" = 0 ] || [ "$status" -gt 127 ] || grep -Eq '"numFailedTests": ?[1-9]' "$report" || status=125`,
      'exit "$status"',
    ].join('\n');
  }
  const packages = [...new Set(targets.map((target) => target.file.split('::')[0]))].sort();
  const filter = targets.map((target) => `(binary_id(=${target.file}) & test(=${target.test}))`).join(' | ');
  return [
    'cargo nextest run --all-features --no-tests=fail',
    ...packages.map((pkg) => `-p ${shellQuote(pkg)}`),
    `-E ${shellQuote(filter)}`,
  ].join(' ');
}

/**
 * Resets the checkout to its commit: tracked edits, staged ones, new and
 * ignored files outside the compile caches. A reset that fails makes the
 * commit untestable rather than tested on a dirty tree.
 */
const RESTORE = "{ git reset --quiet --hard && git clean -fdqx -e target -e node_modules; } || exit 125";

/**
 * The command each probe runs: a clean tree, the suite's `prepare`
 * (untestable, 125, when it fails), then `run`. nextest's exits other than
 * a failed test (100) are untestable too: no test matched (4), setup (96,
 * 105), metadata (102) and build (101) failures. An exit above 127 (the
 * runner killed, as by the out-of-memory killer) is untestable too, rather
 * than a failure or aborting `git bisect run`.
 */
export function probeCommand(suite: Suite, prepare: string, run: string): string {
  return [
    RESTORE,
    prepare && `bash -euo pipefail -c ${shellQuote(prepare)} || exit 125`,
    `(${run})`,
    'status=$?',
    suite === 'cloud' ? 'case "$status" in 0 | 100) ;; *) status=125 ;; esac' : '',
    'if [ "$status" -gt 127 ]; then status=125; fi',
    'exit "$status"',
  ]
    .filter(Boolean)
    .join('\n');
}

/** The environment the tests see: no token, whatever the caller held. */
function testEnv(): NodeJS.ProcessEnv {
  const { MAIN_GUARD_AGENT_KEY: _key, GH_TOKEN: _token, GITHUB_TOKEN: _github, ...env } = process.env;
  return env;
}

/** Runs `command` in `cwd` and returns its exit status; killed, it is untestable (125). */
export function probe(command: string, cwd: string): number {
  return spawnSync('bash', ['-c', command], { cwd, stdio: 'inherit', env: testEnv() }).status ?? 125;
}

/** Runs git in `cwd` and returns its trimmed output, failing on an error. */
export function git(cwd: string, ...args: string[]): string {
  const run = spawnSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  if (run.status !== 0) {
    throw new Error(`git ${args.join(' ')}: ${run.stderr}`);
  }
  return run.stdout.trim();
}

/** A file's contents at `rev`, or empty when `rev` has no such file; fails on any other error. */
function gitShow(cwd: string, rev: string, file: string): string {
  if (!tryGit(cwd, 'cat-file', '-e', `${rev}:${file}`)) {
    return '';
  }
  return git(cwd, 'cat-file', 'blob', `${rev}:${file}`);
}

/** Runs git in `cwd`; true when it succeeded. */
function tryGit(cwd: string, ...args: string[]): boolean {
  return spawnSync('git', args, { cwd, encoding: 'utf8' }).status === 0;
}

/** Checks `sha` out, detached, from a clean tree. */
function checkout(cwd: string, sha: string): void {
  git(cwd, 'reset', '--quiet', '--hard');
  git(cwd, 'clean', '-fdq');
  git(cwd, 'checkout', '--quiet', '--detach', sha);
}

/** The statuses of `runs` runs of `command` at `sha`. */
export function rerun(cwd: string, sha: string, command: string, runs = 2): number[] {
  checkout(cwd, sha);
  return Array.from({ length: runs }, () => probe(command, cwd));
}

/**
 * The first commit on the first-parent path from `good` to `bad` at which
 * `command` fails, or why there is none. `command` must pass at `good`.
 * A command that exits 125 marks the commit untestable, and bisect skips it.
 */
export function bisect(
  cwd: string,
  good: string,
  bad: string,
  command: string,
): { culprit: string } | { reason: string } {
  if (good === bad || !git(cwd, 'rev-list', '--first-parent', bad).split('\n').includes(good)) {
    return { reason: `the last green commit ${good.slice(0, 10)} is not an earlier commit of main before ${bad.slice(0, 10)}` };
  }
  checkout(cwd, good);
  const atGood = probe(command, cwd);
  if (atGood === 125) {
    return { reason: `the suite cannot be set up at the last green commit ${good.slice(0, 10)}` };
  }
  if (atGood !== 0) {
    return { reason: `the failing tests fail at the last green commit ${good.slice(0, 10)} too` };
  }
  git(cwd, 'bisect', 'start', '--first-parent', bad, good);
  try {
    const run = spawnSync('git', ['bisect', 'run', 'bash', '-c', command], {
      cwd,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'inherit'],
      env: testEnv(),
      maxBuffer: 64 * 1024 * 1024,
    });
    process.stdout.write(run.stdout ?? '');
    // Git words the verdict differently across versions; the ref is stable.
    if (run.status === 0 && /first (bad|'bad') commit/.test(run.stdout ?? '')) {
      return { culprit: git(cwd, 'rev-parse', 'refs/bisect/bad') };
    }
    return { reason: 'bisect named no single commit (untestable commits in the range)' };
  } finally {
    git(cwd, 'bisect', 'reset');
    git(cwd, 'reset', '--quiet', '--hard');
    git(cwd, 'clean', '-fdq');
  }
}

/** The files that differ between two commits or trees, both sides of a rename, as raw paths. */
function changedBetween(cwd: string, from: string, to: string): string[] {
  const run = spawnSync('git', ['diff', '--name-only', '-z', '--no-renames', from, to], {
    cwd,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
  if (run.status !== 0) {
    throw new Error(`git diff ${from} ${to}: ${run.stderr}`);
  }
  return [...new Set(run.stdout.split('\0').filter(Boolean))].sort();
}

/** The files `sha` changes against its first parent, which is what a revert undoes. */
export function changedFiles(cwd: string, sha: string): string[] {
  return changedBetween(cwd, `${sha}^1`, sha);
}

/** The paths `sha` changes that no revert can undo. */
export function protectedPaths(cwd: string, sha: string): string[] {
  return changedFiles(cwd, sha).filter((path) => PROTECTED.some((pattern) => pattern.test(path)));
}

/**
 * Why a fix's `diff` (against its base, with `files` changed) is not allowed,
 * or an empty list: it may change only files the culprit changed, never a
 * test file, a test's configuration or setup, or a file `withTests` names
 * (one with tests in it), may add no skip, and may remove no assertion.
 */
export function fixViolations(diff: string, files: string[], allowed: string[], withTests: string[] = []): string[] {
  const violations: string[] = [];
  if (files.length === 0) {
    violations.push('the agent changed nothing');
  }
  for (const file of files) {
    if (TEST_FILE.test(file)) {
      violations.push(`edits the test file ${file}`);
    } else if (withTests.includes(file)) {
      violations.push(`edits ${file}, which has tests in it`);
    } else if (!allowed.includes(file)) {
      violations.push(`edits ${file}, which the culprit did not change`);
    } else if (PROTECTED.some((pattern) => pattern.test(file))) {
      violations.push(`edits ${file}, which a revert cannot undo`);
    }
  }
  if (WEAKENING.test(diff)) {
    violations.push('skips or weakens a test');
  }
  if (REMOVED_ASSERTION.test(diff)) {
    violations.push('removes an assertion');
  }
  return violations;
}

/** The culprit's pull request: `subject (#123)` → `123`. */
export function prNumber(subject: string): string | null {
  return /\(#(\d+)\)\s*$/.exec(subject)?.[1] ?? null;
}

export type FindInputs = {
  cwd: string;
  suite: Suite;
  red: string;
  green: string;
  targets: Target[];
  /** The probe command (`probeCommand`). */
  command: string;
};

/** Steps 1–4: a flake, no culprit, a protected culprit, or one to propose a change for. */
export function find(inputs: FindInputs): Outcome {
  const { cwd, suite, red, green, targets, command } = inputs;
  if (targets.length === 0) {
    return { kind: 'unknown', reason: `no ${suite} JUnit report names a failed test` };
  }
  const statuses = rerun(cwd, red, command);
  const passed = statuses.filter((status) => status === 0).length;
  if (passed > 0) {
    return { kind: 'flake', passes: passed };
  }
  if (statuses.includes(125)) {
    return { kind: 'inconclusive', reason: `the suite cannot be set up at the red commit ${red.slice(0, 10)}` };
  }
  const found = bisect(cwd, green, red, command);
  if ('reason' in found) {
    return { kind: 'inconclusive', reason: found.reason };
  }
  const paths = protectedPaths(cwd, found.culprit);
  if (paths.length > 0) {
    return { kind: 'protected', culprit: found.culprit, paths };
  }
  return { kind: 'culprit', culprit: found.culprit };
}

/**
 * The agent's attempt at a fix, made at `onto` within `minutes`: what it
 * changed, as a binary patch, or why there is none. The agent reads its task
 * from MAIN_GUARD_TASK. Nothing here runs the tests.
 */
export function agentPatch(
  cwd: string,
  agent: string,
  minutes: number,
  onto: string,
  task: string,
): { patch: string } | { reason: string } {
  checkout(cwd, onto);
  const run = spawnSync('timeout', ['--kill-after=30', `${minutes}m`, 'bash', '-c', agent], {
    cwd,
    stdio: 'inherit',
    env: { ...process.env, MAIN_GUARD_TASK: task },
  });
  if (run.status === 124 || run.status === 137) {
    return { reason: `the agent ran out of its ${minutes} minutes` };
  }
  // The agent may have committed; take everything it changed since `onto`.
  git(cwd, 'add', '--all');
  const patch = spawnSync('git', ['diff', '--cached', '--binary', '--full-index', onto], {
    cwd,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  }).stdout;
  return patch ? { patch } : { reason: 'the agent changed nothing' };
}

export type ProposeInputs = {
  cwd: string;
  culprit: string;
  onto: string;
  /** The probe command (`probeCommand`). */
  command: string;
  /** The agent's patch, or why there is none. */
  agent?: { patch: string } | { reason: string };
};

/**
 * Applies `patch` to `onto` and commits exactly that tree, checked out, when
 * the patch keeps to the fix rules; the commit, or why not.
 */
function candidateFix(cwd: string, culprit: string, onto: string, patch: string): { commit: string } | { reason: string } {
  checkout(cwd, onto);
  const file = join(mkdtempSync(join(tmpdir(), 'main-guard-patch-')), 'agent.patch');
  writeFileSync(file, patch);
  if (!tryGit(cwd, 'apply', '--index', '--binary', file)) {
    checkout(cwd, onto);
    return { reason: "the agent's patch does not apply to main" };
  }
  const tree = git(cwd, 'write-tree');
  const diff = git(cwd, 'diff', onto, tree);
  const files = changedBetween(cwd, onto, tree);
  const withTests = files.filter((file) =>
    [onto, tree].some((rev) => hasTests(gitShow(cwd, rev, file))),
  );
  const violations = fixViolations(diff, files, changedFiles(cwd, culprit), withTests);
  if (violations.length > 0) {
    checkout(cwd, onto);
    return { reason: `the agent's fix ${violations.join('; ')}` };
  }
  const commit = git(cwd, 'commit-tree', tree, '-p', onto, '-m', `fix: repair main after ${culprit.slice(0, 10)}`);
  checkout(cwd, commit);
  return { commit };
}

/** Steps 5–7: a fix or revert that makes the failing tests pass on `main`. */
export function propose(inputs: ProposeInputs): Outcome {
  const { cwd, culprit, onto, command } = inputs;
  const short = culprit.slice(0, 10);
  checkout(cwd, onto);
  const atMain = probe(command, cwd);
  if (atMain === 0) {
    return { kind: 'recovered', culprit };
  }
  if (atMain === 125) {
    return { kind: 'unresolved', culprit, reason: 'the suite cannot be set up on main' };
  }
  let agentReason: string | undefined;
  if (inputs.agent && 'patch' in inputs.agent) {
    const candidate = candidateFix(cwd, culprit, onto, inputs.agent.patch);
    if ('commit' in candidate) {
      // The probe resets to the commit, so it tests exactly the tree proposed.
      if (probe(command, cwd) === 0) {
        const branch = `main-guard/fix-${short}`;
        git(cwd, 'branch', '--force', branch, candidate.commit);
        return { kind: 'fix', culprit, branch };
      }
      agentReason = 'the failing tests still fail with the agent fix';
    } else {
      agentReason = candidate.reason;
    }
  } else if (inputs.agent) {
    agentReason = inputs.agent.reason;
  }
  const branch = `main-guard/revert-${short}`;
  checkout(cwd, onto);
  git(cwd, 'checkout', '--quiet', '-B', branch);
  // A merge on the first-parent path reverts to its first parent.
  const merge = git(cwd, 'rev-list', '--parents', '-n', '1', culprit).split(' ').length > 2;
  if (!tryGit(cwd, 'revert', '--no-edit', ...(merge ? ['-m', '1'] : []), culprit)) {
    tryGit(cwd, 'revert', '--abort');
    checkout(cwd, onto);
    tryGit(cwd, 'branch', '--quiet', '-D', branch);
    return { kind: 'conflict', culprit };
  }
  if (probe(command, cwd) !== 0) {
    checkout(cwd, onto);
    tryGit(cwd, 'branch', '--quiet', '-D', branch);
    return {
      kind: 'unresolved',
      culprit,
      reason: 'the failing tests still fail on main with the culprit reverted, so another commit breaks them too',
    };
  }
  return { kind: 'revert', culprit, branch, agent: agentReason };
}

/** The agent's task: what failed, where, and what it may not do. */
export function agentTask(culprit: string, subject: string, targets: Target[], files: string[]): string {
  return [
    `Commit ${culprit} ("${subject}") made these tests fail on main:`,
    ...targets.map((target) => `- ${target.file} ${target.test}`),
    '',
    'Fix the code so they pass again. Rules:',
    `- Edit only these files, which the commit changed: ${files.join(', ')}.`,
    '- Never edit a test, its fixtures or configuration, and never skip, delete or weaken an assertion.',
    '- Keep what the commit was for; fix the regression, do not undo the feature.',
    '- If you cannot fix it within these rules, change nothing.',
  ].join('\n');
}

export type Context = {
  suite: Suite;
  red: string;
  green: string;
  runUrl: string;
  subject?: string;
  author?: string;
  targets: Target[];
};

/** The pull request for a revert or fix, and the channel's message. */
export function describe(outcome: Outcome, context: Context): { title?: string; body?: string; message: string } {
  const red = context.red.slice(0, 10);
  const green = context.green.slice(0, 10);
  const failing = context.targets
    .slice(0, 8)
    .map((target) => `- \`${target.file}\` ${target.test}`)
    .concat(context.targets.length > 8 ? [`- and ${context.targets.length - 8} more`] : []);
  const head = `🛡️ Main guard, ${context.suite} suite, ${green}..${red} ([red run](${context.runUrl}))`;
  const culpritLine = (culprit: string) =>
    [`\`${culprit.slice(0, 10)}\``, context.subject, context.author && `by ${context.author}`].filter(Boolean).join(' ');
  const say = (line: string) => ({ message: `${head}\n${line}\n${failing.join('\n')}` });
  switch (outcome.kind) {
    case 'unknown':
      return { message: `${head}\nCould not narrow it down: ${outcome.reason}. Read the run.` };
    case 'flake':
      return say(
        `Flaky: the failing tests passed ${outcome.passes} of 2 re-runs at ${red}. Nothing reverted; fix or delete the flaky test.`,
      );
    case 'inconclusive':
      return say(`No culprit: ${outcome.reason}.`);
    case 'protected':
      return say(
        `Culprit ${culpritLine(outcome.culprit)} changes ${outcome.paths.join(', ')}, which a revert cannot undo. Not reverting: its author fixes forward.`,
      );
    case 'culprit':
      return say(`Culprit ${culpritLine(outcome.culprit)}. Proposing a fix or revert did not finish: read the run.`);
    case 'recovered':
      return say(`Culprit ${culpritLine(outcome.culprit)}, but the failing tests pass on main again. Nothing proposed.`);
    case 'unresolved':
      return say(`Culprit ${culpritLine(outcome.culprit)}. Nothing proposed: ${outcome.reason}. Its author fixes forward.`);
    case 'conflict':
      return say(`Culprit ${culpritLine(outcome.culprit)} does not revert cleanly on main. Its author fixes forward.`);
    case 'fix':
    case 'revert': {
      const culprit = outcome.culprit;
      const short = culprit.slice(0, 10);
      const fix = outcome.kind === 'fix';
      const pr = prNumber(context.subject ?? '');
      const title = fix ? `fix: repair the tests ${short} broke on main` : `revert: ${context.subject ?? short}`;
      const body = [
        '## Why',
        '',
        `\`Main Tests\` turned red between ${green} and ${red}. Re-running the failing tests at ${red} failed both times, they pass at ${green}, and bisecting the commits between names ${short}${pr ? ` (#${pr})` : ''} as the first that fails them. They pass on main with this change.`,
        '',
        '## What',
        '',
        fix
          ? `- A fix forward, limited to the files ${short} changed, that makes the failing tests pass without editing them.`
          : `- Reverts ${short}${pr ? ` (#${pr})` : ''} cleanly.`,
        ...(outcome.kind === 'revert' && outcome.agent ? [`- No fix forward: ${outcome.agent}.`] : []),
        '',
        'Failing tests:',
        '',
        ...failing,
      ].join('\n');
      return {
        title,
        body,
        message: `${head}\nCulprit ${culpritLine(culprit)}. ${fix ? 'Fix forward' : 'Revert'} on \`${outcome.branch}\`; its pull request follows.\n${failing.join('\n')}`,
      };
    }
  }
}

const env = (name: string) => process.env[name] ?? '';

/** The failing tests the reports under MAIN_GUARD_REPORTS name for the suite. */
function readTargets(suite: Suite): Target[] {
  return suiteReports(env('MAIN_GUARD_REPORTS'), suite).flatMap((file) => junitTargets(readFileSync(file, 'utf8')));
}

/** The command each probe of the suite runs. MAIN_GUARD_COMMAND stands in for the tests in dry runs. */
function suiteCommand(suite: Suite, targets: Target[]): string {
  return probeCommand(suite, env('MAIN_GUARD_PREPARE'), env('MAIN_GUARD_COMMAND') || testCommand(suite, targets));
}

/** Writes the outcome, the message, and the culprit and its pull request to `out`. */
function record(out: string, cwd: string, outcome: Outcome, context: Omit<Context, 'subject' | 'author'>) {
  const culprit = 'culprit' in outcome ? outcome.culprit : undefined;
  const subject = culprit ? git(cwd, 'log', '-1', '--format=%s', culprit) : undefined;
  const author = culprit ? git(cwd, 'log', '-1', '--format=%an', culprit) : undefined;
  const text = describe(outcome, { ...context, subject, author });
  mkdirSync(out, { recursive: true });
  writeFileSync(`${out}/outcome`, outcome.kind);
  writeFileSync(`${out}/message.md`, text.message);
  if (culprit) {
    writeFileSync(`${out}/culprit`, culprit);
  }
  const pr = prNumber(subject ?? '');
  if (pr) {
    writeFileSync(`${out}/pr`, pr);
  }
  appendFileSync(env('GITHUB_STEP_SUMMARY'), `${text.message}\n`);
  return text;
}

/** The find step: steps 1–4. Sets the `culprit` output when there is a change to propose. */
export function main(): void {
  const suite = env('MAIN_GUARD_SUITE') as Suite;
  const out = env('MAIN_GUARD_OUT');
  const cwd = process.cwd();
  const targets = readTargets(suite);
  const red = env('MAIN_GUARD_RED');
  const green = env('MAIN_GUARD_GREEN');
  const outcome = find({ cwd, suite, red, green, targets, command: suiteCommand(suite, targets) });
  record(out, cwd, outcome, { suite, red, green, runUrl: env('MAIN_GUARD_RUN_URL'), targets });
  writeFileSync(`${out}/targets.json`, JSON.stringify(targets));
  if (outcome.kind === 'culprit') {
    appendFileSync(env('GITHUB_OUTPUT'), `culprit=${outcome.culprit}\n`);
  }
}

/** Reads what the find step left in MAIN_GUARD_FOUND. */
function found(): { culprit: string; targets: Target[] } {
  const dir = env('MAIN_GUARD_FOUND');
  const culprit = readFileSync(`${dir}/culprit`, 'utf8').trim();
  if (!/^[0-9a-f]{40}$/.test(culprit)) {
    throw new Error(`not a commit: ${culprit}`);
  }
  return { culprit, targets: JSON.parse(readFileSync(`${dir}/targets.json`, 'utf8')) };
}

/** The agent step: writes `agent.patch`, or why there is none to `agent-reason`, and the `onto` it worked on. */
export function agentStep(): void {
  const cwd = process.cwd();
  const out = env('MAIN_GUARD_OUT');
  const { culprit, targets } = found();
  const onto = git(cwd, 'rev-parse', 'origin/main');
  const task = agentTask(culprit, git(cwd, 'log', '-1', '--format=%s', culprit), targets, changedFiles(cwd, culprit));
  const result = agentPatch(cwd, env('MAIN_GUARD_AGENT'), Number(env('MAIN_GUARD_AGENT_MINUTES') || '20'), onto, task);
  mkdirSync(out, { recursive: true });
  writeFileSync(`${out}/onto`, onto);
  if ('patch' in result) {
    writeFileSync(`${out}/agent.patch`, result.patch);
  } else {
    writeFileSync(`${out}/agent-reason`, result.reason);
  }
}

/** What the agent step left in `dir`, for `propose`; nothing when the agent did not run. */
function agentResult(dir: string, onto: string): ProposeInputs['agent'] {
  if (!dir || !existsSync(`${dir}/onto`)) {
    return undefined;
  }
  // The agent worked on the `main` of its own checkout; a newer one is not its base.
  if (readFileSync(`${dir}/onto`, 'utf8').trim() !== onto) {
    return { reason: 'main moved on while the agent worked' };
  }
  if (existsSync(`${dir}/agent.patch`)) {
    return { patch: readFileSync(`${dir}/agent.patch`, 'utf8') };
  }
  return { reason: existsSync(`${dir}/agent-reason`) ? readFileSync(`${dir}/agent-reason`, 'utf8') : 'the agent left nothing' };
}

/** The propose step: steps 5–7, and the commit for the report job. */
export function proposeStep(): void {
  const suite = env('MAIN_GUARD_SUITE') as Suite;
  const cwd = process.cwd();
  const out = env('MAIN_GUARD_OUT');
  const { culprit, targets } = found();
  const red = env('MAIN_GUARD_RED');
  const green = env('MAIN_GUARD_GREEN');
  const onto = git(cwd, 'rev-parse', 'origin/main');
  const agent = agentResult(env('MAIN_GUARD_AGENT_OUT'), onto);
  const outcome = propose({ cwd, culprit, onto, command: suiteCommand(suite, targets), agent });
  const text = record(out, cwd, outcome, { suite, red, green, runUrl: env('MAIN_GUARD_RUN_URL'), targets });
  if ('branch' in outcome && text.title && text.body) {
    // The commit, for the job that holds the token to push it.
    writeFileSync(`${out}/branch`, outcome.branch);
    writeFileSync(`${out}/onto`, onto);
    writeFileSync(`${out}/title`, text.title);
    writeFileSync(`${out}/body.md`, text.body);
    writeFileSync(`${out}/change.patch`, `${git(cwd, 'format-patch', '-1', '--binary', '--stdout', outcome.branch)}\n`);
  }
}

/**
 * Which suites' reports, under `dir` as the red run uploaded them, name a
 * failed test the guard can reproduce; the guard runs a job only for those.
 */
export function triage(dir: string): Record<Suite, boolean> {
  const failed = (prefix: string, suite: Suite) =>
    existsSync(dir) &&
    readdirSync(dir)
      .filter((name) => name.startsWith(prefix))
      .some((name) =>
        suiteReports(`${dir}/${name}`, suite).some((file) => junitTargets(readFileSync(file, 'utf8')).length > 0),
      );
  return { web: failed('main-tests-report-web', 'web'), cloud: failed('main-tests-report-cloud-storage', 'cloud') };
}

/** A workflow run, as the API returns it. */
export type Run = { head_sha?: string; path?: string; head_branch?: string; conclusion?: string | null };

/**
 * Why this run, of `ref`, or its inputs do not name a `Main Tests` run on
 * `main` that failed (or is still finishing, since its last job starts the
 * guard) at the red commit; null when they do. The ref is compared here
 * because an expression's `==` ignores case: a branch named `Main` is not
 * `main`.
 */
export function inputProblem(
  inputs: { ref: string; red: string; green: string; runId: string },
  run: Run | null,
): string | null {
  if (inputs.ref !== 'refs/heads/main') {
    return `this run is of ${inputs.ref}, not main`;
  }
  if (!/^[0-9a-f]{40}$/.test(inputs.red) || !/^[0-9a-f]{40}$/.test(inputs.green)) {
    return 'red_sha and green_sha must be full commit shas';
  }
  if (!/^\d+$/.test(inputs.runId)) {
    return 'run_id must be a run id';
  }
  if (!run) {
    return `run ${inputs.runId} was not found`;
  }
  if (!run.path?.endsWith('/main_tests.yml') || run.head_branch !== 'main') {
    return `run ${inputs.runId} is not a Main Tests run on main`;
  }
  if (run.head_sha !== inputs.red) {
    return `run ${inputs.runId} tested ${run.head_sha?.slice(0, 10)}, not ${inputs.red.slice(0, 10)}`;
  }
  if (run.conclusion && run.conclusion !== 'failure') {
    return `run ${inputs.runId} did not fail (${run.conclusion})`;
  }
  return null;
}

/** The triage step: checks the inputs, then sets the `web` and `cloud` outputs. */
export function triageStep(): void {
  const inputs = { ref: env('GITHUB_REF'), red: env('MAIN_GUARD_RED'), green: env('MAIN_GUARD_GREEN'), runId: env('MAIN_GUARD_RUN_ID') };
  const api = /^\d+$/.test(inputs.runId)
    ? spawnSync('gh', ['api', `repos/${env('GITHUB_REPOSITORY')}/actions/runs/${inputs.runId}`], { encoding: 'utf8' })
    : null;
  const problem = inputProblem(inputs, api?.status === 0 ? (JSON.parse(api.stdout) as Run) : null);
  if (problem) {
    throw new Error(`Not guarding: ${problem}.`);
  }
  const suites = triage(env('MAIN_GUARD_REPORTS'));
  appendFileSync(env('GITHUB_OUTPUT'), `web=${suites.web}\ncloud=${suites.cloud}\n`);
}
