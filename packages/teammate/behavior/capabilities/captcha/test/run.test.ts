/**
 * solveCaptcha around the solver run, with a stand-in run: what it answers
 * when the run ends, and what it tells the harness the page did.
 */
import { afterAll, afterEach, expect, test } from 'bun:test';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { passthrough } from '../../../agent/claude.ts';
import type { Shell } from '../../../context/shell.ts';
import { driverPorts } from '../../browser/driver.ts';
import { solveCaptcha } from '../index.ts';
import { recaptchaTestKey, standInRunId, startFixture } from './fixture.ts';

const solve = () => ({
  outcome: 'solved',
  token: 'unused',
  userAgent: null,
  taskId: 'task-1',
});
const fixture = startFixture({ solve });
/** A harness that fails every end. */
const failingEnd = startFixture({
  solve,
  end: () => new Response('down', { status: 503 }),
});
const directories: string[] = [];

afterEach(async () => {
  for (const directory of directories.splice(0))
    await rm(directory, { recursive: true, force: true });
});
afterAll(() => {
  fixture.stop();
  failingEnd.stop();
});

/** The bodies solveCaptcha sent to end the stand-in run, since `before`. */
const endBodies = (before: number) =>
  fixture.seen
    .slice(before)
    .filter(({ path }) => path === `/brain/captcha/runs/${standInRunId}/end`)
    .map(({ body }) => body);

/**
 * Runs solveCaptcha on a found reCAPTCHA, the solver run being `during`
 * (given the screen advisory and the run's record file) and then a
 * timed-out exit.
 */
const solveWith = async (
  during: (advisory: string, record: string) => Promise<void>,
  harness = fixture
) => {
  const directory = await mkdtemp(join(tmpdir(), 'captcha-run-'));
  directories.push(directory);
  const advisory = join(directory, 'screen-driver');
  const driving = driverPorts({
    advisory,
    lease: join(directory, 'run', 'solver-lease.json'),
    now: () => Date.now(),
  });
  const shell: Shell = {
    run: async () => {
      await during(
        advisory,
        join(directory, 'runs', standInRunId, 'record.jsonl')
      );
      return { code: 124, stdout: '', stderr: '' };
    },
    start: () => {
      throw new Error('the solver run is never started in the background');
    },
    alive: () => false,
  };
  const answer = await solveCaptcha(
    {
      captcha: {
        config: {
          runs: join(directory, 'runs'),
          harnessIdFile: join(directory, 'harness-id'),
          server: join(import.meta.dir, '..', 'mcp.ts'),
          runLimitMs: 1_000,
        },
        browserEndpoint: 'http://127.0.0.1:1',
        screenDriver: advisory,
        withPage: <Value>() =>
          Promise.resolve({
            targetId: 'tab-1',
            url: `${harness.origin}/recaptcha`,
            pageUrl: `${harness.origin}/recaptcha`,
            challenge: {
              kind: 'recaptchaV2',
              siteKey: recaptchaTestKey,
              invisible: false,
              enterprise: false,
            },
          } as Value),
        driving,
        fetch: (request) => fetch(request),
      },
      config: { me: 'agent-1@example.invalid' },
      shell,
      sandbox: [],
      join,
      relay: () =>
        Promise.resolve({ url: harness.origin, token: 'relay-capability' }),
      macro: () => Promise.reject(new Error('no web app in this test')),
      trace: passthrough,
    },
    { reason: 'signing in to the shop' }
  );
  return { answer, driving };
};

test('a run the owner cut short by taking the screen answers ownerDriving', async () => {
  const before = fixture.seen.length;
  const { answer, driving } = await solveWith((advisory) =>
    writeFile(advisory, 'human')
  );
  expect(answer).toEqual({
    outcome: 'ownerDriving',
    next: 'Your owner is driving your screen. Do not reach it another way (desktop tools included) until they hand it back, then look before acting.',
  });
  expect(endBodies(before)).toEqual([
    { observed: { outcome: 'ownerDriving' } },
  ]);
  expect(await driving.driver()).toEqual({ kind: 'owner' });
});

test('a run that ends with no attempt while the agent drives is a solver failure', async () => {
  const before = fixture.seen.length;
  const { answer } = await solveWith(() => Promise.resolve());
  expect(endBodies(before)).toEqual([
    { observed: { outcome: 'solverFailed' } },
  ]);
  expect(answer).toEqual({
    outcome: 'solverFailed',
    exitCode: 124,
    next: "The solver could not clear this check. Stop working on this page and don't call solveCaptcha again for it. Tell your owner the website wants a human check that a person has to complete in your browser: they, or a team owner or admin if they can't, can Take over your screen (send them the screen link if there is one), complete it, then Hand back. Carry on once they hand it back.",
  });
});

test('ending the run tells the harness the best attempt the page showed', async () => {
  const before = fixture.seen.length;
  const { answer } = await solveWith((_, record) =>
    writeFile(
      record,
      `${JSON.stringify({ attempt: 1, outcome: { outcome: 'solved', evidence: 'navigated' } })}\n${JSON.stringify({ attempt: 2, outcome: { outcome: 'noChallenge' } })}\n`
    )
  );
  expect(answer).toEqual({
    outcome: 'solved',
    evidence: 'navigated',
    next: 'Cleared. Carry on with the page.',
  });
  expect(endBodies(before)).toEqual([
    { observed: { outcome: 'solved', evidence: 'navigated' } },
  ]);
});

test('an injected token the page never took is told as injected, and nothing else of the outcome', async () => {
  const before = fixture.seen.length;
  await solveWith((_, record) =>
    writeFile(
      record,
      `${JSON.stringify({ attempt: 1, outcome: { outcome: 'vendorError', kind: 'unavailable' } })}\n${JSON.stringify({ attempt: 2, outcome: { outcome: 'injected' } })}\n`
    )
  );
  expect(endBodies(before)).toEqual([{ observed: { outcome: 'injected' } }]);
});

test('a run the harness fails to end still answers what the page did', async () => {
  const { answer } = await solveWith(
    (_, record) =>
      writeFile(
        record,
        `${JSON.stringify({ attempt: 1, outcome: { outcome: 'injected' } })}\n`
      ),
    failingEnd
  );
  expect(answer.outcome).toBe('injected');
  expect(
    failingEnd.seen.filter(
      ({ path }) => path === `/brain/captcha/runs/${standInRunId}/end`
    ).length
  ).toBe(1);
});
