// Dry runs of the main guard in throwaway repositories: a fake test command
// over a real git history stands in for the suites.

import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { test } from 'node:test';

import {
  bisect,
  describe,
  fixViolations,
  flakePasses,
  git,
  guard,
  type Inputs,
  junitTargets,
  main,
  protectedPaths,
  revert,
  testCommand,
  triage,
} from './main_guard.ts';

/** A repository on `main` with `origin/main` pointing at its tip. */
function repo(): string {
  const dir = mkdtempSync(join(tmpdir(), 'main-guard-'));
  git(dir, 'init', '--quiet', '--initial-branch=main');
  git(dir, 'config', 'user.name', 'test');
  git(dir, 'config', 'user.email', 'test@example.com');
  git(dir, 'config', 'commit.gpgsign', 'false');
  return dir;
}

/** Commits `files` with `subject` and returns the sha. */
function commit(dir: string, subject: string, files: Record<string, string>): string {
  for (const [path, content] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    writeFileSync(join(dir, path), content);
  }
  git(dir, 'add', '--all');
  git(dir, 'commit', '--quiet', '-m', subject);
  return git(dir, 'rev-parse', 'HEAD');
}

/** Publishes the tip as `origin/main`, as the checkout in CI has it. */
function publish(dir: string): string {
  const tip = git(dir, 'rev-parse', 'HEAD');
  git(dir, 'update-ref', 'refs/remotes/origin/main', tip);
  return tip;
}

/** The "test": `value` must read `ok`. */
const CHECK = 'test "$(cat value)" = ok';

/**
 * A history: green, three unrelated commits, the culprit that breaks `value`,
 * and two more on top.
 */
function history(culpritFiles: Record<string, string> = {}) {
  const dir = repo();
  const green = commit(dir, 'feat: start (#1)', { value: 'ok', 'src/a.ts': 'a' });
  commit(dir, 'feat: one (#2)', { 'src/b.ts': 'b' });
  commit(dir, 'feat: two (#3)', { 'src/c.ts': 'c' });
  const culprit = commit(dir, 'feat: break it (#4)', { value: 'broken', ...culpritFiles });
  commit(dir, 'feat: three (#5)', { 'src/d.ts': 'd' });
  const red = commit(dir, 'feat: four (#6)', { 'src/e.ts': 'e' });
  publish(dir);
  return { dir, green, culprit, red };
}

function inputs(dir: string, green: string, red: string, extra: Partial<Inputs> = {}): Inputs {
  return {
    cwd: dir,
    suite: 'web',
    red,
    green,
    onto: git(dir, 'rev-parse', 'origin/main'),
    targets: [{ file: 'src/value.test.ts', test: 'reads ok' }],
    prepare: '',
    // Stands in for the suite.
    command: CHECK,
    agentMinutes: 1,
    task: () => 'fix it',
    ...extra,
  };
}

test('the failing tests come from the JUnit reports of both suites', () => {
  const vitest = `<testsuites><testsuite name="src/a.test.ts">
    <testcase classname="src/a.test.ts" name="a &gt; passes" time="0.1"/>
    <testcase classname="src/a.test.ts" name="a &gt; fails" time="0.1"><failure message="x"/></testcase>
  </testsuite></testsuites>`;
  const nextest = `<testsuite name="email_service::integration">
    <testcase name="threads::sorts" classname="email_service::integration"><failure type="test failure"/></testcase>
    <testcase name="threads::loads" classname="email_service::integration"><error/></testcase>
  </testsuite>`;
  assert.deepEqual(junitTargets(vitest), [{ file: 'src/a.test.ts', test: 'a > fails' }]);
  const targets = junitTargets(nextest);
  assert.equal(targets.length, 2);
  assert.equal(
    testCommand('cloud', targets),
    "cargo nextest run --all-features --no-tests=pass -p 'email_service' -E '(package(email_service) & test(=threads::sorts)) | (package(email_service) & test(=threads::loads))'",
  );
  assert.equal(
    testCommand('web', [...junitTargets(vitest), { file: "src/it's.test.ts", test: 'x' }]),
    `cd apps/web && bunx vitest run 'src/a.test.ts' 'src/it'\\''s.test.ts'`,
  );
});

test('a test that passes on either re-run is a flake, and nothing is reverted', () => {
  const { dir, green, red } = history();
  // Fails every other run, like a flaky test.
  const flaky = `n=$(cat ${dir}/.runs 2>/dev/null || echo 0); echo $((n + 1)) > ${dir}/.runs; [ $((n % 2)) = 1 ]`;
  assert.equal(flakePasses(dir, red, flaky), 1);
  const outcome = guard(inputs(dir, green, red, { command: flaky }));
  assert.equal(outcome.kind, 'flake');
  assert.equal(git(dir, 'branch', '--list', 'main-guard/*'), '');
});

test('bisect names exactly the commit that broke the tests', () => {
  const { dir, green, culprit, red } = history();
  assert.equal(flakePasses(dir, red, CHECK), 0);
  assert.deepEqual(bisect(dir, green, red, CHECK), { culprit });
  // The repository is left as it was found: no bisect in progress.
  assert.throws(() => git(dir, 'bisect', 'log'));
});

test('a failure that fails at the last green commit too names no culprit', () => {
  const { dir, green, red } = history();
  const outcome = guard(inputs(dir, green, red, { command: 'false' }));
  assert.equal(outcome.kind, 'inconclusive');
});

test('a culprit touching a migration is never reverted', () => {
  const { dir, green, culprit, red } = history({
    'crates/macro_db_client/migrations/20260101000000_add.sql': 'ALTER TABLE t ADD c int;',
  });
  assert.deepEqual(protectedPaths(dir, culprit), ['crates/macro_db_client/migrations/20260101000000_add.sql']);
  const outcome = guard(inputs(dir, green, red));
  assert.deepEqual(outcome, {
    kind: 'protected',
    culprit,
    paths: ['crates/macro_db_client/migrations/20260101000000_add.sql'],
  });
  assert.equal(git(dir, 'branch', '--list', 'main-guard/*'), '');
  const { message, title } = describe(outcome, {
    suite: 'web',
    red,
    green,
    runUrl: 'https://example.com/run',
    subject: 'feat: break it (#4)',
    targets: [],
  });
  assert.equal(title, undefined, 'no pull request');
  assert.match(message, /Not reverting: its author fixes forward/);
});

test('infrastructure and workflow changes are protected too', () => {
  const dir = repo();
  commit(dir, 'start', { a: '1' });
  const sha = commit(dir, 'infra', {
    'infra/stacks/x/index.ts': '1',
    '.github/workflows/x.yml': '1',
    'src/migrations.ts': 'not a migration',
  });
  assert.deepEqual(protectedPaths(dir, sha), ['.github/workflows/x.yml', 'infra/stacks/x/index.ts']);
});

test('the culprit is reverted cleanly on a branch off main, and the tests pass there', () => {
  const { dir, green, culprit, red } = history();
  const outcome = guard(inputs(dir, green, red));
  assert.deepEqual(outcome, { kind: 'revert', culprit, branch: `main-guard/revert-${culprit.slice(0, 10)}`, agent: undefined });
  git(dir, 'checkout', '--quiet', outcome.kind === 'revert' ? outcome.branch : '');
  assert.equal(readFileSync(join(dir, 'value'), 'utf8'), 'ok');
  assert.equal(git(dir, 'rev-parse', 'HEAD~1'), red, 'one commit on top of main');
  assert.match(git(dir, 'log', '-1', '--format=%s'), /^Revert "feat: break it \(#4\)"$/);
  // Everything after the culprit is kept.
  assert.equal(readFileSync(join(dir, 'src/e.ts'), 'utf8'), 'e');
  const { title, body } = describe(outcome, {
    suite: 'web',
    red,
    green,
    runUrl: 'https://example.com/run',
    subject: 'feat: break it (#4)',
    targets: [{ file: 'src/value.test.ts', test: 'reads ok' }],
  });
  assert.equal(title, 'revert: feat: break it (#4)');
  assert.match(body ?? '', /Reverts \w{10} \(#4\) cleanly/);
});

test('a revert that conflicts with later commits is abandoned', () => {
  const dir = repo();
  const green = commit(dir, 'start', { value: 'ok' });
  const culprit = commit(dir, 'break', { value: 'broken' });
  const red = commit(dir, 'build on it', { value: 'broken\nmore' });
  publish(dir);
  assert.equal(revert(dir, culprit, red, 'main-guard/revert-x'), false);
  assert.equal(git(dir, 'status', '--porcelain'), '', 'nothing left half-reverted');
  const outcome = guard(inputs(dir, green, red, { command: 'grep -qx ok value' }));
  assert.deepEqual(outcome, { kind: 'conflict', culprit });
});

test('an agent fix inside the rules replaces the revert', () => {
  const { dir, green, culprit, red } = history();
  const outcome = guard(inputs(dir, green, red, { agent: 'printf ok > value' }));
  assert.deepEqual(outcome, { kind: 'fix', culprit, branch: `main-guard/fix-${culprit.slice(0, 10)}` });
  assert.equal(readFileSync(join(dir, 'value'), 'utf8'), 'ok');
  assert.equal(git(dir, 'rev-parse', 'HEAD~1'), red);
});

test('an agent fix that edits a test, or another file, falls back to the revert', () => {
  for (const agent of [
    'mkdir -p tests && printf x > tests/value.test.ts && printf ok > value',
    'printf ok > value && printf x > src/a.ts',
    'printf ok > value && printf "it.skip(1)\\n" >> value',
    'true',
    'sleep 600',
  ]) {
    const { dir, green, culprit, red } = history();
    const minutes = agent === 'sleep 600' ? 0.02 : 1;
    const outcome = guard(inputs(dir, green, red, { agent, agentMinutes: minutes }));
    assert.equal(outcome.kind, 'revert', agent);
    assert.equal(outcome.kind === 'revert' && outcome.culprit, culprit);
    assert.ok(outcome.kind === 'revert' && outcome.agent, agent);
  }
});

test('the fix rules', () => {
  assert.deepEqual(fixViolations('+ok', ['src/a.ts'], ['src/a.ts']), []);
  assert.deepEqual(fixViolations('+ok', ['src/a.test.ts'], ['src/a.test.ts']), ['edits the test file src/a.test.ts']);
  assert.deepEqual(fixViolations('+ok', ['crates/x/src/test.rs'], ['crates/x/src/test.rs']), [
    'edits the test file crates/x/src/test.rs',
  ]);
  assert.deepEqual(fixViolations('+#[ignore = "flaky"]', ['src/lib.rs'], ['src/lib.rs']), ['skips or weakens a test']);
  assert.deepEqual(fixViolations('', [], []), ['the agent changed nothing']);
});

test('triage names the suites whose reports have a failed test', () => {
  const dir = mkdtempSync(join(tmpdir(), 'main-guard-reports-'));
  const failing = '<testcase classname="a" name="b"><failure/></testcase>';
  mkdirSync(join(dir, 'main-tests-report-web-1'));
  writeFileSync(join(dir, 'main-tests-report-web-1', 'vitest-junit.xml'), '<testcase classname="a" name="b"/>');
  mkdirSync(join(dir, 'main-tests-report-web-2'));
  writeFileSync(join(dir, 'main-tests-report-web-2', 'vitest-junit.xml'), failing);
  assert.deepEqual(triage(dir), { web: true, cloud: false });
  mkdirSync(join(dir, 'main-tests-report-cloud-storage'));
  writeFileSync(join(dir, 'main-tests-report-cloud-storage', 'junit.xml'), failing);
  assert.deepEqual(triage(dir), { web: true, cloud: true });
  assert.deepEqual(triage(join(dir, 'missing')), { web: false, cloud: false });
});

/** Runs the step in `dir` as the workflow does, writing to a new out dir. */
function runStep(dir: string, red: string, green: string, reports: string): string {
  const out = mkdtempSync(join(tmpdir(), 'main-guard-out-'));
  const saved = { ...process.env };
  const cwd = process.cwd();
  Object.assign(process.env, {
    MAIN_GUARD_SUITE: 'web',
    MAIN_GUARD_OUT: join(out, 'web'),
    MAIN_GUARD_REPORTS: reports,
    MAIN_GUARD_RED: red,
    MAIN_GUARD_GREEN: green,
    MAIN_GUARD_PREPARE: 'mkdir -p apps/web',
    MAIN_GUARD_RUN_URL: 'https://example.com/run',
    GITHUB_STEP_SUMMARY: join(out, 'summary'),
    GITHUB_REPOSITORY: 'owner/repo',
    PATH: `${out}:${process.env.PATH}`,
  });
  // No `gh` answers: the author falls back to the git name.
  writeFileSync(join(out, 'gh'), '#!/bin/sh\nexit 1\n', { mode: 0o755 });
  // The suite's runner, `bunx vitest run <files>` in apps/web, stands in for the tests.
  writeFileSync(join(out, 'bunx'), `#!/bin/sh\n[ "$*" = "vitest run src/value.test.ts" ] && ${CHECK.replace('value', '../../value')}\n`, {
    mode: 0o755,
  });
  try {
    process.chdir(dir);
    main();
  } finally {
    process.chdir(cwd);
    process.env = saved;
  }
  return out;
}

test('the step leaves a patch the report job applies to main, and opens one pull request', () => {
  const { dir, green, red } = history();
  const reports = mkdtempSync(join(tmpdir(), 'main-guard-reports-'));
  writeFileSync(
    join(reports, 'junit.xml'),
    '<testcase classname="src/value.test.ts" name="reads ok"><failure/></testcase>',
  );
  const out = runStep(dir, red, green, reports);
  const web = join(out, 'web');
  assert.equal(readFileSync(join(web, 'outcome'), 'utf8'), 'revert');
  assert.match(readFileSync(join(web, 'message.md'), 'utf8'), /Culprit `\w{10}` feat: break it \(#4\) by test\. Revert/);

  // The report job: a shallow clone of main, a fake `gh`, and the repo as origin.
  const remote = mkdtempSync(join(tmpdir(), 'main-guard-remote-'));
  git(remote, 'clone', '--quiet', '--bare', dir, '.');
  const clone = mkdtempSync(join(tmpdir(), 'main-guard-clone-'));
  git(clone, 'clone', '--quiet', '--depth=1', `file://${remote}`, '.');
  git(clone, 'config', 'user.name', 'test');
  git(clone, 'config', 'user.email', 'test@example.com');
  const bin = mkdtempSync(join(tmpdir(), 'main-guard-bin-'));
  writeFileSync(
    join(bin, 'gh'),
    `#!/bin/sh
echo "$*" >> ${bin}/calls
case "$1 $2" in
  "pr list") cat ${bin}/open 2>/dev/null || true ;;
  "pr create") echo https://example.com/pull/7 > ${bin}/open; cat ${bin}/open ;;
esac
`,
    { mode: 0o755 },
  );
  const report = (results: string) =>
    spawnSync('bash', ['-c', readFileSync(new URL('./main_guard_report.sh', import.meta.url), 'utf8')], {
      cwd: clone,
      encoding: 'utf8',
      env: {
        ...process.env,
        PATH: `${bin}:${process.env.PATH}`,
        GUARD: out,
        MESSAGE: join(bin, 'message'),
        RUN_URL: 'https://example.com/run',
        GH_TOKEN: 'token',
        RESULTS: results,
      },
    });
  const first = report('web=success cloud=skipped');
  assert.equal(first.status, 0, `${first.stdout}\n${first.stderr}`);
  assert.match(first.stdout, /Pull request: https:\/\/example.com\/pull\/7/);
  const branch = readFileSync(join(web, 'branch'), 'utf8');
  git(remote, 'rev-parse', `refs/heads/${branch}`);
  assert.equal(git(remote, 'show', `refs/heads/${branch}:value`), 'ok', 'the pushed branch reverts the culprit');
  assert.equal(git(remote, 'rev-parse', `refs/heads/${branch}~1`), red, 'on top of main');
  // A second run finds the open pull request and pushes nothing.
  const second = report('web=success cloud=failure');
  assert.equal(second.status, 0, `${second.stdout}\n${second.stderr}`);
  assert.match(second.stdout, /The cloud guard job did not finish \(failure\)/);
  const calls = readFileSync(join(bin, 'calls'), 'utf8');
  assert.equal(calls.match(/^pr create/gm)?.length, 1, calls);
  assert.match(calls, /^pr create --base main --head main-guard\/revert-\w{10} --title revert: feat: break it \(#4\) --body-file .* --label run-ci$/m);
  assert.doesNotMatch(calls, /--admin|merge/);
});

test('without a token the branch is not pushed, and the message says so', () => {
  const out = mkdtempSync(join(tmpdir(), 'main-guard-out-'));
  mkdirSync(join(out, 'web'));
  writeFileSync(join(out, 'web', 'message.md'), 'found it');
  writeFileSync(join(out, 'web', 'branch'), 'main-guard/revert-x');
  const run = spawnSync('bash', ['-c', readFileSync(new URL('./main_guard_report.sh', import.meta.url), 'utf8')], {
    encoding: 'utf8',
    env: { ...process.env, GUARD: out, MESSAGE: join(out, 'message'), RUN_URL: 'u', GH_TOKEN: '' },
  });
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /MAIN_GUARD_TOKEN is not set, so `main-guard\/revert-x` was not pushed/);
});

test('a commit the suite cannot be set up at is skipped, and setup edits never reach a branch', () => {
  const dir = repo();
  const green = commit(dir, 'feat: start (#1)', { value: 'ok', 'config.toml': 'a = 1\n' });
  commit(dir, 'feat: break the build (#2)', { 'build-broken': '1' });
  git(dir, 'rm', '--quiet', 'build-broken');
  git(dir, 'commit', '--quiet', '-m', 'fix: the build (#3)');
  commit(dir, 'feat: one (#4)', { 'src/x.ts': 'x' });
  const culprit = commit(dir, 'feat: break it (#5)', { value: 'broken' });
  const red = commit(dir, 'feat: two (#6)', { 'src/y.ts': 'y' });
  publish(dir);
  // A setup step that edits a tracked file, as setup-reqs-web edits bunfig.toml.
  writeFileSync(join(dir, 'config.toml'), 'a = 1\nedited = true\n');
  const outcome = guard(
    inputs(dir, green, red, {
      prepare: 'test ! -e build-broken\necho "edited = true" >> config.toml',
      command: `grep -q edited config.toml && ${CHECK}`,
    }),
  );
  assert.deepEqual(outcome, { kind: 'revert', culprit, branch: `main-guard/revert-${culprit.slice(0, 10)}`, agent: undefined });
  assert.equal(git(dir, 'status', '--porcelain'), '', 'the tree is left clean');
  assert.equal(git(dir, 'show', 'HEAD:config.toml'), 'a = 1', 'the setup edit is not in the revert');
});
