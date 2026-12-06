/**
 * solveCaptcha end to end on a real Chromium, against local fixture pages
 * and a stand-in harness: the run it starts and ends, the attempts it
 * makes, what it answers, what it tells the harness the page did, and what
 * whoever waits on the running task is told around it. Runs when `chromium`
 * is on PATH (the agent's image has it).
 */

import { afterAll, afterEach, beforeAll, expect, test } from 'bun:test';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium, type Running } from '@macro-inc/muppet/utilities/browser';
import { Macro } from '@macro-inc/sdk';
import { chromium as playwright } from 'playwright-core';
import { passthrough, type Trace } from '../../../agent/trace.ts';
import { fixedClock, memoryDisk } from '../../../context/test/fakes.ts';
import { unmarked } from '../../browser/busy.ts';
import { driverPorts } from '../../browser/driver.ts';
import { claim, created } from '../../jobs/digest.ts';
import { jobStore } from '../../jobs/store.ts';
import type { StatusSignal } from '../../status/signals.ts';
import { nextStep, solveCaptcha } from '../index.ts';
import {
  type Page,
  targetIdOf,
  withCurrentPage,
  withTargetPage,
} from '../page.ts';
import { findChallenge } from '../solve.ts';
import type { SubmitWatch } from '../submit.ts';
import { fileTries, type Tries } from '../tries.ts';
import { recaptchaTestKey, standInRunId, startFixture } from './fixture.ts';

const available = Bun.which('chromium') !== null;
const port = 9439;
const endpoint = `http://127.0.0.1:${port}`;
const token = 'XXXX.DUMMY.TOKEN.XXXX';
const solved = {
  outcome: 'solved',
  token,
  userAgent: null,
  taskId: 'task-1',
};

/** What the stand-in harness answers to each solve, in order; `solved` once they run out. */
let answers: unknown[] = [];
/** What happens while the stand-in harness "solves": nothing, unless a test sets it. */
let duringSolve: () => Promise<void> = () => Promise.resolve();
const answer = async () => {
  await duringSolve();
  return answers.shift() ?? solved;
};
const fixture = startFixture({ solve: answer });
/** A harness that fails every end. */
const failingEnd = startFixture({
  solve: answer,
  end: () => new Response('down', { status: 503 }),
});
/** A harness that refuses every run, as one over the agent's solve budget does. */
const refusingStart = startFixture({
  solve: answer,
  start: () => new Response('over budget', { status: 429 }),
});

/** The take-over file of the solve under way. */
let advisoryNow = '';
let profile = '';
let running: Running | undefined;
const directories: string[] = [];

beforeAll(async () => {
  if (!available) return;
  profile = await mkdtemp(join(tmpdir(), 'captcha-run-browser-'));
  running = await chromium({ profile, port });
});

afterEach(async () => {
  answers = [];
  duringSolve = () => Promise.resolve();
  for (const directory of directories.splice(0))
    await rm(directory, { recursive: true, force: true });
});

afterAll(async () => {
  fixture.stop();
  failingEnd.stop();
  refusingStart.stop();
  await running?.stop();
  if (profile !== '') await rm(profile, { recursive: true, force: true });
});

const open = (harness: typeof fixture, path: string) =>
  withCurrentPage(endpoint, async (page) => {
    await page.goto(`${harness.origin}${path}`);
  });

/** What solveCaptcha sent the stand-in harness since `before`, as path and body. */
const sent = (harness: typeof fixture, before: number) =>
  harness.seen.slice(before).map(({ path, body }) => ({ path, body }));

/**
 * Runs solveCaptcha on the browser's current tab while task j1, asked in
 * channel dm1, is running. The browser session's current tab is the newest
 * one unless a test names another (`currentTab`); `withTab` reaches a tab by
 * its target id unless a test gives its own. `posted` collects each line
 * said; `signals` what the status line was told; `spans` each span's
 * attributes by name.
 */
const solveOn = async ({
  harness = fixture,
  currentTab = () => withCurrentPage(endpoint, targetIdOf),
  withTab = <Value>(targetId: string, use: (page: Page) => Promise<Value>) =>
    withTargetPage(endpoint, targetId, use),
  posted = [],
  deadlineMs = 300_000,
  tries = fileTries({
    disk: memoryDisk(),
    file: 'run/captcha/tries.json',
    clock: fixedClock('2026-01-05T10:00:00Z'),
  }),
  ownerAsked = false,
  asks = [],
  harnessIdFile,
  macro = () => Promise.reject(new Error('no web app in this test')),
}: {
  /** Collects each time the solve asked a person to take over. */
  readonly asks?: string[];
  /** What `state/harness-id` holds, as the guest daemon writes it; none by default. */
  readonly harnessIdFile?: string;
  readonly macro?: () => Promise<Macro>;
  readonly tries?: Tries;
  readonly ownerAsked?: boolean;
  readonly harness?: typeof fixture;
  readonly currentTab?: () => Promise<string>;
  readonly withTab?: <Value>(
    targetId: string,
    use: (page: Page) => Promise<Value>
  ) => Promise<Value | undefined>;
  readonly deadlineMs?: number;
  readonly posted?: { channelId: string; text: string }[];
} = {}) => {
  const directory = await mkdtemp(join(tmpdir(), 'captcha-run-'));
  directories.push(directory);
  if (harnessIdFile !== undefined)
    await writeFile(join(directory, 'harness-id'), harnessIdFile);
  const advisory = join(directory, 'screen-driver');
  advisoryNow = advisory;
  const clock = fixedClock('2026-01-05T10:00:00Z');
  const jobs = jobStore({
    disk: memoryDisk(),
    join,
    directory: '.jobs',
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
  const driving = driverPorts({
    advisory,
    lease: join(directory, 'run', 'solver-lease.json'),
    now: () => Date.now(),
  });
  const signals: StatusSignal[] = [];
  const spans: Record<string, Record<string, string | number | boolean>> = {};
  const watched: SubmitWatch[] = [];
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
          harnessIdFile: join(directory, 'harness-id'),
          deadlineMs,
          ownerPollMs: 50,
          fallback: {
            role: 'vision',
            timeoutMs: 60_000,
            maxTurns: 6,
            maxOutputTokens: 1_024,
            inputCeilingTokens: 60_000,
          },
          submitWatchMs: 1_000,
        },
        currentTab,
        withTab,
        driving,
        busy: unmarked,
        exit: async () => 'residential',
        tries,
        askTakeOver: async () => {
          asks.push('asked');
        },
        fetch: (request) => fetch(request),
        workLog: {
          relay: () =>
            Promise.resolve({ url: 'http://127.0.0.1:1', token: 't' }),
          fetch: () => Promise.resolve(Response.json({ written: true })),
          trace: passthrough,
          timeoutMs: 1_000,
          log: { event: async () => undefined },
          wakeId: () => undefined,
          id: () => crypto.randomUUID(),
        },
        watchSubmit: (watch) => {
          watched.push(watch);
        },
      },
      config: { me: 'agent-1@example.invalid' },
      relay: () =>
        Promise.resolve({ url: harness.origin, token: 'relay-capability' }),
      macro,
      trace,
      jobs,
      clock,
      agentBoot: async () => 'boot-1',
      post: async ({ channelId }, text) => {
        posted.push({ channelId, text });
        return { messageId: `m${posted.length}` };
      },
      status: {
        signal: (signal) => {
          signals.push(signal);
        },
      },
    },
    { reason: 'signing in to the shop', ownerAsked }
  );
  return { answer, advisory, driving, posted, signals, spans, watched };
};

test.skipIf(!available)(
  'a check the page takes is solved in one attempt, and the run ends with what the page showed',
  async () => {
    await open(fixture, '/turnstile');
    const before = fixture.seen.length;
    const { answer, driving, posted, signals, spans, watched } =
      await solveOn();
    expect(await driving.driver()).toEqual({ kind: 'agent' });
    // The page took it in place: its own submit is watched for, in the run.
    expect(watched).toEqual([
      {
        targetId: expect.any(String),
        runId: standInRunId,
        solveId: expect.any(String),
        injectedAt: expect.any(Number),
      },
    ]);
    expect(answer).toEqual({
      outcome: 'solved',
      evidence: 'challengeGone',
      next: 'Cleared. Carry on with the page.',
    });
    expect(sent(fixture, before).map(({ path }) => path)).toEqual([
      '/brain/captcha/runs',
      '/brain/captcha/solve',
      `/brain/captcha/runs/${standInRunId}/end`,
    ]);
    expect(sent(fixture, before).at(-1)?.body).toEqual({
      observed: { outcome: 'solved', evidence: 'challengeGone' },
    });
    const host = new URL(fixture.origin).hostname;
    expect(posted).toEqual([
      {
        channelId: 'dm1',
        text: `Working through a human check on ${host}; this can take a minute or two.`,
      },
      { channelId: 'dm1', text: `Got past the human check on ${host}.` },
    ]);
    // The status line hears the solve start, on the page's host only, and end.
    expect(signals).toEqual([
      { kind: 'captcha', phase: 'start', host },
      { kind: 'captcha', phase: 'end' },
    ]);
    expect(spans['captcha.solve_captcha']?.['captcha.attempts']).toBe(1);
    expect(spans['captcha.solve_captcha']?.['captcha.run_id']).toBe(
      standInRunId
    );
  }
);

test.skipIf(!available)(
  'a token the page never took is injected, and not tried again',
  async () => {
    await open(fixture, '/recaptcha');
    const before = fixture.seen.length;
    const { answer, spans } = await solveOn();
    expect(answer.outcome).toBe('injected');
    expect(answer.next).toBe(
      "The token is in the form, but the page hasn't reacted: submit the form, then check the page."
    );
    expect(
      sent(fixture, before).filter(
        ({ path }) => path === '/brain/captcha/solve'
      ).length
    ).toBe(1);
    expect(sent(fixture, before).at(-1)?.body).toEqual({
      observed: { outcome: 'injected' },
    });
    expect(spans['captcha.solve_captcha']?.['captcha.attempts']).toBe(1);
  }
);

test.skipIf(!available)(
  'a check the solver could not solve is tried once more, and the second attempt stands',
  async () => {
    await open(fixture, '/turnstile');
    answers = [{ outcome: 'unsolvable' }];
    const before = fixture.seen.length;
    const { answer, spans } = await solveOn();
    expect(answer.outcome).toBe('solved');
    const solves = sent(fixture, before).filter(
      ({ path }) => path === '/brain/captcha/solve'
    );
    expect(solves.length).toBe(2);
    const [first, second] = solves.map(
      ({ body }) => (body as { solveId?: unknown }).solveId
    );
    expect(typeof first === 'string' && first !== '').toBe(true);
    expect(typeof second === 'string' && second !== '').toBe(true);
    expect(first).not.toBe(second);
    expect(sent(fixture, before).at(-1)?.body).toEqual({
      observed: { outcome: 'solved', evidence: 'challengeGone' },
    });
    expect(spans['captcha.solve_captcha']?.['captcha.attempts']).toBe(2);
  }
);

test.skipIf(!available)(
  'two attempts the solver could not solve end there, and hand the check to a person',
  async () => {
    await open(fixture, '/turnstile');
    answers = [{ outcome: 'unsolvable' }, { outcome: 'timeout' }];
    const before = fixture.seen.length;
    const { answer } = await solveOn();
    expect(answer.outcome).toBe('timeout');
    expect(
      sent(fixture, before).filter(
        ({ path }) => path === '/brain/captcha/solve'
      ).length
    ).toBe(2);
    expect(sent(fixture, before).at(-1)?.body).toEqual({
      observed: { outcome: 'timeout' },
    });
  }
);

test.skipIf(!available)(
  "the solve runs on the agent's current tab, not on whichever tab is newest",
  async () => {
    await open(fixture, '/turnstile');
    const current = await withCurrentPage(endpoint, targetIdOf);
    // A second tab, opened after: newer, but not the one the agent works in.
    const other = await playwright.connectOverCDP(endpoint);
    const newer = await other.contexts()[0]?.newPage();
    await newer?.goto(`${fixture.origin}/recaptcha`);
    try {
      const before = fixture.seen.length;
      await solveOn({ currentTab: async () => current });
      const solve = fixture.seen
        .slice(before)
        .find(({ path }) => path === '/brain/captcha/solve');
      expect(solve?.body).toMatchObject({
        challenge: {
          kind: 'turnstile',
          pageUrl: `${fixture.origin}/turnstile`,
        },
      });
    } finally {
      await newer?.close();
      await other.close();
    }
  }
);

test.skipIf(!available)(
  'a retry that throws leaves the first attempt standing',
  async () => {
    await open(fixture, '/turnstile');
    answers = [{ outcome: 'unsolvable' }];
    const before = fixture.seen.length;
    // The tab can be looked at, but not reached again to put the second attempt's token in.
    const { answer, spans } = await solveOn({
      withTab: <Value>(
        targetId: string,
        use: (page: Page) => Promise<Value>
      ) =>
        use === (findChallenge as unknown)
          ? withTargetPage(endpoint, targetId, use)
          : Promise.reject(new Error('the tab is out of reach')),
    });
    expect(answer.outcome).toBe('unsolvable');
    expect(sent(fixture, before).at(-1)?.body).toEqual({
      observed: { outcome: 'unsolvable' },
    });
    expect(spans['captcha.solve_captcha']?.['captcha.attempts']).toBe(1);
  }
);

test.skipIf(!available)(
  'a token with nowhere to go is still challenged, and tried once more',
  async () => {
    await open(fixture, '/recaptcha-no-field');
    const before = fixture.seen.length;
    const { answer, spans } = await solveOn();
    expect(answer.outcome).toBe('stillChallenged');
    expect(
      sent(fixture, before).filter(
        ({ path }) => path === '/brain/captcha/solve'
      ).length
    ).toBe(2);
    expect(spans['captcha.solve_captcha']?.['captcha.attempts']).toBe(2);
  }
);

test.skipIf(!available)('a solver error is not tried again', async () => {
  await open(fixture, '/turnstile');
  answers = [{ outcome: 'vendorError', kind: 'unavailable' }];
  const before = fixture.seen.length;
  const { answer } = await solveOn();
  expect(answer.outcome).toBe('vendorError');
  expect(
    sent(fixture, before).filter(({ path }) => path === '/brain/captcha/solve')
      .length
  ).toBe(1);
});

test.skipIf(!available)(
  'an owner who takes the screen during the second attempt gets it, and that is reported',
  async () => {
    await open(fixture, '/turnstile');
    answers = [{ outcome: 'unsolvable' }];
    let solves = 0;
    duringSolve = async () => {
      solves += 1;
      if (solves === 2) await writeFile(advisoryNow, 'human');
    };
    const before = fixture.seen.length;
    const { answer } = await solveOn();
    expect(answer.outcome).toBe('ownerDriving');
    expect(sent(fixture, before).at(-1)?.body).toEqual({
      observed: { outcome: 'ownerDriving' },
    });
  }
);

test.skipIf(!available)(
  'a solve past its deadline answers timeout, and lets the browser go',
  async () => {
    await open(fixture, '/turnstile');
    // The harness holds its answer until the test lets it go: only the deadline can end the solve.
    let reached = false;
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    duringSolve = () => {
      reached = true;
      return held;
    };
    const before = fixture.seen.length;
    try {
      const { answer, driving } = await solveOn({ deadlineMs: 2_000 });
      expect(reached).toBe(true);
      expect(answer.outcome).toBe('timeout');
      expect(await driving.driver()).toEqual({ kind: 'agent' });
      expect(sent(fixture, before).at(-1)?.body).toEqual({
        observed: { outcome: 'timeout' },
      });
    } finally {
      release();
    }
  }
);

test.skipIf(!available)(
  'an owner who takes the screen while the solver waits ends the run at once as theirs, and nothing is tried after they hand it back',
  async () => {
    await open(fixture, '/turnstile');
    // The harness holds its answer: only the take-over can end the solve.
    let solves = 0;
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    duringSolve = async () => {
      solves += 1;
      await writeFile(advisoryNow, 'human');
      return held;
    };
    const before = fixture.seen.length;
    try {
      const { answer, spans } = await solveOn();
      expect(answer.outcome).toBe('ownerDriving');
      expect(spans['captcha.solve_captcha']?.['captcha.owner_took_over']).toBe(
        true
      );
      // They hand it back: the run is over, nothing tries the check again.
      await writeFile(advisoryNow, '');
      expect(solves).toBe(1);
      expect(sent(fixture, before).at(-1)?.body).toEqual({
        observed: { outcome: 'ownerDriving' },
      });
    } finally {
      release();
    }
  }
);

test.skipIf(!available)(
  'an owner who takes the screen during the solve gets it: nothing touches the page',
  async () => {
    await open(fixture, '/recaptcha-render-callback');
    duringSolve = () => writeFile(advisoryNow, 'human');
    const posted: { channelId: string; text: string }[] = [];
    const { answer, driving } = await solveOn({ posted });
    expect(answer.outcome).toBe('ownerDriving');
    expect(await driving.driver()).toEqual({ kind: 'owner' });
    const continueDisabled = await withCurrentPage(endpoint, (page) =>
      page.evaluate(
        () =>
          (
            globalThis as unknown as {
              document: {
                getElementById: (id: string) => { disabled: boolean } | null;
              };
            }
          ).document.getElementById('continue')?.disabled
      )
    );
    expect(continueDisabled).toBe(true);
    expect(fixture.seen.at(-1)?.body).toEqual({
      observed: { outcome: 'ownerDriving' },
    });
    const host = new URL(fixture.origin).hostname;
    expect(posted.at(-1)?.text).toBe(
      `Paused on the human check on ${host} while my owner uses my screen.`
    );
  }
);

test.skipIf(!available)(
  'a run the harness fails to end still answers what the page did',
  async () => {
    await open(failingEnd, '/recaptcha');
    const before = failingEnd.seen.length;
    const { answer } = await solveOn({ harness: failingEnd });
    expect(answer.outcome).toBe('injected');
    expect(
      sent(failingEnd, before).filter(
        ({ path }) => path === `/brain/captcha/runs/${standInRunId}/end`
      ).length
    ).toBe(1);
  }
);

test.skipIf(!available)(
  'a tab with no human check says nothing and starts no run',
  async () => {
    await open(fixture, '/plain');
    const before = fixture.seen.length;
    const { answer, posted } = await solveOn();
    expect(answer).toEqual({
      outcome: 'noChallenge',
      next: 'No human check on this tab.',
    });
    expect(sent(fixture, before)).toEqual([]);
    expect(posted).toEqual([]);
  }
);

test.skipIf(!available)(
  'a run the harness refuses to start says nothing, since nobody waited',
  async () => {
    await open(refusingStart, '/recaptcha');
    const before = refusingStart.seen.length;
    const { answer, driving, posted } = await solveOn({
      harness: refusingStart,
    });
    expect(answer.outcome).toBe('refused');
    expect(await driving.driver()).toEqual({ kind: 'agent' });
    expect(sent(refusingStart, before).map(({ path }) => path)).toEqual([
      '/brain/captcha/runs',
    ]);
    expect(posted).toEqual([]);
  }
);

test('a solver that throws ends the run as a solver failure and hands the check to a person: whoever waits heard the start, and the agent says the rest in one message', async () => {
  const before = fixture.seen.length;
  const found = {
    targetId: 'tab-1',
    url: 'about:blank',
    pageUrl: `${fixture.origin}/recaptcha`,
    challenge: {
      kind: 'recaptchaV2',
      siteKey: recaptchaTestKey,
      invisible: false,
      enterprise: false,
    },
  };
  const posted: { channelId: string; text: string }[] = [];
  const { answer, driving, signals, spans } = await solveOn({
    // Every look at the tab finds the check; the tab itself is out of reach.
    currentTab: async () => 'tab-1',
    withTab: <Value>(_targetId: string, use: (page: Page) => Promise<Value>) =>
      use === (findChallenge as unknown)
        ? Promise.resolve(found as Value)
        : Promise.reject(new Error('the tab is out of reach')),
    posted,
  });
  // The first of three tries at this page: the agent tries a fresh check itself.
  expect(answer).toEqual({
    outcome: 'solverFailed',
    next: nextStep({ outcome: 'solverFailed' }, 2),
  });
  expect(answer.next).toContain(
    'reload the page for a fresh check, then call solveCaptcha again (2 more tries for this page)'
  );
  expect(await driving.driver()).toEqual({ kind: 'agent' });
  expect(spans['captcha.solve_captcha']?.['captcha.attempts']).toBe(0);
  expect(sent(fixture, before).at(-1)?.body).toEqual({
    observed: { outcome: 'solverFailed' },
  });
  expect(posted.map(({ text }) => text)).toEqual([
    'Working through a human check on the page; this can take a minute or two.',
  ]);
  expect(spans['captcha.solve_captcha']?.['captcha.outcome_line']).toBe(
    'handOff'
  );
  // A page with no host still tells the status line the solve started and ended.
  expect(signals).toEqual([
    { kind: 'captcha', phase: 'start' },
    { kind: 'captcha', phase: 'end' },
  ]);
});

test("a check that goes to a person carries the owner's take-over link, from the harness id the guest daemon writes", async () => {
  const found = {
    targetId: 'tab-1',
    url: 'about:blank',
    pageUrl: `${fixture.origin}/recaptcha`,
    challenge: {
      kind: 'recaptchaV2',
      siteKey: recaptchaTestKey,
      invisible: false,
      enterprise: false,
    },
  };
  const { answer } = await solveOn({
    currentTab: async () => 'tab-1',
    withTab: <Value>(_targetId: string, use: (page: Page) => Promise<Value>) =>
      use === (findChallenge as unknown)
        ? Promise.resolve(found as Value)
        : Promise.reject(new Error('the tab is out of reach')),
    // `teammates_admin guest`'s `screen.identify`: the id and a newline.
    harnessIdFile: '01970000-0000-7000-8000-000000000a01\n',
    macro: async () =>
      new Macro({
        auth: { type: 'user', apiKey: 'mak_test' },
        webAppUrl: 'https://macro.example/',
      }),
  });
  expect(answer.outcome).toBe('solverFailed');
  expect(answer.screen).toBe(
    'https://macro.example/app/screen/01970000-0000-7000-8000-000000000a01?mode=drive'
  );
});

test('after three tries at one page in half an hour the check goes to a person, and the owner asking again starts the tries over', async () => {
  const found = {
    targetId: 'tab-1',
    url: 'about:blank',
    pageUrl: `${fixture.origin}/recaptcha`,
    challenge: {
      kind: 'recaptchaV2',
      siteKey: recaptchaTestKey,
      invisible: false,
      enterprise: false,
    },
  };
  const tries = fileTries({
    disk: memoryDisk(),
    file: 'run/captcha/tries.json',
    clock: fixedClock('2026-01-05T10:00:00Z'),
  });
  const failing = {
    currentTab: async () => 'tab-1',
    withTab: <Value>(_targetId: string, use: (page: Page) => Promise<Value>) =>
      use === (findChallenge as unknown)
        ? Promise.resolve(found as Value)
        : Promise.reject(new Error('the tab is out of reach')),
    tries,
  };
  const nexts: string[] = [];
  const asks: string[] = [];
  for (let attempt = 0; attempt < 3; attempt += 1) {
    nexts.push((await solveOn({ ...failing, asks })).answer.next);
    // Only the try that hands the check to a person asks for a take-over.
    expect(asks).toHaveLength(attempt === 2 ? 1 : 0);
  }
  expect(nexts[0]).toContain('(2 more tries for this page)');
  expect(nexts[1]).toContain('(1 more try for this page)');
  expect(nexts[2]).toBe(nextStep({ outcome: 'solverFailed' }));

  const spent = await solveOn(failing);
  expect(spent.answer).toEqual({
    outcome: 'tooManyTries',
    next: nextStep({ outcome: 'tooManyTries' }),
  });
  expect(spent.answer.next).toStartWith(
    "The solver has already tried this check three times in the last half hour and couldn't clear it."
  );
  expect(spent.posted).toEqual([]);

  const asked = await solveOn({ ...failing, ownerAsked: true });
  expect(asked.answer.outcome).toBe('solverFailed');
  expect(asked.answer.next).toContain('(2 more tries for this page)');
  expect(asked.spans['captcha.solve_captcha']?.['captcha.owner_asked']).toBe(
    true
  );
});
