// Dry runs of the main guard in throwaway repositories: a fake test command
// over a real git history stands in for the suites.

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';

import {
  agentPatch,
  agentStep,
  bisect,
  describe,
  find,
  fixViolations,
  git,
  hasTests,
  PROTECTED,
  TEST_CODE,
  TEST_FILE,
  inputProblem,
  junitTargets,
  main,
  probe,
  probeCommand,
  propose,
  proposeStep,
  protectedPaths,
  rerun,
  suiteReports,
  type Target,
  testCommand,
  triage,
} from './main_guard.ts';

const temp = (name: string) => mkdtempSync(join(tmpdir(), `main-guard-${name}-`));

/** A repository on `main`. */
function repo(): string {
  const dir = temp('repo');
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
  git(dir, 'commit', '--quiet', '--allow-empty', '-m', subject);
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
const TARGETS: Target[] = [{ file: 'src/value.test.ts', test: 'reads ok' }];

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

function findIn(dir: string, green: string, red: string, run = CHECK, prepare = '') {
  return find({ cwd: dir, suite: 'web', red, green, targets: TARGETS, command: probeCommand('web', prepare, run) });
}

const context = (red: string, green: string, subject?: string) => ({
  suite: 'web' as const,
  red,
  green,
  runUrl: 'https://example.com/run',
  subject,
  targets: TARGETS,
});

test('the failing tests come from the reports the guard can reproduce', () => {
  const vitest = `<testsuites><testsuite name="src/a.test.ts">
    <testcase classname="src/a.test.ts" name="a &gt; passes" time="0.1"/>
    <testcase classname="src/a.test.ts" name="a &gt; fails" time="0.1"><failure message="x"/></testcase>
  </testsuite></testsuites>`;
  const nextest = `<testsuite name="email_service::integration">
    <testcase name="threads::sorts" classname="email_service::integration"><failure type="test failure"/></testcase>
    <testcase name="threads::loads" classname="email_service"><error/></testcase>
  </testsuite>`;
  assert.deepEqual(junitTargets(vitest), [{ file: 'src/a.test.ts', test: 'a > fails' }]);
  const targets = junitTargets(nextest);
  assert.equal(
    testCommand('cloud', targets),
    "cargo nextest run --all-features --no-tests=fail -p 'email_service' -E '(binary_id(=email_service::integration) & test(=threads::sorts)) | (binary_id(=email_service) & test(=threads::loads))'",
  );
  assert.equal(
    testCommand('web', [...junitTargets(vitest), { file: "src/it's.test.ts", test: 'x' }]),
    [
      'cd apps/web || exit 125',
      'report=$(mktemp) || exit 125',
      'status=0',
      `bunx vitest run --reporter=default --reporter=json --outputFile.json="$report" 'src/a.test.ts' 'src/it'\\''s.test.ts' || status=$?`,
      `[ "$status" = 0 ] || [ "$status" -gt 127 ] || grep -Eq '"numFailedTests": ?[1-9]' "$report" || status=125`,
      'exit "$status"',
    ].join('\n'),
  );
  // Vitest's exit 1 is a failure only when its report names a failed test.
  const runner = temp('vitest');
  mkdirSync(join(runner, 'apps/web'), { recursive: true });
  const fake = (failed: number) =>
    `#!/bin/sh\nfor a; do case "$a" in --outputFile.json=*) echo '{"numFailedTests":${failed}}' > "\${a#*=}" ;; esac; done\nexit 1\n`;
  for (const [failed, status] of [
    [1, 1],
    [0, 125],
  ]) {
    writeFileSync(join(runner, 'bunx'), fake(failed), { mode: 0o755 });
    const run = spawnSync('bash', ['-c', testCommand('web', junitTargets(vitest))], {
      cwd: runner,
      env: { ...process.env, PATH: `${runner}:${process.env.PATH}` },
      stdio: 'ignore',
    });
    assert.equal(run.status, status, `${failed} failed tests`);
  }
  // The Deno and OpenSearch runs need services the guard does not set up.
  const reports = temp('suite-reports');
  for (const name of ['nextest.xml', 'deno.xml', 'opensearch.xml']) {
    writeFileSync(join(reports, name), nextest);
  }
  assert.deepEqual(suiteReports(reports, 'cloud'), [join(reports, 'nextest.xml')]);
  assert.equal(suiteReports(reports, 'web').length, 3);
});

test('a probe starts from a clean tree, and maps setup, build and signal exits for bisect', () => {
  const dir = repo();
  commit(dir, 'start', { value: 'ok' });
  // A run that leaves files behind, and fails when one is there, passes every time.
  const leaves = '! test -e leftover && touch leftover && printf x >> value';
  assert.equal(probe(probeCommand('web', '', leaves), dir), 0);
  assert.equal(probe(probeCommand('web', '', leaves), dir), 0);
  assert.equal(readFileSync(join(dir, 'value'), 'utf8'), 'okx');
  assert.equal(probe(probeCommand('web', 'false', 'true'), dir), 125, 'setup fails: untestable');
  for (const status of [4, 96, 101, 102, 105]) {
    assert.equal(probe(probeCommand('cloud', '', `exit ${status}`), dir), 125, `nextest exit ${status}: untestable`);
  }
  assert.equal(probe(probeCommand('cloud', '', 'exit 100'), dir), 100, 'a test fails');
  assert.equal(probe(probeCommand('web', '', 'kill -9 $BASHPID'), dir), 125, 'killed: untestable, not a failure or an abort');
  assert.equal(probe(probeCommand('web', '', 'exit 1'), dir), 1, 'a test fails');
});

test('a test that passes on either re-run is a flake, and nothing is reverted', () => {
  const { dir, green, red } = history();
  const counter = join(temp('flaky'), 'runs');
  // Fails every other run, like a flaky test.
  const flaky = `n=$(cat ${counter} 2>/dev/null || echo 0); echo $((n + 1)) > ${counter}; [ $((n % 2)) = 1 ]`;
  assert.deepEqual(rerun(dir, red, probeCommand('web', '', flaky)), [1, 0]);
  assert.deepEqual(findIn(dir, green, red, flaky), { kind: 'flake', passes: 1 });
  assert.equal(git(dir, 'branch', '--list', 'main-guard/*'), '');
});

test('bisect names exactly the commit that broke the tests', () => {
  const { dir, green, culprit, red } = history();
  assert.deepEqual(bisect(dir, green, red, probeCommand('web', '', CHECK)), { culprit });
  // The repository is left as it was found: no bisect in progress.
  assert.throws(() => git(dir, 'bisect', 'log'));
  assert.deepEqual(findIn(dir, green, red), { kind: 'culprit', culprit });
});

test('bisect follows main: a merge that broke the tests is the culprit, not a commit inside it', () => {
  const dir = repo();
  const green = commit(dir, 'feat: start (#1)', { value: 'ok' });
  git(dir, 'checkout', '--quiet', '-b', 'topic');
  commit(dir, 'wip: break', { value: 'broken' });
  commit(dir, 'wip: more', { 'src/x.ts': 'x' });
  git(dir, 'checkout', '--quiet', 'main');
  commit(dir, 'feat: other (#2)', { 'src/y.ts': 'y' });
  git(dir, 'merge', '--quiet', '--no-ff', '-m', 'Merge topic (#3)', 'topic');
  const merge = git(dir, 'rev-parse', 'HEAD');
  const red = commit(dir, 'feat: after (#4)', { 'src/z.ts': 'z' });
  publish(dir);
  assert.deepEqual(findIn(dir, green, red), { kind: 'culprit', culprit: merge });
  const outcome = propose({ cwd: dir, culprit: merge, onto: red, command: probeCommand('web', '', CHECK) });
  assert.equal(outcome.kind, 'revert');
  assert.equal(git(dir, 'show', `${outcome.kind === 'revert' ? outcome.branch : ''}:value`), 'ok');
});

test('a last green commit off main\'s first-parent history names no culprit', () => {
  const dir = repo();
  commit(dir, 'feat: start (#1)', { value: 'ok' });
  git(dir, 'checkout', '--quiet', '-b', 'topic');
  const side = commit(dir, 'wip: side', { 'src/x.ts': 'x' });
  git(dir, 'checkout', '--quiet', 'main');
  commit(dir, 'feat: other (#2)', { value: 'broken' });
  git(dir, 'merge', '--quiet', '--no-ff', '-m', 'Merge topic (#3)', 'topic');
  const red = git(dir, 'rev-parse', 'HEAD');
  const outcome = bisect(dir, side, red, probeCommand('web', '', CHECK));
  assert.match('reason' in outcome ? outcome.reason : '', /is not an earlier commit of main/);
});

test('a failure that fails at the last green commit too names no culprit', () => {
  const { dir, green, red } = history();
  assert.equal(findIn(dir, green, red, 'false').kind, 'inconclusive');
  assert.equal(findIn(dir, green, red, CHECK, 'false').kind, 'inconclusive', 'cannot be set up at red');
});

test('a culprit touching a migration is never reverted', () => {
  const { dir, green, culprit, red } = history({
    'crates/macro_db_client/migrations/20260101000000_add.sql': 'ALTER TABLE t ADD c int;',
  });
  const paths = ['crates/macro_db_client/migrations/20260101000000_add.sql'];
  assert.deepEqual(findIn(dir, green, red), { kind: 'protected', culprit, paths });
  assert.equal(git(dir, 'branch', '--list', 'main-guard/*'), '');
  const { message, title } = describe({ kind: 'protected', culprit, paths }, context(red, green, 'feat: break it (#4)'));
  assert.equal(title, undefined, 'no pull request');
  assert.match(message, /Not reverting: its author fixes forward/);
});

test('infrastructure, workflows, Worker configs, renames and unusual names are protected too', () => {
  const dir = repo();
  commit(dir, 'start', { 'crates/x/migrations/1_a.sql': 'a', 'src/a.ts': 'a' });
  const sha = commit(dir, 'infra', {
    'infra/stacks/x/index.ts': '1',
    '.github/workflows/x.yml': '1',
    'services/w/wrangler.toml': '1',
    'services/v/wrangler.docker.jsonc': '1',
    'crates/y/migrations/2_é tab\t.sql': '1',
    'services/s/src/durable_object/surface_migration.rs': 'moves stored state',
    'src/Migrate.ts': 'named for a migration',
    'tooling/scripts/backfill-file-types.sh': 'rewrites stored rows',
    'src/a.ts': 'b',
  });
  assert.deepEqual(protectedPaths(dir, sha), [
    '.github/workflows/x.yml',
    'crates/y/migrations/2_é tab\t.sql',
    'infra/stacks/x/index.ts',
    'services/s/src/durable_object/surface_migration.rs',
    'services/v/wrangler.docker.jsonc',
    'services/w/wrangler.toml',
    'src/Migrate.ts',
    'tooling/scripts/backfill-file-types.sh',
  ]);
  // Moving a migration out of its directory changes the directory.
  git(dir, 'mv', 'crates/x/migrations/1_a.sql', 'src/1_a.sql');
  git(dir, 'commit', '--quiet', '-m', 'move');
  assert.deepEqual(protectedPaths(dir, git(dir, 'rev-parse', 'HEAD')), ['crates/x/migrations/1_a.sql']);
});

test('the culprit is reverted cleanly on a branch off main, and the tests pass there', () => {
  const { dir, green, culprit, red } = history();
  const outcome = propose({ cwd: dir, culprit, onto: red, command: probeCommand('web', '', CHECK) });
  const branch = `main-guard/revert-${culprit.slice(0, 10)}`;
  assert.deepEqual(outcome, { kind: 'revert', culprit, branch, agent: undefined });
  assert.equal(git(dir, 'show', `${branch}:value`), 'ok');
  assert.equal(git(dir, 'rev-parse', `${branch}~1`), red, 'one commit on top of main');
  assert.match(git(dir, 'log', '-1', '--format=%s', branch), /^Revert "feat: break it \(#4\)"$/);
  // Everything after the culprit is kept.
  assert.equal(git(dir, 'show', `${branch}:src/e.ts`), 'e');
  const { title, body } = describe(outcome, context(red, green, 'feat: break it (#4)'));
  assert.equal(title, 'revert: feat: break it (#4)');
  assert.match(body ?? '', /Reverts \w{10} \(#4\) cleanly/);
});

test('nothing is proposed when main is green again, or a revert would not make it green', () => {
  const { dir, culprit, red } = history();
  const command = probeCommand('web', '', CHECK);
  const fixed = commit(dir, 'fix: value (#7)', { value: 'ok' });
  publish(dir);
  assert.deepEqual(propose({ cwd: dir, culprit, onto: fixed, command }), { kind: 'recovered', culprit });
  // Another commit breaks the tests too: reverting the culprit is not enough.
  git(dir, 'checkout', '--quiet', '-B', 'main', red);
  const other = commit(dir, 'feat: break more (#8)', { 'src/a.ts': 'broken' });
  const both = probeCommand('web', '', `${CHECK} && test "$(cat src/a.ts)" = a`);
  const outcome = propose({ cwd: dir, culprit, onto: other, command: both });
  assert.equal(outcome.kind, 'unresolved');
  assert.equal(git(dir, 'branch', '--list', 'main-guard/*'), '', 'no branch left');
});

test('a revert that conflicts with later commits is abandoned', () => {
  const dir = repo();
  commit(dir, 'start', { value: 'ok' });
  const culprit = commit(dir, 'break', { value: 'broken' });
  const red = commit(dir, 'build on it', { value: 'broken\nmore' });
  publish(dir);
  const outcome = propose({ cwd: dir, culprit, onto: red, command: probeCommand('web', '', 'grep -qx ok value') });
  assert.deepEqual(outcome, { kind: 'conflict', culprit });
  assert.equal(git(dir, 'status', '--porcelain'), '', 'nothing left half-reverted');
  assert.equal(git(dir, 'branch', '--list', 'main-guard/*'), '');
});

test('an agent fix inside the rules replaces the revert, as exactly the tree it tested', () => {
  const { dir, culprit, red } = history();
  const fix = agentPatch(dir, 'printf ok > value', 1, red, 'fix it');
  assert.ok('patch' in fix);
  const outcome = propose({ cwd: dir, culprit, onto: red, command: probeCommand('web', '', CHECK), agent: fix });
  const branch = `main-guard/fix-${culprit.slice(0, 10)}`;
  assert.deepEqual(outcome, { kind: 'fix', culprit, branch });
  assert.equal(git(dir, 'show', `${branch}:value`), 'ok');
  assert.equal(git(dir, 'rev-parse', `${branch}~1`), red);
  assert.equal(git(dir, 'diff', '--name-only', red, branch), 'value');
});

test('an agent fix that breaks a rule, or does not fix the tests, falls back to the revert', () => {
  for (const [agent, why] of [
    ['mkdir -p tests && printf x > tests/value.test.ts && printf ok > value', /edits the test file tests\/value.test.ts/],
    ['printf ok > value && printf x > src/a.ts', /edits src\/a.ts, which the culprit did not change/],
    ['printf "ok" > value && printf "it.skip(1)\\n" >> value', /skips or weakens a test/],
    ['printf broken2 > value', /still fail/],
    ['true', /the agent changed nothing/],
    ['sleep 600', /ran out of its/],
  ] as const) {
    const { dir, culprit, red } = history();
    const fix = agentPatch(dir, agent, agent === 'sleep 600' ? 0.02 : 1, red, 'fix it');
    const outcome = propose({ cwd: dir, culprit, onto: red, command: probeCommand('web', '', CHECK), agent: fix });
    assert.equal(outcome.kind, 'revert', agent);
    assert.match((outcome.kind === 'revert' && outcome.agent) || '', why, agent);
  }
});

test('the fix rules', () => {
  assert.deepEqual(fixViolations('+ok', ['src/a.ts'], ['src/a.ts']), []);
  assert.deepEqual(fixViolations('+ok', ['src/a.test.ts'], ['src/a.test.ts']), ['edits the test file src/a.test.ts']);
  assert.deepEqual(fixViolations('+ok', ['crates/x/src/test.rs'], ['crates/x/src/test.rs']), [
    'edits the test file crates/x/src/test.rs',
  ]);
  assert.deepEqual(fixViolations('+ok', ['apps/web/vitest.config.ts'], ['apps/web/vitest.config.ts']), [
    'edits the test file apps/web/vitest.config.ts',
  ]);
  assert.deepEqual(fixViolations('+#[ignore = "flaky"]', ['src/lib.rs'], ['src/lib.rs']), ['skips or weakens a test']);
  assert.deepEqual(fixViolations('-    assert_eq!(a, b);', ['src/lib.rs'], ['src/lib.rs']), ['removes an assertion']);
  assert.deepEqual(fixViolations('-  expect(a).toBe(b);', ['src/a.ts'], ['src/a.ts']), ['removes an assertion']);
  assert.deepEqual(fixViolations('--- a/src/a.ts', ['src/a.ts'], ['src/a.ts']), [], 'a diff header is no assertion');
  assert.deepEqual(fixViolations('', [], []), ['the agent changed nothing']);
  for (const file of ['apps/web/src/setup-tests.ts', 'src/__mocks__/a.ts', 'src/a_test.rs', 'e2e/Fixtures.ts', 'crates/a/src/testing/postgres.rs', 'crates/a/src/testing.rs', 'packages/b/test-utils/render.ts']) {
    assert.deepEqual(fixViolations('+ok', [file], [file]), [`edits the test file ${file}`], file);
  }
  for (const file of ['src/latest.ts', 'src/attestation.rs', 'src/contest.ts']) {
    assert.deepEqual(fixViolations('+ok', [file], [file]), [], file);
  }
  // A changed expected value weakens a test without touching its assertion.
  assert.deepEqual(fixViolations('+ok', ['src/lib.rs'], ['src/lib.rs'], ['src/lib.rs']), [
    'edits src/lib.rs, which has tests in it',
  ]);
  assert.ok(hasTests('fn a() {}\n#[cfg(test)]\nmod tests {}'));
  assert.ok(hasTests('#[tokio::test]\nasync fn b() {}'));
  assert.ok(hasTests("it('reads ok', () => {})"));
  assert.ok(hasTests("describe.each([1])('x', () => {})"));
  assert.ok(!hasTests('export const tested = submit(form);'));
  assert.ok(!hasTests('if (/^a/.test(name)) {}'), 'a regular expression test is no test');
});

test("the report job's hand-copied patterns agree with the engine's", () => {
  const script = readFileSync(new URL('./main_guard_report.sh', import.meta.url), 'utf8');
  const pattern = (name: string) => script.match(new RegExp(`^${name}='(.*)'$`, 'm'))?.[1] ?? '';
  // Which of `lines` grep selects with `flags` and the report's pattern `name`.
  const grep = (name: string, flags: string, lines: string[]) => {
    const run = spawnSync('grep', [flags, '-e', pattern(name)], { input: `${lines.join('\n')}\n`, encoding: 'utf8' });
    assert.ok(run.status === 0 || run.status === 1, run.stderr);
    return run.stdout.split('\n').filter(Boolean);
  };
  const paths = [
    'db/migrations/1.sql', 'src/surface_migration.rs', 'src/Migrate.ts', 'tooling/scripts/backfill-file-types.sh',
    'infra/stack.ts', '.github/workflows/a.yml', '.github/services-config.json', 'svc/wrangler.toml', 'svc/wrangler.dev.jsonc',
    'apps/web/src/setup-tests.ts', 'src/__mocks__/a.ts', 'src/a_test.rs', 'e2e/Fixtures.ts', 'crates/a/src/testing/postgres.rs',
    'crates/a/src/testing.rs', 'packages/b/test-utils/render.ts', 'apps/web/vitest.config.ts', '.config/nextest.toml',
    'src/a.test.tsx', 'src/tests/a.rs', 'src/latest.ts', 'src/attestation.rs', 'src/contest.ts', 'apps/x.ts', 'README.md',
  ];
  assert.deepEqual(grep('protected_paths', '-E', paths), paths.filter((p) => PROTECTED.some((r) => r.test(p))));
  assert.deepEqual(grep('test_paths', '-iE', paths), paths.filter((p) => TEST_FILE.test(p)));
  const code = [
    '#[test]', '#[tokio::test]', '#[cfg(test)]', "it('reads', () => {})", 'describe.each([1])(', '  test (', 'bench(',
    'if (/^a/.test(name)) {}', 'export const tested = submit(form);', 'fn it_works() {}',
  ];
  assert.deepEqual(grep('test_code', '-E', code), code.filter((line) => TEST_CODE.test(line)));
});

test('triage names the suites whose reproducible reports have a failed test', () => {
  const dir = temp('reports');
  const failing = '<testcase classname="a" name="b"><failure/></testcase>';
  mkdirSync(join(dir, 'main-tests-report-web-1'));
  writeFileSync(join(dir, 'main-tests-report-web-1', 'vitest-junit.xml'), '<testcase classname="a" name="b"/>');
  mkdirSync(join(dir, 'main-tests-report-web-2'));
  writeFileSync(join(dir, 'main-tests-report-web-2', 'vitest-junit.xml'), failing);
  assert.deepEqual(triage(dir), { web: true, cloud: false });
  mkdirSync(join(dir, 'main-tests-report-cloud-storage'));
  writeFileSync(join(dir, 'main-tests-report-cloud-storage', 'deno.xml'), failing);
  assert.deepEqual(triage(dir), { web: true, cloud: false }, 'a Deno failure is not bisected');
  writeFileSync(join(dir, 'main-tests-report-cloud-storage', 'nextest.xml'), failing);
  assert.deepEqual(triage(dir), { web: true, cloud: true });
  assert.deepEqual(triage(join(dir, 'missing')), { web: false, cloud: false });
});

test('the guard runs only for a Main Tests run on main that failed at the red commit', () => {
  const red = 'a'.repeat(40);
  const inputs = { ref: 'refs/heads/main', red, green: 'b'.repeat(40), runId: '42' };
  const run = { head_sha: red, path: '.github/workflows/main_tests.yml', head_branch: 'main', conclusion: null };
  assert.equal(inputProblem(inputs, run), null, 'still finishing: its last job started the guard');
  assert.equal(inputProblem(inputs, { ...run, conclusion: 'failure' }), null);
  assert.match(inputProblem({ ...inputs, red: 'main' }, run) ?? '', /full commit shas/);
  assert.match(inputProblem({ ...inputs, ref: 'refs/heads/Main' }, run) ?? '', /of refs\/heads\/Main, not main/);
  assert.match(inputProblem({ ...inputs, runId: '1; true' }, run) ?? '', /run id/);
  assert.match(inputProblem(inputs, null) ?? '', /not found/);
  assert.match(inputProblem(inputs, { ...run, path: '.github/workflows/deploy.yml' }) ?? '', /not a Main Tests run/);
  assert.match(inputProblem(inputs, { ...run, head_branch: 'topic' }) ?? '', /not a Main Tests run/);
  assert.match(inputProblem(inputs, { ...run, head_sha: 'c'.repeat(40) }) ?? '', /tested c{10}/);
  assert.match(inputProblem(inputs, { ...run, conclusion: 'success' }) ?? '', /did not fail/);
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
  const prepare = 'test ! -e build-broken\necho "edited = true" >> config.toml';
  const run = `grep -q edited config.toml && ${CHECK}`;
  assert.deepEqual(findIn(dir, green, red, run, prepare), { kind: 'culprit', culprit });
  const outcome = propose({ cwd: dir, culprit, onto: red, command: probeCommand('web', prepare, run) });
  const branch = `main-guard/revert-${culprit.slice(0, 10)}`;
  assert.deepEqual(outcome, { kind: 'revert', culprit, branch, agent: undefined });
  assert.equal(git(dir, 'show', `${branch}:config.toml`), 'a = 1', 'the setup edit is not in the revert');
});

/** Runs `step` in `dir` as the workflow does, with `vars` set; returns what it wrote to GITHUB_OUTPUT. */
function runStep(dir: string, step: () => void, vars: Record<string, string>): string {
  const saved = { ...process.env };
  const cwd = process.cwd();
  const scratch = temp('step');
  Object.assign(process.env, {
    MAIN_GUARD_SUITE: 'web',
    MAIN_GUARD_PREPARE: 'mkdir -p apps/web',
    MAIN_GUARD_RUN_URL: 'https://example.com/run',
    GITHUB_STEP_SUMMARY: join(scratch, 'summary'),
    GITHUB_OUTPUT: join(scratch, 'output'),
    GITHUB_REPOSITORY: 'owner/repo',
    PATH: `${scratch}:${process.env.PATH}`,
    ...vars,
  });
  // The suite's runner, `bunx vitest run <files>` in apps/web, stands in for the tests.
  writeFileSync(
    join(scratch, 'bunx'),
    [
      '#!/bin/sh',
      'for a; do case "$a" in --outputFile.json=*) report=${a#*=} ;; esac; done',
      'case "$*" in "vitest run "*" src/value.test.ts") ;; *) exit 2 ;; esac',
      'test "$(cat ../../value)" = ok && { echo \'{"numFailedTests":0}\' > "$report"; exit 0; }',
      'echo \'{"numFailedTests":1}\' > "$report"; exit 1',
      '',
    ].join('\n'),
    { mode: 0o755 },
  );
  try {
    process.chdir(dir);
    step();
  } finally {
    process.chdir(cwd);
    process.env = saved;
  }
  return existsSync(join(scratch, 'output')) ? readFileSync(join(scratch, 'output'), 'utf8') : '';
}

/** The run's last green and red commits, per guard directory, as the report job's inputs. */
const ranges = new Map<string, { green: string; red: string }>();

/** The guard jobs' results when the web suite's jobs all succeeded. */
const SUCCESS = 'find-web=success propose-web=success';

/** A fake `gh` that records its calls in `<bin>/calls` and keeps pull requests and comments in files. */
function fakeGh(associated = '4'): string {
  const bin = temp('bin');
  writeFileSync(
    join(bin, 'gh'),
    `#!/bin/sh
echo "$*" >> ${bin}/calls
case "$1 $2" in
  "pr list") cat ${bin}/open 2>/dev/null || true ;;
  "pr create") echo "https://example.com/pull/7 $(git rev-parse HEAD)" > ${bin}/open; echo https://example.com/pull/7 ;;
  "pr comment") cat >> ${bin}/comments ;;
  "pr view") cut -d' ' -f2 ${bin}/open ;;
  "api repos/owner/repo/issues/7/labels") if [ "$3" = -f ]; then echo run-ci > ${bin}/labels; else cat ${bin}/labels 2>/dev/null || true; fi ;;
  "api -X") rm -f ${bin}/labels; exit 1 ;; # PR CI took the label off first: 404
  "api --paginate") case "$3" in */labels) cat ${bin}/labels 2>/dev/null || true ;; *) cat ${bin}/comments 2>/dev/null || true ;; esac ;;
  "api repos/owner/repo/commits/"*) echo ${associated} ;;
esac
`,
    { mode: 0o755 },
  );
  return bin;
}

/** Runs the report script over `guard` in a clone of `remote`'s `main`. */
function report(remote: string, guard: string, bin: string, token = 'token', results = SUCCESS, gitRef = 'refs/heads/main') {
  const clone = temp('clone');
  git(clone, 'clone', '--quiet', '--single-branch', '--branch', 'main', `file://${remote}`, '.');
  return spawnSync('bash', ['-c', readFileSync(new URL('./main_guard_report.sh', import.meta.url), 'utf8')], {
    cwd: clone,
    encoding: 'utf8',
    env: {
      ...process.env,
      PATH: `${bin}:${process.env.PATH}`,
      GUARD: guard,
      MESSAGE: join(bin, 'message'),
      RUN_URL: 'https://example.com/run',
      GITHUB_REPOSITORY: 'owner/repo',
      GITHUB_REF: gitRef,
      MAIN_GUARD_GREEN: ranges.get(guard)?.green ?? '0'.repeat(40),
      MAIN_GUARD_RED: ranges.get(guard)?.red ?? '0'.repeat(40),
      GH_TOKEN: token,
      RESULTS: results,
      GIT_COMMITTER_NAME: 'test',
      GIT_COMMITTER_EMAIL: 'test@example.com',
    },
  });
}

/** The find, agent and propose steps over a history, as the workflow's jobs run them. */
function runJobs(agent?: string) {
  const { dir, green, culprit, red } = history();
  const reports = temp('reports');
  writeFileSync(
    join(reports, 'junit.xml'),
    '<testcase classname="src/value.test.ts" name="reads ok"><failure/></testcase>',
  );
  const guard = temp('guard');
  ranges.set(guard, { green, red });
  const found = join(guard, 'main-guard-found-web');
  const agentOut = join(guard, 'main-guard-patch-web');
  const out = join(guard, 'main-guard-web');
  const common = { MAIN_GUARD_RED: red, MAIN_GUARD_GREEN: green };
  const output = runStep(dir, main, { ...common, MAIN_GUARD_REPORTS: reports, MAIN_GUARD_OUT: found });
  assert.equal(output, `culprit=${culprit}\n`);
  assert.equal(readFileSync(join(found, 'outcome'), 'utf8'), 'culprit');
  if (agent) {
    runStep(dir, agentStep, { MAIN_GUARD_FOUND: found, MAIN_GUARD_OUT: agentOut, MAIN_GUARD_AGENT: agent });
  }
  runStep(dir, proposeStep, { ...common, MAIN_GUARD_FOUND: found, MAIN_GUARD_AGENT_OUT: agentOut, MAIN_GUARD_OUT: out });
  const remote = temp('remote');
  // The remote has `main` only, as GitHub does before the report job pushes.
  git(remote, 'clone', '--quiet', '--bare', '--single-branch', '--branch', 'main', dir, '.');
  return { culprit, red, guard, remote, out };
}

test('the jobs leave a commit the report job pushes onto main, with one pull request and one comment', () => {
  const { culprit, red, guard, remote, out } = runJobs();
  assert.equal(readFileSync(join(out, 'outcome'), 'utf8'), 'revert');
  assert.equal(readFileSync(join(out, 'pr'), 'utf8'), '4');
  assert.match(readFileSync(join(out, 'message.md'), 'utf8'), /Culprit `\w{10}` feat: break it \(#4\) by test\. Revert/);
  const bin = fakeGh();
  const first = report(remote, guard, bin);
  assert.equal(first.status, 0, `${first.stdout}\n${first.stderr}`);
  assert.match(first.stdout, /Pull request: https:\/\/example.com\/pull\/7/, first.stderr);
  const branch = readFileSync(join(out, 'branch'), 'utf8');
  assert.equal(git(remote, 'show', `refs/heads/${branch}:value`), 'ok', 'the pushed branch reverts the culprit');
  assert.equal(git(remote, 'rev-parse', `refs/heads/${branch}~1`), red, 'on top of main');
  // A second run finds the open pull request, pushes nothing and comments nothing new.
  const second = report(remote, guard, bin, 'token', `${SUCCESS} find-cloud=failure`);
  assert.equal(second.status, 0, `${second.stdout}\n${second.stderr}`);
  assert.match(second.stdout, /The find-cloud guard job did not finish \(failure\)/);
  const calls = readFileSync(join(bin, 'calls'), 'utf8');
  assert.ok(calls.indexOf('auth setup-git') < calls.indexOf('pr list'), 'git is authenticated before it fetches');
  assert.equal(calls.match(/^pr create/gm)?.length, 1, calls);
  assert.match(
    calls,
    /^pr create --base main --head main-guard\/revert-\w{10} --title revert: feat: break it \(#4\) --body-file \S+$/m,
  );
  // The first run labels it; the re-run takes the label off (PR CI beat it to it) and adds it again.
  assert.equal(calls.match(/^api repos\/owner\/repo\/issues\/7\/labels -f labels\[\]=run-ci$/gm)?.length, 2, calls);
  assert.equal(calls.match(/^api -X DELETE repos\/owner\/repo\/issues\/7\/labels\/run-ci$/gm)?.length, 1, calls);
  assert.equal(calls.match(/^pr comment 4 --body-file -$/gm)?.length, 1, calls);
  assert.match(
    readFileSync(join(bin, 'comments'), 'utf8'),
    new RegExp(`Pull request: https://example.com/pull/7\\n\\n<!-- main-guard ${culprit} -->`),
  );
  assert.doesNotMatch(calls, /--admin|pr merge|--force/);
});

test('an agent fix goes through the same jobs and report', () => {
  const { red, guard, remote, out } = runJobs('printf ok > value');
  assert.equal(readFileSync(join(out, 'outcome'), 'utf8'), 'fix');
  const run = report(remote, guard, fakeGh());
  assert.equal(run.status, 0, `${run.stdout}\n${run.stderr}`);
  const branch = readFileSync(join(out, 'branch'), 'utf8');
  assert.match(branch, /^main-guard\/fix-/);
  assert.equal(git(remote, 'rev-parse', `refs/heads/${branch}~1`), red);
});

/** A patch of one commit on `remote`'s `main` that writes `files`, in place of the guard's. */
function forgedPatch(out: string, remote: string, files: Record<string, string>): void {
  const work = temp('tamper');
  git(work, 'clone', '--quiet', remote, '.');
  git(work, 'config', 'user.name', 'test');
  git(work, 'config', 'user.email', 'test@example.com');
  commit(work, 'sneak', files);
  writeFileSync(join(out, 'change.patch'), `${git(work, 'format-patch', '-1', '--stdout')}\n`);
}

test('the report pushes nothing it cannot trust', () => {
  const asFix = (out: string) => {
    writeFileSync(join(out, 'branch'), readFileSync(join(out, 'branch'), 'utf8').replace('revert-', 'fix-'));
    writeFileSync(join(out, 'outcome'), 'fix');
  };
  const cases: [string, (out: string, remote: string) => void, RegExp, string?][] = [
    ['a branch name it did not make', (out) => writeFileSync(join(out, 'branch'), 'main'), /not a guard branch/],
    ['a base that is not on main', (out) => writeFileSync(join(out, 'onto'), 'a'.repeat(40)), /is not a commit of main/],
    [
      'a culprit the branch is not named for',
      (out) => writeFileSync(join(out, 'culprit'), 'b'.repeat(40)),
      /not the culprit's revert branch/,
    ],
    [
      'a commit that touches a migration',
      (out, remote) => forgedPatch(out, remote, { 'db/migrations/1.sql': 'DROP TABLE t;' }),
      /no revert can undo/,
    ],
    [
      'a revert that is not the culprit\'s',
      (out, remote) => forgedPatch(out, remote, { value: 'ok', 'src/a.ts': 'changed too' }),
      /is not the culprit's revert/,
    ],
    [
      'a fix to a file the culprit did not change',
      (out, remote) => {
        asFix(out);
        forgedPatch(out, remote, { 'src/a.ts': 'changed' });
      },
      /changes a file the culprit did not/,
    ],
    [
      'a fix to a test',
      (out, remote) => {
        asFix(out);
        forgedPatch(out, remote, { 'src/value.test.ts': 'expect nothing' });
      },
      /the fix changes a test/,
    ],
    [
      'a culprit outside the red range',
      (out, remote) => {
        const first = git(remote, 'rev-list', '--max-parents=0', 'main');
        writeFileSync(join(out, 'culprit'), first);
        writeFileSync(join(out, 'branch'), `main-guard/revert-${first.slice(0, 10)}`);
      },
      /is not a commit of main after/,
    ],
    [
      'a fix to a file with tests in it',
      (out, remote) => {
        asFix(out);
        forgedPatch(out, remote, { value: "ok\nit('reads ok', () => {})" });
      },
      /which has tests in it/,
    ],
    [
      'a path with a newline in its name',
      (out, remote) => {
        asFix(out);
        forgedPatch(out, remote, { 'value\napps/other.ts': 'x' });
      },
      /unusual character in its name/,
    ],
    [
      'a commit that touches infra among other files',
      (out, remote) => forgedPatch(out, remote, { 'apps/x.ts': 'x', 'infra/stack.ts': 'y' }),
      /no revert can undo/,
    ],
    ['a proposal from a job that failed', () => {}, /^$/, 'find-web=success propose-web=failure'],
  ];
  for (const [name, tamper, why, results] of cases) {
    const { guard, remote, out } = runJobs();
    tamper(out, remote);
    const bin = fakeGh();
    const run = report(remote, guard, bin, 'token', results);
    if (results) {
      // Only what the find job found is reported; nothing is published.
      assert.equal(run.status, 0, `${name}: ${run.stderr}`);
      assert.match(run.stdout, /The propose-web guard job did not finish \(failure\)/, name);
    } else {
      assert.equal(run.status, 1, `${name}: ${run.stderr}`);
      assert.match(run.stderr, why, name);
      assert.match(run.stdout, /Could not open the web suite's pull request/, name);
    }
    assert.doesNotMatch(readFileSync(join(bin, 'calls'), 'utf8'), /^pr (create|edit)/m, name);
    assert.equal(git(remote, 'branch', '--list', 'main-guard/*'), '', name);
  }
});

test('a proposal that names no branch, or a branch for no proposal, publishes nothing', () => {
  // A fix or revert without its branch is unreadable, and fails the job.
  const missing = runJobs();
  rmSync(join(missing.out, 'branch'));
  const bin = fakeGh();
  const run = report(missing.remote, missing.guard, bin);
  assert.equal(run.status, 1, run.stderr);
  assert.match(run.stdout, /The web suite's proposal could not be read/);
  // An outcome propose never writes is unreadable too.
  const unknown = runJobs();
  writeFileSync(join(unknown.out, 'outcome'), 'revertt');
  const third = report(unknown.remote, unknown.guard, fakeGh());
  assert.equal(third.status, 1, third.stderr);
  assert.match(third.stdout, /The web suite's proposal could not be read/);
  // Any other outcome publishes nothing, whatever branch files it carries.
  const recovered = runJobs();
  writeFileSync(join(recovered.out, 'outcome'), 'recovered');
  const quiet = fakeGh();
  const second = report(recovered.remote, recovered.guard, quiet);
  assert.equal(second.status, 0, second.stderr);
  assert.doesNotMatch(readFileSync(join(quiet, 'calls'), 'utf8'), /^pr (create|comment)|labels/m);
  assert.equal(git(recovered.remote, 'branch', '--list', 'main-guard/*'), '');
});

test('a proposal its job succeeded on but that cannot be read fails the job', () => {
  const { guard, remote, out } = runJobs();
  rmSync(out, { recursive: true });
  const bin = fakeGh();
  const run = report(remote, guard, bin);
  assert.equal(run.status, 1, run.stderr);
  assert.match(run.stdout, /The web suite's proposal could not be read: re-run the report job/);
  assert.doesNotMatch(readFileSync(join(bin, 'calls'), 'utf8'), /^pr create/m);
});

test('a culprit whose subject names no pull request is told on the one GitHub associates with it', () => {
  const { guard, out, remote } = runJobs();
  const found = join(guard, 'main-guard-found-web');
  writeFileSync(join(found, 'pr'), '');
  writeFileSync(join(found, 'outcome'), 'unresolved');
  const bin = fakeGh('9');
  const run = report(remote, guard, bin, 'token', 'find-web=success propose-web=skipped');
  assert.equal(run.status, 0, run.stderr);
  const calls = readFileSync(join(bin, 'calls'), 'utf8');
  assert.match(calls, new RegExp(`^api repos/owner/repo/commits/${readFileSync(join(out, 'culprit'), 'utf8')}/pulls`, 'm'));
  assert.match(calls, /^pr comment 9 --body-file -$/m);
});

test('a run of any branch but main itself publishes nothing', () => {
  const { guard, remote } = runJobs();
  const bin = fakeGh();
  const run = report(remote, guard, bin, 'token', SUCCESS, 'refs/heads/Main');
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /This run is of refs\/heads\/Main, not main, so it publishes nothing/);
  assert.equal(existsSync(join(bin, 'calls')), false);
  assert.equal(git(remote, 'branch', '--list', 'main-guard/*'), '');
});

test('without a token nothing is pushed, and the message says so', () => {
  const { guard, remote, out } = runJobs();
  const bin = fakeGh();
  const run = report(remote, guard, bin, '');
  assert.equal(run.status, 0, run.stderr);
  const branch = readFileSync(join(out, 'branch'), 'utf8');
  assert.ok(run.stdout.includes(`MAIN_GUARD_TOKEN is not set, so \`${branch}\` was not pushed`), run.stdout);
  assert.equal(existsSync(join(bin, 'calls')), false);
});

test('a protected culprit is told on its pull request, and nothing is pushed', () => {
  const work = repo();
  const green = commit(work, 'start', { a: '1' });
  const culprit = commit(work, 'feat: migrate (#12)', { 'db/migrations/1.sql': 'ALTER TABLE t ADD c int;' });
  const remote = temp('remote');
  git(remote, 'clone', '--quiet', '--bare', work, '.');
  const guard = temp('guard');
  ranges.set(guard, { green, red: culprit });
  const found = join(guard, 'main-guard-found-cloud');
  mkdirSync(found);
  writeFileSync(join(found, 'outcome'), 'protected');
  writeFileSync(join(found, 'message.md'), 'Not reverting: its author fixes forward.');
  writeFileSync(join(found, 'culprit'), culprit);
  // An artifact's pull request number is not trusted: GitHub's association is.
  writeFileSync(join(found, 'pr'), '99');
  const bin = fakeGh('12');
  const run = report(remote, guard, bin, 'token', 'find-cloud=success propose-cloud=skipped');
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /Not reverting/);
  const calls = readFileSync(join(bin, 'calls'), 'utf8');
  assert.match(calls, /^pr comment 12 --body-file -$/m);
  assert.doesNotMatch(calls, /^pr (create|list)|^pr comment 99/m);
});
