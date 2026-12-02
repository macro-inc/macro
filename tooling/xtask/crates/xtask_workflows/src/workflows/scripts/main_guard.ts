// Finds what turned `main` red and proposes the way back. `main_guard.yml`
// runs it once `Main Tests` turns red, in one job per suite that failed, with
// the suite's environment set up and `main` checked out with its history.
//
// 1. The failing tests come from the red run's JUnit reports (MAIN_GUARD_REPORTS):
//    Vitest files for the web suite, nextest tests for the workspace suite.
//    A failure no report names (a functional or browser suite, a job that
//    failed before its tests) cannot be narrowed down, so the guard stops
//    and says so.
// 2. It runs those tests twice at the red commit. If either run passes, the
//    failure is a flake: nothing is reverted, and the message says so.
// 3. It checks that they pass at the last green commit, then bisects the
//    first-parent history between the two with `git bisect run`, running only
//    those tests, to the first commit that fails them.
// 4. A culprit that touches a path no revert can undo (PROTECTED: migrations,
//    infrastructure, workflows) is never reverted: the message asks its
//    author to fix forward.
// 5. Otherwise, when MAIN_GUARD_AGENT names an agent command, the agent gets
//    MAIN_GUARD_AGENT_MINUTES to fix forward, editing only files the culprit
//    changed and no test. A fix that edits anything else, weakens or skips a
//    test, or leaves the tests failing is thrown away.
// 6. Without a fix, it reverts the culprit on a branch off `origin/main`. A
//    revert that conflicts is abandoned and the message asks for a fix by
//    hand.
//
// It never pushes and holds no token that could: it writes what it found to
// MAIN_GUARD_OUT (`outcome`, `message.md`, and for a revert or fix the
// `branch`, the commit it starts from in `onto`, the pull request's `title`
// and `body.md`, and the commit as `change.patch`). The workflow's report
// job pushes the branch and opens the pull request through the normal flow.
// The tests it runs see neither MAIN_GUARD_AGENT_KEY nor GH_TOKEN.

import { spawnSync } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';

/** The suites the guard knows how to narrow down. */
export type Suite = 'web' | 'cloud';

/** A failing test, as its JUnit report names it. */
export type Target = { file: string; test: string };

/** What the guard found, and what it left for the next steps. */
export type Outcome =
  | { kind: 'unknown'; reason: string }
  | { kind: 'flake'; passes: number }
  | { kind: 'inconclusive'; reason: string }
  | { kind: 'protected'; culprit: string; paths: string[] }
  | { kind: 'fix'; culprit: string; branch: string }
  | { kind: 'revert'; culprit: string; branch: string; agent?: string }
  | { kind: 'conflict'; culprit: string };

/**
 * Paths whose change a revert cannot undo: a migration has already run on
 * dev, a stack has already been applied, and a workflow change needs a
 * token with the workflows scope. A culprit touching one is fixed forward.
 */
export const PROTECTED: RegExp[] = [
  /(^|\/)migrations\//,
  /^infra\//,
  /^\.github\/workflows\//,
  /^\.github\/services-config\.json$/,
];

/** Changes an agent's fix may never make: test files and test skips. */
const TEST_FILE = /(\.(test|spec)\.[cm]?[jt]sx?$|(^|\/)tests?\/|(^|\/)test\.rs$|_test\.rs$)/;
const WEAKENING = /^\+.*(\.(skip|only|todo)\(|\bxit\(|\bxdescribe\(|#\[ignore\b|test\.fails\b|expect\.soft\b)/m;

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
 * `classname` and the test in `name`; nextest names `<package>::<binary>`
 * in `classname` and the test path in `name`.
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

/** Quotes `text` as one shell word. */
export function shellQuote(text: string): string {
  return `'${text.replace(/'/g, `'\\''`)}'`;
}

/**
 * The command that runs only `targets`: Vitest over their files, nextest over
 * their packages with an exact filter on each test.
 */
export function testCommand(suite: Suite, targets: Target[]): string {
  if (suite === 'web') {
    const files = [...new Set(targets.map((target) => target.file))].sort();
    return `cd apps/web && bunx vitest run ${files.map(shellQuote).join(' ')}`;
  }
  const packages = [...new Set(targets.map((target) => target.file.split('::')[0]))].sort();
  const filter = targets
    .map((target) => `(package(${target.file.split('::')[0]}) & test(=${target.test}))`)
    .join(' | ');
  return [
    'cargo nextest run --all-features --no-tests=pass',
    ...packages.map((pkg) => `-p ${shellQuote(pkg)}`),
    `-E ${shellQuote(filter)}`,
  ].join(' ');
}

/** Runs `command` in `cwd`; true when it passes. */
export function passes(command: string, cwd: string): boolean {
  // The tests get no token: neither the agent's key nor the API token.
  const { MAIN_GUARD_AGENT_KEY: _key, GH_TOKEN: _token, ...env } = process.env;
  return spawnSync('bash', ['-c', command], { cwd, stdio: 'inherit', env }).status === 0;
}

/** Runs git in `cwd` and returns its trimmed output, failing on an error. */
export function git(cwd: string, ...args: string[]): string {
  const run = spawnSync('git', args, { cwd, encoding: 'utf8' });
  if (run.status !== 0) {
    throw new Error(`git ${args.join(' ')}: ${run.stderr}`);
  }
  return run.stdout.trim();
}

/** Runs git in `cwd`; true when it succeeded. */
function tryGit(cwd: string, ...args: string[]): boolean {
  return spawnSync('git', args, { cwd, encoding: 'utf8' }).status === 0;
}

/** How many of `runs` runs of `command` at `sha` pass. */
export function flakePasses(cwd: string, sha: string, command: string, runs = 2): number {
  git(cwd, 'checkout', '--quiet', '--detach', sha);
  let passed = 0;
  for (let run = 0; run < runs; run++) {
    if (passes(command, cwd)) {
      passed++;
    }
  }
  return passed;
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
  git(cwd, 'checkout', '--quiet', '--detach', good);
  if (!passes(command, cwd)) {
    return { reason: `the failing tests fail at the last green commit ${good.slice(0, 10)} too` };
  }
  git(cwd, 'bisect', 'start', '--first-parent', bad, good);
  try {
    // Any other exit above 127 would abort `git bisect run`; count it as a failure.
    const run = spawnSync(
      'git',
      ['bisect', 'run', 'bash', '-c', `${command}\nstatus=$?\n[ "$status" -gt 127 ] && exit 1\nexit "$status"`],
      { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] },
    );
    process.stdout.write(run.stdout ?? '');
    // Git words the verdict differently across versions; the ref is stable.
    if (run.status === 0 && /first (bad|'bad') commit/.test(run.stdout ?? '')) {
      return { culprit: git(cwd, 'rev-parse', 'refs/bisect/bad') };
    }
    return { reason: 'bisect named no single commit (untestable commits in the range)' };
  } finally {
    git(cwd, 'bisect', 'reset');
  }
}

/** The paths `sha` changes that no revert can undo. */
export function protectedPaths(cwd: string, sha: string): string[] {
  return git(cwd, 'diff-tree', '--no-commit-id', '--name-only', '-r', sha)
    .split('\n')
    .filter((path) => path && PROTECTED.some((pattern) => pattern.test(path)));
}

/** The files `sha` changes. */
export function changedFiles(cwd: string, sha: string): string[] {
  return git(cwd, 'diff-tree', '--no-commit-id', '--name-only', '-r', sha)
    .split('\n')
    .filter(Boolean);
}

/**
 * Why a fix's `diff` (against its base, with `files` changed) is not allowed,
 * or an empty list: it may change only files the culprit changed, never a
 * test file, and may add no skip.
 */
export function fixViolations(diff: string, files: string[], allowed: string[]): string[] {
  const violations: string[] = [];
  if (files.length === 0) {
    violations.push('the agent changed nothing');
  }
  for (const file of files) {
    if (TEST_FILE.test(file)) {
      violations.push(`edits the test file ${file}`);
    } else if (!allowed.includes(file)) {
      violations.push(`edits ${file}, which the culprit did not change`);
    }
  }
  if (WEAKENING.test(diff)) {
    violations.push('skips or weakens a test');
  }
  return violations;
}

/** Reverts `culprit` on `branch`, started at `onto`; false when it conflicts. */
export function revert(cwd: string, culprit: string, onto: string, branch: string): boolean {
  git(cwd, 'checkout', '--quiet', '-B', branch, onto);
  if (tryGit(cwd, 'revert', '--no-edit', culprit)) {
    return true;
  }
  tryGit(cwd, 'revert', '--abort');
  return false;
}

/**
 * Lets the agent fix `culprit` forward on `branch`, started at `onto`, within
 * `minutes`; true when it leaves an allowed fix the tests pass with, committed.
 * The agent reads its task from MAIN_GUARD_TASK.
 */
export function agentFix(
  cwd: string,
  agent: string,
  minutes: number,
  culprit: string,
  onto: string,
  branch: string,
  command: string,
  task: string,
): { fixed: true } | { fixed: false; reason: string } {
  git(cwd, 'checkout', '--quiet', '-B', branch, onto);
  const allowed = changedFiles(cwd, culprit);
  const run = spawnSync('timeout', ['--kill-after=30', `${minutes}m`, 'bash', '-c', agent], {
    cwd,
    stdio: 'inherit',
    env: { ...process.env, MAIN_GUARD_TASK: task },
  });
  const discard = (reason: string) => {
    tryGit(cwd, 'reset', '--quiet', '--hard', onto);
    tryGit(cwd, 'clean', '-fdq');
    return { fixed: false as const, reason };
  };
  if (run.status === 124 || run.status === 137) {
    return discard(`the agent ran out of its ${minutes} minutes`);
  }
  // The agent may have committed; judge everything it changed since `onto`.
  git(cwd, 'add', '--all');
  const files = git(cwd, 'diff', '--cached', '--name-only', onto).split('\n').filter(Boolean);
  const diff = git(cwd, 'diff', '--cached', onto);
  const violations = fixViolations(diff, files, allowed);
  if (violations.length > 0) {
    return discard(`the agent's fix ${violations.join('; ')}`);
  }
  if (!passes(command, cwd)) {
    return discard('the failing tests still fail with the agent fix');
  }
  git(cwd, 'reset', '--quiet', '--soft', onto);
  git(cwd, 'add', '--all');
  git(cwd, 'commit', '--quiet', '-m', `fix: repair main after ${culprit.slice(0, 10)}`);
  return { fixed: true };
}

/** `subject (#123)` → `123`. */
export function prNumber(subject: string): string | null {
  return /\(#(\d+)\)\s*$/.exec(subject)?.[1] ?? null;
}

export type Inputs = {
  cwd: string;
  suite: Suite;
  red: string;
  green: string;
  onto: string;
  targets: Target[];
  /** Runs before the tests at each commit: the suite's build steps. */
  prepare: string;
  /** Replaces the suite's command for the failing tests (dry runs). */
  command?: string;
  agent?: string;
  agentMinutes: number;
  /** The agent's task for a culprit. */
  task: (culprit: string) => string;
};

/** Runs the guard over `inputs`; see the header for the steps. */
export function guard(inputs: Inputs): Outcome {
  const { cwd, suite, red, green, onto, targets } = inputs;
  if (targets.length === 0) {
    return { kind: 'unknown', reason: `no ${suite} JUnit report names a failed test` };
  }
  // A commit the suite cannot even be set up at is untestable (125), which
  // bisect skips, rather than bad.
  const run = inputs.command ?? testCommand(suite, targets);
  // The prepare step runs in a shell of its own, so `set -e` holds there
  // although the `||` tests it. Whatever either changes in tracked files (a
  // setup that edits a config file) is undone after, so bisect, the revert
  // and the agent always start from a clean tree; a staged fix survives.
  const restore = 'git checkout --quiet -- .';
  const command = [
    inputs.prepare && `bash -euo pipefail -c ${shellQuote(inputs.prepare)} || { ${restore}; exit 125; }`,
    `(${run})`,
    'status=$?',
    restore,
    'exit "$status"',
  ]
    .filter(Boolean)
    .join('\n');
  // The setup steps before this one may have edited tracked files too.
  git(cwd, 'checkout', '--quiet', '--', '.');
  const passed = flakePasses(cwd, red, command);
  if (passed > 0) {
    return { kind: 'flake', passes: passed };
  }
  const found = bisect(cwd, green, red, command);
  if ('reason' in found) {
    return { kind: 'inconclusive', reason: found.reason };
  }
  const culprit = found.culprit;
  const paths = protectedPaths(cwd, culprit);
  if (paths.length > 0) {
    return { kind: 'protected', culprit, paths };
  }
  const short = culprit.slice(0, 10);
  let agentReason: string | undefined;
  if (inputs.agent) {
    const branch = `main-guard/fix-${short}`;
    const fixed = agentFix(
      cwd,
      inputs.agent,
      inputs.agentMinutes,
      culprit,
      onto,
      branch,
      command,
      inputs.task(culprit),
    );
    if (fixed.fixed) {
      return { kind: 'fix', culprit, branch };
    }
    agentReason = fixed.reason;
  }
  const branch = `main-guard/revert-${short}`;
  if (!revert(cwd, culprit, onto, branch)) {
    return { kind: 'conflict', culprit };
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
    '- Never edit a test, and never skip, delete or weaken an assertion.',
    '- Keep what the commit was for; fix the regression, do not undo the feature.',
    '- If you cannot fix it within these rules, change nothing.',
  ].join('\n');
}

/** The pull request for a revert or fix, and the channel's message. */
export function describe(
  outcome: Outcome,
  context: {
    suite: Suite;
    red: string;
    green: string;
    runUrl: string;
    subject?: string;
    author?: string;
    targets: Target[];
  },
): { title?: string; body?: string; message: string } {
  const red = context.red.slice(0, 10);
  const green = context.green.slice(0, 10);
  const failing = context.targets
    .slice(0, 8)
    .map((target) => `- \`${target.file}\` ${target.test}`)
    .concat(context.targets.length > 8 ? [`- and ${context.targets.length - 8} more`] : []);
  const head = `🛡️ Main guard, ${context.suite} suite, ${green}..${red} ([red run](${context.runUrl}))`;
  const culpritLine = (culprit: string) =>
    [`\`${culprit.slice(0, 10)}\``, context.subject, context.author && `by ${context.author}`].filter(Boolean).join(' ');
  switch (outcome.kind) {
    case 'unknown':
      return { message: `${head}\nCould not narrow it down: ${outcome.reason}. Read the run.` };
    case 'flake':
      return {
        message: `${head}\nFlaky: the failing tests passed ${outcome.passes} of 2 re-runs at ${red}. Nothing reverted; fix or delete the flaky test.\n${failing.join('\n')}`,
      };
    case 'inconclusive':
      return { message: `${head}\nNo culprit: ${outcome.reason}.\n${failing.join('\n')}` };
    case 'protected':
      return {
        message: `${head}\nCulprit ${culpritLine(outcome.culprit)} changes ${outcome.paths.join(', ')}, which a revert cannot undo. Not reverting: its author fixes forward.\n${failing.join('\n')}`,
      };
    case 'conflict':
      return {
        message: `${head}\nCulprit ${culpritLine(outcome.culprit)} does not revert cleanly on main. Its author fixes forward.\n${failing.join('\n')}`,
      };
    case 'fix':
    case 'revert': {
      const culprit = outcome.culprit;
      const short = culprit.slice(0, 10);
      const fix = outcome.kind === 'fix';
      const title = fix
        ? `fix: repair the tests ${short} broke on main`
        : `revert: ${context.subject ?? short}`;
      const body = [
        '## Why',
        '',
        `\`Main Tests\` turned red between ${green} and ${red}. Re-running the failing tests at ${red} failed both times, they pass at ${green}, and bisecting the commits between names ${short} as the first that fails them.`,
        '',
        '## What',
        '',
        fix
          ? `- A fix forward, limited to the files ${short} changed, that makes the failing tests pass without editing them.`
          : `- Reverts ${short}${prNumber(context.subject ?? '') ? ` (#${prNumber(context.subject ?? '')})` : ''} cleanly.`,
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

/** The step: reads its inputs from the environment (MAIN_GUARD_*). */
export function main(): void {
  const env = (name: string) => process.env[name] ?? '';
  const suite = env('MAIN_GUARD_SUITE') as Suite;
  const out = env('MAIN_GUARD_OUT');
  const cwd = process.cwd();
  const targets = xmlFiles(env('MAIN_GUARD_REPORTS')).flatMap((file) => junitTargets(readFileSync(file, 'utf8')));
  const red = env('MAIN_GUARD_RED');
  const green = env('MAIN_GUARD_GREEN');
  const onto = git(cwd, 'rev-parse', 'origin/main');
  const outcome = guard({
    cwd,
    suite,
    red,
    green,
    onto,
    targets,
    prepare: env('MAIN_GUARD_PREPARE'),
    agent: env('MAIN_GUARD_AGENT') || undefined,
    agentMinutes: Number(env('MAIN_GUARD_AGENT_MINUTES') || '20'),
    task: (culprit) =>
      agentTask(culprit, git(cwd, 'log', '-1', '--format=%s', culprit), targets, changedFiles(cwd, culprit)),
  });
  const culprit = 'culprit' in outcome ? outcome.culprit : undefined;
  const subject = culprit ? git(cwd, 'log', '-1', '--format=%s', culprit) : undefined;
  const author = culprit ? authorOf(cwd, culprit) : undefined;
  const text = describe(outcome, { suite, red, green, runUrl: env('MAIN_GUARD_RUN_URL'), subject, author, targets });
  mkdirSync(out, { recursive: true });
  writeFileSync(`${out}/outcome`, outcome.kind);
  writeFileSync(`${out}/message.md`, text.message);
  if ('branch' in outcome && text.title && text.body) {
    // The commit, for the job that holds the token to push.
    writeFileSync(`${out}/branch`, outcome.branch);
    writeFileSync(`${out}/onto`, onto);
    writeFileSync(`${out}/title`, text.title);
    writeFileSync(`${out}/body.md`, text.body);
    writeFileSync(`${out}/change.patch`, git(cwd, 'format-patch', '-1', '--stdout', outcome.branch) + '\n');
  }
  appendFileSync(env('GITHUB_STEP_SUMMARY'), `${text.message}\n`);
}

/** The culprit author's GitHub login, or its git name when the API has none. */
function authorOf(cwd: string, sha: string): string {
  const login = spawnSync(
    'gh',
    ['api', `repos/${process.env.GITHUB_REPOSITORY}/commits/${sha}`, '--jq', '.author.login // empty'],
    { cwd, encoding: 'utf8' },
  );
  const name = login.status === 0 ? login.stdout.trim() : '';
  return name ? `@${name}` : git(cwd, 'log', '-1', '--format=%an', sha);
}

/**
 * Which suites' reports, under `dir` as the red run uploaded them, name a
 * failed test; the guard runs a job only for those.
 */
export function triage(dir: string): Record<Suite, boolean> {
  const failed = (prefix: string) =>
    existsSync(dir) &&
    readdirSync(dir)
      .filter((name) => name.startsWith(prefix))
      .some((name) => xmlFiles(`${dir}/${name}`).some((file) => junitTargets(readFileSync(file, 'utf8')).length > 0));
  return { web: failed('main-tests-report-web'), cloud: failed('main-tests-report-cloud-storage') };
}

/** The triage step: writes `web` and `cloud` to GITHUB_OUTPUT. */
export function triageStep(): void {
  const suites = triage(process.env.MAIN_GUARD_REPORTS ?? '');
  appendFileSync(process.env.GITHUB_OUTPUT ?? '', `web=${suites.web}\ncloud=${suites.cloud}\n`);
}
