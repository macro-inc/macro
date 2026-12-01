/**
 * solveCaptcha around the solver run, with a stand-in run: what it answers
 * when the run ends without recording an attempt, and what whoever waits on
 * the running task is told around it.
 */
import { afterAll, afterEach, expect, test } from 'bun:test';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { passthrough } from '../../../agent/claude.ts';
import type { Shell } from '../../../context/shell.ts';
import { fixedClock, memoryDisk } from '../../../context/test/fakes.ts';
import { driverPorts } from '../../browser/driver.ts';
import { claim, created } from '../../jobs/digest.ts';
import { jobStore } from '../../jobs/store.ts';
import { solveCaptcha } from '../index.ts';
import { recaptchaTestKey, standInRunId, startFixture } from './fixture.ts';

const fixture = startFixture({
  solve: () => ({
    outcome: 'solved',
    token: 'unused',
    userAgent: null,
    taskId: 'task-1',
  }),
});
const directories: string[] = [];

afterEach(async () => {
  for (const directory of directories.splice(0))
    await rm(directory, { recursive: true, force: true });
});
afterAll(() => fixture.stop());

const foundRecaptcha = {
  targetId: 'tab-1',
  url: `${fixture.origin}/recaptcha`,
  pageUrl: `${fixture.origin}/recaptcha`,
  challenge: {
    kind: 'recaptchaV2',
    siteKey: recaptchaTestKey,
    invisible: false,
    enterprise: false,
  },
};

/**
 * Runs solveCaptcha while task j1, asked in channel dm1, is running: the tab
 * shows `page`, and the solver run is `during` and then a timed-out exit.
 * `posted` is each line said, with how many solver runs had started by then.
 */
const solveWith = async (
  during: (advisory: string) => Promise<void>,
  page: object = foundRecaptcha
) => {
  const directory = await mkdtemp(join(tmpdir(), 'captcha-run-'));
  directories.push(directory);
  const clock = fixedClock('2026-01-05T10:00:00Z');
  const jobs = jobStore({
    disk: memoryDisk(),
    join,
    directory: 'state/jobs',
    locks: 'run/jobs',
    lock: async () => ({ release: () => {} }),
  });
  await jobs.change('j1', () =>
    claim(
      created({
        id: 'j1',
        label: 'sign in to the shop',
        request: 'Sign in to the shop.',
        asker: { channelId: 'dm1' },
        now: clock.now(),
      }),
      'boot-1',
      clock.now()
    )
  );
  const runs = { started: 0 };
  const posted: { channelId: string; text: string; runsStarted: number }[] = [];
  const advisory = join(directory, 'screen-driver');
  const driving = driverPorts({
    advisory,
    lease: join(directory, 'run', 'solver-lease.json'),
    now: () => Date.now(),
  });
  const shell: Shell = {
    run: async () => {
      runs.started += 1;
      await during(advisory);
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
        withPage: <Value>() => Promise.resolve(page as Value),
        driving,
        fetch: (request) => fetch(request),
      },
      config: { me: 'agent-1@example.invalid' },
      shell,
      sandbox: [],
      join,
      relay: () =>
        Promise.resolve({ url: fixture.origin, token: 'relay-capability' }),
      macro: () => Promise.reject(new Error('no web app in this test')),
      trace: passthrough,
      jobs,
      clock,
      post: async ({ channelId }, text) => {
        posted.push({ channelId, text, runsStarted: runs.started });
        return { messageId: `m${posted.length}` };
      },
    },
    { reason: 'signing in to the shop' }
  );
  return { answer, driving, posted, runs };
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
  expect(
    fixture.seen
      .slice(before)
      .filter(({ path }) => path === `/brain/captcha/runs/${standInRunId}/end`)
      .length
  ).toBe(1);
  expect(await driving.driver()).toEqual({ kind: 'owner' });
});

test('a run that ends with no attempt while the agent drives is a solver failure', async () => {
  const { answer } = await solveWith(() => Promise.resolve());
  expect(answer).toEqual({
    outcome: 'solverFailed',
    exitCode: 124,
    next: "The solver could not clear this check. Stop working on this page and don't call solveCaptcha again for it. Tell your owner the website wants a human check that a person has to complete in your browser: they, or a team owner or admin if they can't, can Take over your screen (send them the screen link if there is one), complete it, then Hand back. Carry on once they hand it back.",
  });
});

test('whoever waits on the task hears the solve start before the solver runs, and how it went after', async () => {
  const host = new URL(fixture.origin).hostname;
  const { posted, runs } = await solveWith(() => Promise.resolve());
  expect(runs.started).toBe(1);
  expect(posted).toEqual([
    {
      channelId: 'dm1',
      text: `Working through a human check on ${host}; this takes a few minutes.`,
      runsStarted: 0,
    },
    {
      channelId: 'dm1',
      text: `Couldn't get past the human check on ${host} on my own; a person has to complete it.`,
      runsStarted: 1,
    },
  ]);
});

test('a tab with no human check says nothing and starts no solver run', async () => {
  const { answer, posted, runs } = await solveWith(() => Promise.resolve(), {
    outcome: 'noChallenge',
  });
  expect(answer).toEqual({
    outcome: 'noChallenge',
    next: 'No human check on this tab.',
  });
  expect(runs.started).toBe(0);
  expect(posted).toEqual([]);
});
