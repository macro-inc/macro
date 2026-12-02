/**
 * solveCaptcha around the solver run, with a stand-in run: what it answers
 * when the run ends, what it tells the harness the page did, and what
 * whoever waits on the running task is told around it.
 */

import { afterAll, afterEach, expect, test } from 'bun:test';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { Trace } from '../../../agent/claude.ts';
import type { Shell } from '../../../context/shell.ts';
import { fixedClock, memoryDisk } from '../../../context/test/fakes.ts';
import { driverPorts } from '../../browser/driver.ts';
import { claim, created } from '../../jobs/digest.ts';
import { jobStore } from '../../jobs/store.ts';
import type { StatusSignal } from '../../status/signals.ts';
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
/** A harness that refuses every run, as one over the agent's solve budget does. */
const refusingStart = startFixture({
  solve,
  start: () => new Response('over budget', { status: 429 }),
});
const directories: string[] = [];

afterEach(async () => {
  for (const directory of directories.splice(0))
    await rm(directory, { recursive: true, force: true });
});
afterAll(() => {
  fixture.stop();
  failingEnd.stop();
  refusingStart.stop();
});

/** The bodies solveCaptcha sent to end the stand-in run, since `before`. */
const endBodies = (before: number) =>
  fixture.seen
    .slice(before)
    .filter(({ path }) => path === `/brain/captcha/runs/${standInRunId}/end`)
    .map(({ body }) => body);

/**
 * Runs solveCaptcha while task j1, asked in channel dm1, is running: the tab
 * shows `page` (a found reCAPTCHA unless given), and the solver run is
 * `during` (given the screen advisory and the run's record file) and then a
 * timed-out exit. `posted` collects each line said, with how many solver
 * runs had started by then.
 */
const solveWith = async (
  during: (advisory: string, record: string) => Promise<void>,
  harness = fixture,
  page?: object,
  posted: { channelId: string; text: string; runsStarted: number }[] = []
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
  const signals: StatusSignal[] = [];
  const advisory = join(directory, 'screen-driver');
  const driving = driverPorts({
    advisory,
    lease: join(directory, 'run', 'solver-lease.json'),
    now: () => Date.now(),
  });
  const shell: Shell = {
    run: async () => {
      runs.started += 1;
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
  const spans: Record<string, Record<string, string | number | boolean>> = {};
  const trace: Trace = (name, run) => {
    const attributes: Record<string, string | number | boolean> = {};
    spans[name] = attributes;
    return run({
      set: (key, value) => {
        attributes[key] = value;
      },
      traceparent: () => undefined,
    });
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
          Promise.resolve(
            (page ?? {
              targetId: 'tab-1',
              url: `${harness.origin}/recaptcha`,
              pageUrl: `${harness.origin}/recaptcha`,
              challenge: {
                kind: 'recaptchaV2',
                siteKey: recaptchaTestKey,
                invisible: false,
                enterprise: false,
              },
            }) as Value
          ),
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
      trace,
      jobs,
      clock,
      agentBoot: async () => 'boot-1',
      post: async ({ channelId }, text) => {
        posted.push({ channelId, text, runsStarted: runs.started });
        return { messageId: `m${posted.length}` };
      },
      status: {
        signal: (signal) => {
          signals.push(signal);
        },
      },
    },
    { reason: 'signing in to the shop' }
  );
  return { answer, driving, posted, runs, signals, spans };
};

test('a run the owner cut short by taking the screen answers ownerDriving', async () => {
  const before = fixture.seen.length;
  const { answer, driving, signals } = await solveWith((advisory) =>
    writeFile(advisory, 'human')
  );
  // The status line hears the solve start, on the page's host only, and end.
  expect(signals).toEqual([
    { kind: 'captcha', phase: 'start', host: '127.0.0.1' },
    { kind: 'captcha', phase: 'end' },
  ]);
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

test("the solver's time after its last tool answered is on the run's span", async () => {
  const { spans } = await solveWith((_, record) =>
    writeFile(
      record,
      `${JSON.stringify({ attempt: 1, outcome: { outcome: 'injected' }, answeredAt: Date.now() - 90_000 })}\n`
    )
  );
  expect(
    spans['captcha.opencode_run']?.['captcha.after_last_tool_ms']
  ).toBeGreaterThanOrEqual(90_000);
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
  const { answer, posted, runs } = await solveWith(
    () => Promise.resolve(),
    fixture,
    { outcome: 'noChallenge' }
  );
  expect(answer).toEqual({
    outcome: 'noChallenge',
    next: 'No human check on this tab.',
  });
  expect(runs.started).toBe(0);
  expect(posted).toEqual([]);
});

test('a solver run that throws still tells whoever waits how it went', async () => {
  const host = new URL(fixture.origin).hostname;
  const posted: { channelId: string; text: string; runsStarted: number }[] = [];
  await expect(
    solveWith(
      () => Promise.reject(new Error('sandbox gone')),
      fixture,
      undefined,
      posted
    )
  ).rejects.toThrow('sandbox gone');
  expect(posted.map(({ text }) => text)).toEqual([
    `Working through a human check on ${host}; this takes a few minutes.`,
    `Couldn't get past the human check on ${host} on my own; a person has to complete it.`,
  ]);
});

test('a run the harness refuses to start says nothing, since nobody waited', async () => {
  const { answer, posted, runs } = await solveWith(
    () => Promise.resolve(),
    refusingStart
  );
  expect(answer.outcome).toBe('refused');
  expect(runs.started).toBe(0);
  expect(posted).toEqual([]);
});

test('a page with no host is called "the page"', async () => {
  const { posted } = await solveWith(() => Promise.resolve(), fixture, {
    targetId: 'tab-1',
    url: 'about:blank',
    pageUrl: `${fixture.origin}/recaptcha`,
    challenge: {
      kind: 'recaptchaV2',
      siteKey: recaptchaTestKey,
      invisible: false,
      enterprise: false,
    },
  });
  expect(posted.map(({ text }) => text)).toEqual([
    'Working through a human check on the page; this takes a few minutes.',
    "Couldn't get past the human check on the page on my own; a person has to complete it.",
  ]);
});
