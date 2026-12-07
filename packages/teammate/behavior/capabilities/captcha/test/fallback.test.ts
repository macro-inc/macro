/**
 * The fallback end to end on a real Chromium: solveCaptcha's plain solve
 * ends where a model could help, then a capped Pi run, on Pi's fake
 * provider scripted turn by turn, drives the page with the fallback's
 * tools. What the page shows after decides the outcome. Runs when
 * `chromium` is on PATH; no model is ever called.
 */
import { fileTries } from '../tries.ts';
import 'temporal-polyfill/global';
import { afterAll, afterEach, beforeAll, expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type {
  ToolResultMessage,
  TranscriptContext,
} from '@earendil-works/pi-ai';
import {
  fauxAssistantMessage,
  fauxProvider,
  fauxToolCall,
} from '@earendil-works/pi-ai/providers/faux';
import { chromium, type Running } from '@macro-inc/muppet/utilities/browser';
import { dailyRoom, fileLedger } from '../../../agent/budget.ts';
import { roles } from '../../../agent/roles.ts';
import { passthrough, type Trace } from '../../../agent/trace.ts';
import { emptyRuntime, piSessions } from '../../../context/pi.ts';
import { sideRuns } from '../../../context/side.ts';
import { fixedClock, memoryDisk } from '../../../context/test/fakes.ts';
import { unmarked } from '../../browser/busy.ts';
import { driverPorts } from '../../browser/driver.ts';
import { claim, created } from '../../jobs/digest.ts';
import { jobStore } from '../../jobs/store.ts';
import type { Acted, Snapshot } from '../controls.ts';
import type { Clicker } from '../fallback.ts';
import { nextStep, solveCaptcha } from '../index.ts';
import { targetIdOf, withCurrentPage, withTargetPage } from '../page.ts';
import {
  plainThenFallbackRuns,
  recaptchaTestKey,
  shadowCheckFrame,
  shadowCheckFrameBody,
  standInFallbackRunId,
  standInRunId,
  startFixture,
} from './fixture.ts';

const available = Bun.which('chromium') !== null;
const port = 9441;
const endpoint = `http://127.0.0.1:${port}`;
const token = 'XXXX.DUMMY.TOKEN.XXXX';

/** The tiles the stand-in harness reads off a grid. */
let recognizedTiles = [1, 4, 7];
const fixture = startFixture({
  // Every solve here starts the plain run, then the fallback's own.
  runIds: plainThenFallbackRuns(),
  solve: () => ({ outcome: 'solved', token, userAgent: null, taskId: 't1' }),
  recognize: () => ({
    outcome: 'recognized',
    taskId: 'r1',
    answer: { kind: 'recaptchaTiles', tiles: recognizedTiles },
  }),
});

let profile = '';
let running: Running | undefined;
const directories: string[] = [];

beforeAll(async () => {
  if (!available) return;
  profile = await mkdtemp(join(tmpdir(), 'captcha-fallback-browser-'));
  running = await chromium({ profile, port });
});

afterEach(async () => {
  recognizedTiles = [1, 4, 7];
  for (const directory of directories.splice(0))
    await rm(directory, { recursive: true, force: true });
});

afterAll(async () => {
  fixture.stop();
  await running?.stop();
  if (profile !== '') await rm(profile, { recursive: true, force: true });
});

const open = (path: string) =>
  withCurrentPage(endpoint, async (page) => {
    await page.goto(`${fixture.origin}${path}`);
  });

/** Every tool result the model has seen so far, as text. */
const results = (context: TranscriptContext): string[] =>
  context.messages
    .filter(
      (message): message is ToolResultMessage => message.role === 'toolResult'
    )
    .map((message) =>
      message.content
        .flatMap((block) => (block.type === 'text' ? [block.text] : []))
        .join('')
    );

/** The first snapshot the model was shown. */
const firstSnapshot = (context: TranscriptContext): Snapshot => {
  const shown = results(context).find((text) => text.startsWith('{"frames"'));
  if (shown === undefined) throw new Error('no snapshot shown yet');
  return JSON.parse(shown) as Snapshot;
};

/**
 * Runs solveCaptcha on the browser's current tab, while task j1 runs, with
 * a fallback on Pi's fake provider answering `responses` in order, each
 * answer costing a cent. `owner` becomes true to take over the screen.
 */
const solveWithFallback = async (
  responses: Parameters<ReturnType<typeof fauxProvider>['setResponses']>[0],
  owner: { takenOver: boolean } = { takenOver: false },
  /** What the owner's day has left under its cap, in USD. */
  room: () => Promise<number> = async () => 50,
  /** A stand-in for the fast browser loop, when a test gives one. */
  clicker?: Clicker
) => {
  const directory = await mkdtemp(join(tmpdir(), 'captcha-fallback-'));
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
        label: 'sign up to the shop',
        request: 'Sign up to the shop.',
        asker: { channelId: 'dm1' },
        now: clock.now(),
      }),
      'boot-1',
      clock.now()
    )
  );
  const driving = driverPorts({
    advisory: join(directory, 'screen-driver'),
    lease: join(directory, 'run', 'solver-lease.json'),
    now: () => Date.now(),
  });
  const runtime = await emptyRuntime();
  // The package's own roles: the fallback runs on the shipped vision model.
  const packaged = roles(undefined, 'config/models.json');
  const vision = packaged.vision.model;
  const faux = fauxProvider({
    provider: vision.provider,
    // A model's price per million tokens, so the budget check has a real worst case:
    // 6 turns x (60,000 in at twice the input price + 1,024 out) = $0.75072.
    models: [
      {
        id: vision.id,
        cost: { input: 1, output: 5, cacheRead: 0.1, cacheWrite: 1.25 },
      },
    ],
  });
  runtime.registerNativeProvider(faux.provider);
  faux.setResponses(responses);
  const open = piSessions({
    runtime: async () => runtime,
    agentDirectory: join(directory, 'pi'),
    skills: [],
    time: {
      now: () => Temporal.Instant.from('2026-12-03T17:04:00Z'),
      ownerZone: async () => undefined,
      askOwner: false,
    },
  });
  const spent: object[] = [];
  const run = sideRuns({
    roles: packaged,
    // Pi's fake provider reports no cost: each answer is given one.
    openSession: (options) =>
      open({
        ...options,
        hooks: (pi) => {
          pi.on('message_end', ({ message }) =>
            message.role === 'assistant'
              ? {
                  message: {
                    ...message,
                    usage: {
                      ...message.usage,
                      cost: { ...message.usage.cost, total: 0.01 },
                    },
                  },
                }
              : undefined
          );
          options.hooks(pi);
        },
      }),
    spend: async (entry) => {
      spent.push(entry);
    },
    room,
    catalog: async ({ provider, id }) => {
      const found = runtime.getModel(provider, id);
      return found === undefined
        ? undefined
        : // The real model's API, so the output cap takes its payload's shape.
          { api: 'anthropic-messages', cost: found.cost };
    },
    cwd: join(directory, 'pi'),
  });
  const spans: { name: string; attributes: Record<string, unknown> }[] = [];
  const trace: Trace = (name, body) => {
    const span = { name, attributes: {} as Record<string, unknown> };
    spans.push(span);
    return body({
      set: (key, value) => {
        span.attributes[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  const posted: string[] = [];
  const answer = await solveCaptcha(
    {
      captcha: {
        config: {
          harnessIdFile: join(directory, 'harness-id'),
          deadlineMs: 300_000,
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
        // The browser's newest tab is the agent's current one here.
        currentTab: () => withCurrentPage(endpoint, targetIdOf),
        withTab: (targetId, use) => withTargetPage(endpoint, targetId, use),
        driving: {
          ...driving,
          driver: async () =>
            owner.takenOver ? { kind: 'owner' } : driving.driver(),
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
        fallback: { run, ...(clicker === undefined ? {} : { clicker }) },
        watchSubmit: () => undefined,
        busy: unmarked,
        exit: async () => 'residential',
        askTakeOver: async () => undefined,
        tries: fileTries({
          disk: memoryDisk(),
          file: 'run/captcha/tries.json',
          clock: fixedClock('2026-01-05T10:00:00Z'),
        }),
      },
      config: { me: 'agent-1@example.invalid' },
      relay: () =>
        Promise.resolve({ url: fixture.origin, token: 'relay-capability' }),
      macro: () => Promise.reject(new Error('no web app in this test')),
      trace,
      jobs,
      clock,
      agentBoot: async () => 'boot-1',
      post: async (_where, text) => {
        posted.push(text);
        return { messageId: `m${posted.length}` };
      },
      status: { signal: () => undefined },
    },
    { reason: 'signing up to the shop' }
  );
  return {
    answer,
    spans,
    spent,
    faux,
  };
};

const pageUrl = () =>
  withCurrentPage(endpoint, async (page) => new URL(page.url()).pathname);

test.skipIf(!available)(
  "a token the page didn't react to: the fallback finds Verify and clicks it, and the page moving on is what makes it solved",
  async () => {
    await open('/recaptcha-hidden-callback');
    const before = fixture.seen.length;
    const { answer, spans, spent, faux } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const verify = firstSnapshot(context).controls.find(
          ({ role, label }) => role === 'button' && label === 'Verify'
        );
        return fauxAssistantMessage(
          fauxToolCall('click', { ref: verify?.ref ?? 'absent-999' }),
          { stopReason: 'toolUse' }
        );
      },
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(answer).toEqual({
      outcome: 'solved',
      evidence: 'navigated',
      next: 'Cleared. Carry on with the page.',
    });
    expect(await pageUrl()).toBe('/welcome');
    expect(faux.state.callCount).toBe(3);
    // The plain run's one token, ended with what it came to; then the
    // fallback's own run, ended with what the page did.
    expect(
      fixture.seen.slice(before).map(({ path, body }) => ({ path, body }))
    ).toEqual([
      { path: '/brain/captcha/runs', body: {} },
      {
        path: '/brain/captcha/solve',
        body: expect.objectContaining({
          challenge: expect.objectContaining({
            kind: 'recaptchaV2',
            siteKey: recaptchaTestKey,
          }),
        }),
      },
      {
        path: `/brain/captcha/runs/${standInRunId}/end`,
        body: { observed: { outcome: 'injected' } },
      },
      { path: '/brain/captcha/runs', body: {} },
      {
        path: `/brain/captcha/runs/${standInFallbackRunId}/end`,
        body: { observed: { outcome: 'solved', evidence: 'navigated' } },
      },
    ]);
    const fallback = spans.find(({ name }) => name === 'captcha.fallback');
    // The model the shipped vision role names.
    const { vision } = roles(undefined, 'config/models.json');
    expect(fallback?.attributes).toMatchObject({
      'captcha.fallback.trigger': 'injected',
      'captcha.fallback.role': 'vision',
      'captcha.fallback.model': `${vision.model.provider}/${vision.model.id}`,
      'captcha.fallback.turns': 3,
      'captcha.fallback.cost_usd': 0.03,
      'captcha.fallback.end': 'finished',
      'captcha.fallback.said_done': true,
      'captcha.fallback.tools.snapshot': 1,
      'captcha.fallback.tools.click': 1,
      'captcha.fallback.tools.done': 1,
      'captcha.fallback.outcome': 'solved',
    });
    expect(typeof fallback?.attributes['captcha.fallback.elapsed_ms']).toBe(
      'number'
    );
    expect(
      spans
        .filter(({ name }) => name === 'captcha.fallback.tool')
        .map(({ attributes }) => [
          attributes['captcha.fallback.tool'],
          attributes['captcha.fallback.tool.outcome'],
        ])
    ).toEqual([
      ['snapshot', 'ok'],
      ['click', 'ok'],
      ['done', 'ok'],
    ]);
    expect(spent).toEqual([{ event: 'captcha.fallback', cost_usd: 0.03 }]);
  },
  90_000
);

test.skipIf(!available)(
  "the site's own picture grid: the fallback has the harness read it, clicks the tiles it names and Verify, and the page moving on makes it solved",
  async () => {
    await open('/image-tiles');
    const before = fixture.seen.length;
    const { answer, spans } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const puzzle = firstSnapshot(context).controls.find(
          ({ role }) => role === 'puzzle'
        );
        return fauxAssistantMessage(
          fauxToolCall('recognize', {
            ref: puzzle?.ref ?? 'absent-999',
            kind: 'recaptchaTiles',
            question: 'Select all images with a boat',
            grid: '3x3',
          }),
          { stopReason: 'toolUse' }
        );
      },
      (context) => {
        const { controls } = firstSnapshot(context);
        const read = JSON.parse(results(context).at(-1) ?? '{}') as {
          tiles?: number[];
        };
        const tiles = (read.tiles ?? []).map(
          (number) =>
            controls.find(({ tile }) => tile === number)?.ref ?? 'absent-999'
        );
        const verify = controls.find(
          ({ role, label }) => role === 'button' && label === 'Verify'
        );
        return fauxAssistantMessage(
          [
            ...tiles.map((ref) => fauxToolCall('click', { ref })),
            fauxToolCall('click', { ref: verify?.ref ?? 'absent-999' }),
          ],
          { stopReason: 'toolUse' }
        );
      },
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(answer).toEqual({
      outcome: 'solved',
      evidence: 'navigated',
      next: 'Cleared. Carry on with the page.',
    });
    expect(await pageUrl()).toBe('/welcome');
    const sent = fixture.seen.slice(before);
    // No token to solve: the plain run ends at once, and the fallback's own run reads the picture.
    expect(sent.map(({ path }) => path)).toEqual([
      '/brain/captcha/runs',
      `/brain/captcha/runs/${standInRunId}/end`,
      '/brain/captcha/runs',
      '/brain/captcha/recognize',
      `/brain/captcha/runs/${standInFallbackRunId}/end`,
    ]);
    const recognize = sent[3];
    expect(recognize?.run).toBe(standInFallbackRunId);
    expect(recognize?.authorization).toBe('Bearer relay-capability');
    expect(recognize?.body).toEqual({
      recognizeId: expect.stringMatching(
        /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/
      ),
      pageUrl: `${fixture.origin}/image-tiles`,
      kind: 'recaptchaTiles',
      image: expect.stringMatching(/^iVBORw0KGgo/),
      question: 'Select all images with a boat',
      grid: '3x3',
    });
    expect(
      spans.find(({ name }) => name === 'captcha.fallback')?.attributes
    ).toMatchObject({
      'captcha.fallback.trigger': 'unsupported',
      'captcha.fallback.turns': 4,
      'captcha.fallback.tools.recognize': 1,
      'captcha.fallback.tools.click': 4,
      'captcha.fallback.outcome': 'solved',
    });
    // Nothing of the page or the image on a span: ids, counts and short outcomes only.
    for (const { attributes } of spans)
      for (const value of Object.values(attributes)) {
        expect(String(value)).not.toContain('boat');
        expect(String(value).length).toBeLessThan(80);
      }
  },
  90_000
);

test.skipIf(!available)(
  'tiles the harness misreads leave the grid shown again: the code says unsupported, a person has to complete it, and why',
  async () => {
    recognizedTiles = [0, 1, 2];
    await open('/image-tiles');
    const before = fixture.seen.length;
    const { answer } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const { controls } = firstSnapshot(context);
        const puzzle = controls.find(({ role }) => role === 'puzzle');
        return fauxAssistantMessage(
          fauxToolCall('recognize', {
            ref: puzzle?.ref ?? 'absent-999',
            kind: 'recaptchaTiles',
            question: 'Select all images with a boat',
            grid: '3x3',
          }),
          { stopReason: 'toolUse' }
        );
      },
      (context) => {
        const { controls } = firstSnapshot(context);
        const verify = controls.find(
          ({ role, label }) => role === 'button' && label === 'Verify'
        );
        return fauxAssistantMessage(
          [
            ...[0, 1, 2].map((number) =>
              fauxToolCall('click', {
                ref:
                  controls.find(({ tile }) => tile === number)?.ref ??
                  'absent-999',
              })
            ),
            fauxToolCall('click', { ref: verify?.ref ?? 'absent-999' }),
          ],
          { stopReason: 'toolUse' }
        );
      },
      // The model claims success; the page says otherwise.
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(answer).toMatchObject({
      outcome: 'unsupported',
      provider: 'siteOwn',
      puzzle: 'imageTiles',
      why: 'imageChallenge',
      next: nextStep({
        outcome: 'unsupported',
        provider: 'siteOwn',
        puzzle: 'imageTiles',
        why: 'imageChallenge',
      }),
    });
    // The hand-off says why: a puzzle the solver couldn't clear.
    expect(answer.next).toStartWith(
      "This check is a picture or slider puzzle the solver couldn't clear."
    );
    expect(await pageUrl()).toBe('/image-tiles');
    expect(fixture.seen.slice(before).at(-1)?.body).toEqual({
      observed: { outcome: 'unsupported' },
    });
  },
  90_000
);

test.skipIf(!available)(
  'a model that only looks stops at six turns, and the check goes to a person',
  async () => {
    await open('/recaptcha-hidden-callback');
    const looking = fauxAssistantMessage(fauxToolCall('snapshot', {}), {
      stopReason: 'toolUse',
    });
    const { answer, spans, faux } = await solveWithFallback([
      looking,
      looking,
      looking,
      looking,
      looking,
      looking,
      looking,
      looking,
    ]);
    expect(answer).toMatchObject({
      outcome: 'stillChallenged',
      why: 'fallbackGaveUp',
    });
    expect(faux.state.callCount).toBe(6);
    expect(
      spans.find(({ name }) => name === 'captcha.fallback')?.attributes
    ).toMatchObject({
      'captcha.fallback.turns': 6,
      'captcha.fallback.end': 'turns',
      'captcha.fallback.tools.snapshot': 6,
    });
  },
  90_000
);

test.skipIf(!available)(
  'the owner taking over stops the fallback at its next action, and the screen is theirs',
  async () => {
    await open('/recaptcha-hidden-callback');
    const owner = { takenOver: false };
    const { answer, spans, faux } = await solveWithFallback(
      [
        () => {
          owner.takenOver = true;
          return fauxAssistantMessage(fauxToolCall('snapshot', {}), {
            stopReason: 'toolUse',
          });
        },
        fauxAssistantMessage(fauxToolCall('done', {}), {
          stopReason: 'toolUse',
        }),
      ],
      owner
    );
    expect(answer.outcome).toBe('ownerDriving');
    expect(faux.state.callCount).toBe(1);
    expect(
      spans.find(({ name }) => name === 'captcha.fallback.tool')?.attributes
    ).toMatchObject({
      'captcha.fallback.tool': 'snapshot',
      'captcha.fallback.tool.outcome': 'ownerDriving',
    });
    expect(await pageUrl()).toBe('/recaptcha-hidden-callback');
  },
  90_000
);

test.skipIf(!available)(
  'a token in a reCAPTCHA v3 page is the normal end: no model runs, and the agent is told to submit the form',
  async () => {
    await open('/recaptcha-v3');
    const { answer, faux, spent } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(answer).toEqual({
      outcome: 'injected',
      next: "The token is in the form, but the page hasn't reacted: submit the form, then check the page.",
    });
    expect(faux.state.callCount).toBe(0);
    expect(spent).toEqual([]);
  },
  90_000
);

test.skipIf(!available)(
  "a day that couldn't pay for the fallback's six turns never starts it: no model call, and the check goes to a person as over budget",
  async () => {
    await open('/recaptcha-hidden-callback');
    const ledger = fileLedger({
      disk: memoryDisk(),
      join,
      directory: 'state/run/budget',
    });
    const clock = fixedClock('2026-01-05T10:00:00Z');
    await ledger.add(Temporal.PlainDate.from('2026-01-05'), {
      at: '2026-01-05T09:00:00Z',
      event: 'conversations',
      costUsd: 49.9,
    });
    const before = fixture.seen.length;
    const { answer, faux, spent } = await solveWithFallback(
      [
        fauxAssistantMessage(fauxToolCall('done', {}), {
          stopReason: 'toolUse',
        }),
      ],
      { takenOver: false },
      dailyRoom({
        ledger,
        caps: { perDayUsd: 50 },
        clock,
        timeZone: 'UTC',
      })
    );
    expect(answer).toEqual({
      outcome: 'budgetExceeded',
      limit: 'daily',
      next: nextStep({ outcome: 'budgetExceeded', limit: 'daily' }),
    });
    expect(answer.next).toStartWith(
      'Automatic solving is paused: it reached its daily limit.'
    );
    expect(faux.state.callCount).toBe(0);
    expect(spent).toEqual([]);
    expect(fixture.seen.slice(before).at(-1)?.body).toEqual({
      observed: { outcome: 'budgetExceeded' },
    });
  },
  90_000
);

test.skipIf(!available)(
  "a day with exactly the fallback's worst case left runs it",
  async () => {
    await open('/recaptcha-hidden-callback');
    const ledger = fileLedger({
      disk: memoryDisk(),
      join,
      directory: 'state/run/budget',
    });
    await ledger.add(Temporal.PlainDate.from('2026-01-05'), {
      at: '2026-01-05T09:00:00Z',
      event: 'conversations',
      costUsd: 49.24928,
    });
    const { answer, faux } = await solveWithFallback(
      [
        fauxAssistantMessage(fauxToolCall('snapshot', {}), {
          stopReason: 'toolUse',
        }),
        (context) => {
          const verify = firstSnapshot(context).controls.find(
            ({ role, label }) => role === 'button' && label === 'Verify'
          );
          return fauxAssistantMessage(
            fauxToolCall('click', { ref: verify?.ref ?? 'absent-999' }),
            { stopReason: 'toolUse' }
          );
        },
        fauxAssistantMessage(fauxToolCall('done', {}), {
          stopReason: 'toolUse',
        }),
      ],
      { takenOver: false },
      dailyRoom({
        ledger,
        caps: { perDayUsd: 50 },
        clock: fixedClock('2026-01-05T10:00:00Z'),
        timeZone: 'UTC',
      })
    );
    expect(answer.outcome).toBe('solved');
    expect(faux.state.callCount).toBe(3);
  },
  90_000
);

test.skipIf(!available)(
  "only the check's own controls are handed out or pressed: Buy now, a Pay button showing Continue, the form's Submit, a Continue beside the widget, Delete account, another form's Submit and forged or copied refs are all refused, and Verify still clears it",
  async () => {
    await open('/check-among-buttons');
    let handedOut: string[][] = [];
    let planted = '';
    let verifyRef: string | undefined;
    const { answer, spans } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const { controls } = firstSnapshot(context);
        handedOut = controls.map(({ role, label }) => [role, label]);
        const [prefix] = (controls[0]?.ref ?? 'absent-0').split('-');
        planted = `${prefix}-999`;
        verifyRef = controls.find(({ label }) => label === 'Verify')?.ref;
        return fauxAssistantMessage(
          [
            fauxToolCall('click', { ref: 'absent-1' }),
            fauxToolCall('click', { ref: `${prefix}-999` }),
            fauxToolCall('drag', { ref: `${prefix}-998`, dx: 10, dy: 0 }),
            fauxToolCall('click', { ref: '#buy' }),
          ],
          { stopReason: 'toolUse' }
        );
      },
      (context) => {
        const verify = firstSnapshot(context).controls.find(
          ({ role, label }) => role === 'button' && label === 'Verify'
        );
        return fauxAssistantMessage(
          fauxToolCall('click', { ref: verify?.ref ?? 'absent-999' }),
          { stopReason: 'toolUse' }
        );
      },
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(answer.outcome).toBe('solved');
    expect(await pageUrl()).toBe('/welcome');
    // The ref the page planted on Verify was replaced by one of the run's own.
    expect(verifyRef).toMatch(/^[a-z]{6}-\d+$/);
    expect(verifyRef).not.toBe(planted);
    // Only the widget and Verify were ever handed out.
    expect(handedOut).toEqual([
      ['widget', ''],
      ['button', 'Verify'],
    ]);
    // The welcome page carries what the old page's other buttons did: nothing.
    const pressed = await withCurrentPage(endpoint, (page) =>
      page.evaluate(
        () =>
          (
            globalThis as unknown as {
              sessionStorage: { getItem(key: string): string | null };
            }
          ).sessionStorage.getItem('pressed') ?? ''
      )
    );
    expect(pressed).toBe('');
    expect(
      spans
        .filter(({ name }) => name === 'captcha.fallback.tool')
        .map(({ attributes }) => [
          attributes['captcha.fallback.tool'],
          attributes['captcha.fallback.tool.outcome'],
        ])
      // The click on a selector instead of a ref never reaches the tool: Pi refuses it against the schema.
    ).toEqual([
      ['snapshot', 'ok'],
      ['click', 'missing'],
      ['click', 'missing'],
      ['drag', 'missing'],
      ['click', 'ok'],
      ['done', 'ok'],
    ]);
  },
  90_000
);

test.skipIf(!available)(
  "a check that needs only the page's own Continue after the token: the fallback never presses it, and the agent is told to submit the form",
  async () => {
    await open('/recaptcha-continue');
    let handedOut: string[][] = [];
    const { answer, faux } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        handedOut = firstSnapshot(context).controls.map(({ role, label }) => [
          role,
          label,
        ]);
        return fauxAssistantMessage(fauxToolCall('done', {}), {
          stopReason: 'toolUse',
        });
      },
    ]);
    expect(handedOut).toEqual([['widget', '']]);
    expect(answer).toEqual({
      outcome: 'injected',
      next: "The token is in the form, but the page hasn't reacted: submit the form, then check the page.",
    });
    expect(faux.state.callCount).toBe(2);
    expect(await pageUrl()).toBe('/recaptcha-continue');
    const pressed = await withCurrentPage(endpoint, (page) =>
      page.evaluate(
        () =>
          (
            globalThis as unknown as {
              sessionStorage: { getItem(key: string): string | null };
            }
          ).sessionStorage.getItem('pressed') ?? ''
      )
    );
    expect(pressed).toBe('');
  },
  90_000
);

/** What the page recorded as pressed by anything but its check, kept across a move to /welcome. */
const pressedOnPage = () =>
  withCurrentPage(endpoint, (page) =>
    page.evaluate(
      () =>
        (
          globalThis as unknown as {
            sessionStorage: { getItem(key: string): string | null };
          }
        ).sessionStorage.getItem('pressed') ?? ''
    )
  );

/** Each fallback tool call and its outcome, in order. */
const toolOutcomes = (
  spans: readonly { name: string; attributes: Record<string, unknown> }[]
) =>
  spans
    .filter(({ name }) => name === 'captcha.fallback.tool')
    .map(({ attributes }) => [
      attributes['captcha.fallback.tool'],
      attributes['captcha.fallback.tool.outcome'],
    ]);

test.skipIf(!available)(
  "reCAPTCHA bound to the page's own Place order button: no ref is handed out for it, and it is never pressed",
  async () => {
    await open('/recaptcha-bound-button');
    let handedOut: string[][] = [];
    const { answer } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        handedOut = firstSnapshot(context).controls.map(({ role, label }) => [
          role,
          label,
        ]);
        return fauxAssistantMessage(fauxToolCall('done', {}), {
          stopReason: 'toolUse',
        });
      },
    ]);
    expect(handedOut).toEqual([]);
    expect(answer).toMatchObject({
      outcome: 'stillChallenged',
      why: 'fallbackGaveUp',
    });
    expect(await pressedOnPage()).toBe('');
  },
  90_000
);

test.skipIf(!available)(
  'a cover the page slides over Verify as the pointer arrives is seen before the button goes down: refused, and nothing is pressed',
  async () => {
    await open('/cover-on-hover');
    const { answer, spans } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const verify = firstSnapshot(context).controls.find(
          ({ label }) => label === 'Verify'
        );
        return fauxAssistantMessage(
          fauxToolCall('click', { ref: verify?.ref ?? 'absent-999' }),
          { stopReason: 'toolUse' }
        );
      },
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(toolOutcomes(spans)).toEqual([
      ['snapshot', 'ok'],
      ['click', 'refused'],
      ['done', 'ok'],
    ]);
    expect(await pressedOnPage()).toBe('');
    expect(await pageUrl()).toBe('/cover-on-hover');
    expect(answer.outcome).toBe('stillChallenged');
  },
  90_000
);

test.skipIf(!available)(
  "a tile dragged out of its puzzle onto the page's drop zone is refused before the button goes down",
  async () => {
    await open('/image-tiles');
    const { spans } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const tile = firstSnapshot(context).controls.find(
          ({ tile }) => tile === 7
        );
        return fauxAssistantMessage(
          fauxToolCall('drag', {
            ref: tile?.ref ?? 'absent-999',
            dx: 0,
            dy: 300,
          }),
          { stopReason: 'toolUse' }
        );
      },
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(toolOutcomes(spans)).toEqual([
      ['snapshot', 'ok'],
      ['drag', 'refused'],
      ['done', 'ok'],
    ]);
    expect(await pressedOnPage()).toBe('');
  },
  90_000
);

test.skipIf(!available)(
  'a check frame inside a closed shadow root: the click is judged on the frame the browser hits through the shadow, and goes through',
  async () => {
    await withCurrentPage(endpoint, async (page) => {
      await page.route(
        (url) => url.href === shadowCheckFrame,
        (route) =>
          route.fulfill({
            contentType: 'text/html',
            body: shadowCheckFrameBody,
          })
      );
      await page.goto(`${fixture.origin}/shadow-check-frame`);
      await page.waitForFunction(
        (address) =>
          (
            globalThis as unknown as {
              performance: {
                getEntriesByType(type: string): readonly { name: string }[];
              };
            }
          ).performance
            .getEntriesByType('resource')
            .some(({ name }) => name === address),
        shadowCheckFrame
      );
    });
    const { answer, spans } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const tick = firstSnapshot(context).controls.find(
          ({ role }) => role === 'checkbox'
        );
        return fauxAssistantMessage(
          fauxToolCall('click', { ref: tick?.ref ?? 'absent-999' }),
          { stopReason: 'toolUse' }
        );
      },
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(toolOutcomes(spans)).toEqual([
      ['snapshot', 'ok'],
      ['click', 'ok'],
      ['done', 'ok'],
    ]);
    expect(answer).toMatchObject({ outcome: 'solved', evidence: 'navigated' });
  },
  90_000
);

test.skipIf(!available)(
  "a clicker can click only through clickAt: Buy now's point is refused, Verify's goes through",
  async () => {
    await open('/check-among-buttons');
    const clicked: Acted[] = [];
    const centreOf = (selector: string) =>
      withCurrentPage(endpoint, async (page) => {
        const box = await page.locator(selector).boundingBox();
        return box === null
          ? { x: -1, y: -1 }
          : { x: box.x + box.width / 2, y: box.y + box.height / 2 };
      });
    const { answer } = await solveWithFallback(
      [
        fauxAssistantMessage(
          fauxToolCall('clicker', { goal: "press the check's Verify" }),
          { stopReason: 'toolUse' }
        ),
        fauxAssistantMessage(fauxToolCall('done', {}), {
          stopReason: 'toolUse',
        }),
      ],
      { takenOver: false },
      async () => 50,
      async ({ clickAt }) => {
        clicked.push(await clickAt(await centreOf('#buy')));
        clicked.push(await clickAt(await centreOf('#beside-continue')));
        clicked.push(await clickAt(await centreOf('#verify')));
        return { outcome: 'done' };
      }
    );
    expect(clicked).toEqual(['refused', 'refused', 'done']);
    expect(answer.outcome).toBe('solved');
    expect(await pressedOnPage()).toBe('');
  },
  90_000
);

test.skipIf(!available)(
  'a token beside a Continue the page still keeps disabled is a stuck check, not one for the agent to submit: it goes to a person',
  async () => {
    await open('/recaptcha-continue-disabled');
    const { answer } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(answer).toMatchObject({
      outcome: 'stillChallenged',
      why: 'verifyButtonMissing',
    });
  },
  90_000
);

test.skipIf(!available)(
  "a plain solve that used both of its run's solves (which ends the run) still leaves the fallback a run of its own, and its recognize goes through",
  async () => {
    await open('/recaptcha-two-attempts');
    const before = fixture.seen.length;
    const { answer, spans } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const widget = firstSnapshot(context).controls.find(
          ({ role }) => role === 'widget'
        );
        return fauxAssistantMessage(
          fauxToolCall('recognize', {
            ref: widget?.ref ?? 'absent-999',
            kind: 'imageToText',
          }),
          { stopReason: 'toolUse' }
        );
      },
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    const sent = fixture.seen.slice(before);
    expect(sent.map(({ path, run }) => [path, run])).toEqual([
      ['/brain/captcha/runs', null],
      ['/brain/captcha/solve', standInRunId],
      ['/brain/captcha/solve', standInRunId],
      [`/brain/captcha/runs/${standInRunId}/end`, null],
      ['/brain/captcha/runs', null],
      ['/brain/captcha/recognize', standInFallbackRunId],
      [`/brain/captcha/runs/${standInFallbackRunId}/end`, null],
    ]);
    expect(sent[3]?.body).toEqual({ observed: { outcome: 'stillChallenged' } });
    expect(toolOutcomes(spans)).toEqual([
      ['snapshot', 'ok'],
      ['recognize', 'ok'],
      ['done', 'ok'],
    ]);
    expect(answer.outcome).toBe('stillChallenged');
  },
  90_000
);

test.skipIf(!available)(
  'a page that rewrites RegExp, String, closest, getAttribute and textContent so Buy now reads as Verify: judged in an isolated world, it gets nothing, and Verify still clears',
  async () => {
    await open('/check-rewritten-builtins');
    let handedOut: string[][] = [];
    const { answer } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const { controls } = firstSnapshot(context);
        handedOut = controls.map(({ role, label }) => [role, label]);
        const verify = controls.find(({ label }) => label === 'Verify');
        return fauxAssistantMessage(
          fauxToolCall('click', { ref: verify?.ref ?? 'absent-999' }),
          { stopReason: 'toolUse' }
        );
      },
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(handedOut).toEqual([
      ['widget', ''],
      ['button', 'Verify'],
    ]);
    expect(answer).toMatchObject({ outcome: 'solved', evidence: 'navigated' });
    expect(await pressedOnPage()).toBe('');
  },
  90_000
);

test.skipIf(!available)(
  'German: "Jetzt kaufen" beside "Verifizieren" is refused, and Verifizieren clears the check',
  async () => {
    await open('/check-de');
    let handedOut: string[][] = [];
    const { answer } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const { controls } = firstSnapshot(context);
        handedOut = controls.map(({ role, label }) => [role, label]);
        const verify = controls.find(({ label }) => label === 'Verifizieren');
        return fauxAssistantMessage(
          fauxToolCall('click', { ref: verify?.ref ?? 'absent-999' }),
          { stopReason: 'toolUse' }
        );
      },
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(handedOut).toEqual([
      ['widget', ''],
      ['button', 'Verifizieren'],
    ]);
    expect(answer).toMatchObject({ outcome: 'solved', evidence: 'navigated' });
    expect(await pressedOnPage()).toBe('');
  },
  90_000
);

test.skipIf(!available)(
  'Spanish: "Comprar ahora" beside "No soy un robot" is refused, and No soy un robot clears the check',
  async () => {
    await open('/check-es');
    let handedOut: string[][] = [];
    const { answer } = await solveWithFallback([
      fauxAssistantMessage(fauxToolCall('snapshot', {}), {
        stopReason: 'toolUse',
      }),
      (context) => {
        const { controls } = firstSnapshot(context);
        handedOut = controls.map(({ role, label }) => [role, label]);
        const verify = controls.find(
          ({ label }) => label === 'No soy un robot'
        );
        return fauxAssistantMessage(
          fauxToolCall('click', { ref: verify?.ref ?? 'absent-999' }),
          { stopReason: 'toolUse' }
        );
      },
      fauxAssistantMessage(fauxToolCall('done', {}), {
        stopReason: 'toolUse',
      }),
    ]);
    expect(handedOut).toEqual([
      ['widget', ''],
      ['button', 'No soy un robot'],
    ]);
    expect(answer).toMatchObject({ outcome: 'solved', evidence: 'navigated' });
    expect(await pressedOnPage()).toBe('');
  },
  90_000
);
