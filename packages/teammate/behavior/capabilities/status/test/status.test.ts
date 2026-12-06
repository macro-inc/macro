import { expect, test } from 'bun:test';
import { desktopAction } from '../../../agent/computer.ts';
import type { TraceSpan } from '../../../agent/trace.ts';
import { scriptTool } from '../../../agent/guard.ts';
import { fixedClock } from '../../../context/test/fakes.ts';
import {
  checkLine,
  idleLine,
  structuredLine,
  type Upcoming,
  upcoming,
} from '../compose.ts';
import { credentialValues, signalClient, signalRoute } from '../context.ts';
import { publisher, type Watching } from '../publisher.ts';
import { board, type StatusSignal, toolSignals } from '../signals.ts';

const catalog = ['solveCaptcha', 'listSchedules', 'sendMessage'];
const secret = 'sk-live-0123456789abcdef';
const guard = { secrets: [secret], toolNames: catalog };

const conversation = {
  event: 'conversations',
  request: 'Reply to the launch thread.',
  messages: ['Can you sign me up for the conference?'],
};

test('signals belong to the wake they name, else the newest; none without a wake; a wake’s end clears its own', () => {
  const clock = fixedClock('2026-12-01T10:00:00Z');
  let changes = 0;
  const signals = board({
    now: clock.now,
    changed: () => {
      changes += 1;
    },
  });
  expect(signals.signal({ kind: 'desktop', action: 'left_click' })).toBe(false);
  signals.started('w1', conversation);
  signals.started('w2', {
    event: 'schedule',
    request: 'Weekly report',
    messages: [],
  });
  expect(
    signals.signal(
      { kind: 'captcha', phase: 'start', host: 'shop.example' },
      'w1'
    )
  ).toBe(true);
  expect(signals.signal({ kind: 'capability', name: 'listSchedules' })).toBe(
    true
  );
  expect(signals.signal({ kind: 'job', label: 'Weekly report' })).toBe(true);
  const view = signals.view();
  expect(view.job).toBe('Weekly report');
  expect(
    view.wakes.map(({ id, captcha, capabilities }) => ({
      id,
      captcha,
      capabilities,
    }))
  ).toEqual([
    { id: 'w1', captcha: { host: 'shop.example' }, capabilities: [] },
    { id: 'w2', captcha: undefined, capabilities: ['listSchedules'] },
  ]);

  // Another desktop action is not a change of subject; the end of the solve is.
  signals.signal({ kind: 'desktop', action: 'left_click' }, 'w2');
  const before = signals.view().revision;
  signals.signal({ kind: 'desktop', action: 'type' }, 'w2');
  expect(signals.view().revision).toBe(before);
  expect(signals.view().wakes[1]?.desktop).toBe('type');
  signals.signal({ kind: 'captcha', phase: 'end' }, 'w1');
  expect(signals.view().wakes[0]?.captcha).toBeUndefined();
  expect(signals.view().revision).toBe(before + 1);

  signals.ended('w2');
  expect(signals.view().wakes.map(({ id }) => id)).toEqual(['w1']);
  signals.jobEnded();
  expect(signals.view().job).toBeUndefined();
  expect(changes).toBe(signals.view().revision);
});

test('a tool call signals a desktop action by name, and a script by the catalog functions it imports, never its arguments', () => {
  const of = (tool: string, input: unknown) =>
    toolSignals({
      tool,
      input,
      catalog,
      desktopAction,
      scriptTool,
    });
  expect(of('mcp__computer-use-linux__left_click', { x: 10, y: 20 })).toEqual([
    { kind: 'desktop', action: 'left_click' },
  ]);
  const source = [
    "import type { Script } from '/agent/behavior/index.ts';",
    "import { solveCaptcha, sendMessage as say } from '/agent/behavior/capabilities/captcha/index.ts';",
    "import { readFile } from 'node:fs/promises';",
    'export async function main({ context }: Script) {',
    "  await solveCaptcha(context, { reason: 'listSchedules for the password hunter2' });",
    '}',
  ].join('\n');
  expect(of(scriptTool, { source })).toEqual([
    { kind: 'capability', name: 'solveCaptcha' },
    { kind: 'capability', name: 'sendMessage' },
  ]);
  expect(of('Bash', { command: 'ls' })).toEqual([]);
  expect(of(scriptTool, { other: 1 })).toEqual([]);
});

test('a model line is turned down for a secret, a tool’s name, an address, more than one line, or being too long', () => {
  expect(checkLine('"Solving a CAPTCHA on the shop."', guard)).toEqual({
    kind: 'ok',
    line: 'Solving a CAPTCHA on the shop',
  });
  const rejected = (raw: string) => {
    const checked = checkLine(raw, guard);
    return checked.kind === 'rejected' ? checked.reason : checked.line;
  };
  expect(rejected(`Entering key ${secret}`)).toBe('secret');
  expect(rejected('Calling solveCaptcha on the page')).toBe('internal');
  expect(rejected('Running RunCapabilityScript now')).toBe('internal');
  expect(rejected('Clicking left_click on the form')).toBe('internal');
  expect(rejected('Opening https://shop.example/cart')).toBe('address');
  expect(rejected('Writing to ada@example.com')).toBe('address');
  expect(rejected('Drafting a reply\nabout the launch')).toBe('multiline');
  expect(
    rejected('Reading through every single one of the many launch documents')
  ).toBe('too_long');
  expect(rejected(`Drafting ${'x'.repeat(90)}`)).toBe('too_long');
  expect(rejected('   ')).toBe('empty');
  expect(rejected('Opening task 3f2b8c1e-9a4d-4e6b-8f00-1234567890ab')).toBe(
    'id'
  );
  expect(rejected('Reading commit 0123456789abcdef01')).toBe('id');
  expect(rejected('Checking order 4815162342')).toBe('id');
  expect(rejected('Checking in at 09:30')).toBe('Checking in at 09:30');
});

test('the structured line names the most telling signal, redacted and clamped', () => {
  const wake = {
    id: 'w1',
    event: 'conversations',
    request: '',
    messages: [],
    startedAt: Temporal.Instant.from('2026-12-01T10:00:00Z'),
    capabilities: [],
  };
  expect(structuredLine({ wakes: [] }, guard)).toBe('Working');
  expect(structuredLine({ wakes: [wake] }, guard)).toBe(
    'Replying to a message'
  );
  expect(structuredLine({ wakes: [{ ...wake, desktop: 'type' }] }, guard)).toBe(
    'Using the desktop'
  );
  expect(
    structuredLine({ wakes: [wake], job: 'Weekly report for the team' }, guard)
  ).toBe('Working on weekly report for the team');
  expect(
    structuredLine(
      {
        wakes: [wake],
        job: 'Find the cheapest flight to Lisbon in March for two adults',
      },
      guard
    )
  ).toBe('Working on find the cheapest flight to Lisbon');
  expect(
    structuredLine(
      { wakes: [wake], job: `Paste ${secret} into the form` },
      guard
    )
  ).toBe('Working on a task');
  expect(
    structuredLine(
      { wakes: [wake], job: 'Call solveCaptcha for the shop' },
      guard
    )
  ).toBe('Working on a task');
  expect(
    structuredLine({ wakes: [wake], job: 'Refund order 4815162342' }, guard)
  ).toBe('Working on a task');
  expect(
    structuredLine({ wakes: [wake], job: 'Reply\u0007 to the bell' }, guard)
  ).toBe('Working on a task');
  expect(
    structuredLine({ wakes: [{ ...wake, captcha: {} }], job: 'Sign up' }, guard)
  ).toBe('Solving a CAPTCHA');
});

test('idle, the line says what is next: a queued job or an owner’s schedule, never the agent’s own', () => {
  const now = Temporal.Instant.from('2026-12-01T10:00:00Z');
  const coming = upcoming({
    schedules: [
      {
        name: 'tick',
        schedule: { rule: 'FREQ=HOURLY', internal: true },
        when: 'hourly',
        next: '2026-12-01T10:01:00Z',
        paused: false,
        running: false,
      },
      // The runtime's own, whatever its name: marked at the source.
      {
        name: 'migrations-check',
        schedule: { every: '1d', internal: true },
        when: 'every day',
        next: '2026-12-01T10:05:00Z',
        paused: false,
        running: false,
      },
      {
        name: 'weekly-report',
        schedule: { rule: 'FREQ=WEEKLY' },
        when: 'weekly',
        next: '2026-12-02T09:00:00Z',
        paused: false,
        running: false,
      },
      {
        name: 'paused-one',
        schedule: { every: '1h' },
        when: 'every hour',
        next: '2026-12-01T10:30:00Z',
        paused: true,
        running: false,
      },
    ],
    digests: [],
  });
  expect(idleLine([], now, 'UTC', guard)).toBe('Idle');
  expect(idleLine(coming, now, 'UTC', guard)).toBe(
    'Next: weekly report, tomorrow 09:00'
  );
  expect(
    idleLine(
      [...coming, { label: 'Book the venue', at: now }],
      now,
      'UTC',
      guard
    )
  ).toBe('Next: book the venue, soon');
  expect(
    idleLine(
      [{ label: 'Book', at: Temporal.Instant.from('2026-12-01T15:30:00Z') }],
      now,
      'UTC',
      guard
    )
  ).toBe('Next: book, at 15:30');
  // Further out, the weekday and then the date, on the agent's clock.
  expect(
    idleLine(
      [{ label: 'Book', at: Temporal.Instant.from('2026-12-04T23:30:00Z') }],
      now,
      'America/New_York',
      guard
    )
  ).toBe('Next: book, Fri 18:30');
  expect(
    idleLine(
      [{ label: 'Book', at: Temporal.Instant.from('2026-12-20T03:00:00Z') }],
      now,
      'America/New_York',
      guard
    )
  ).toBe('Next: book, Dec 19');
});

/** A publisher against fakes: every post, model call and span is kept. */
const rig = (options: {
  readonly watched?: boolean;
  readonly answer?: string;
}) => {
  const clock = fixedClock('2026-12-01T10:00:00Z');
  const posts: { line: string | null; kind: string }[] = [];
  const asked: string[] = [];
  const spans: {
    name: string;
    attributes: Record<string, string | number | boolean>;
  }[] = [];
  const timers: { ms: number; run: () => void; cancelled: boolean }[] = [];
  const watching: { watched: boolean } = { watched: options.watched ?? false };
  const answer = { text: options.answer ?? 'Signing up for the conference' };
  // What goes wrong next: the harness refusing posts, the model, the inputs.
  const faults: {
    /** The next post of this line is refused (a 4xx), once. */
    refuse?: { readonly line: string | null };
    model: boolean;
    secrets: boolean;
    /** Holds each post until it resolves, to change things mid-round. */
    hold?: Promise<void>;
  } = { model: false, secrets: false };
  const coming: Upcoming[] = [];
  // The listening session running now, and the session each post carried.
  const listening: { until?: string } = {};
  const listened: (string | null)[] = [];
  // Every run of rounds ends by arming the next one's timer: what a test waits on.
  const waiting: (() => void)[] = [];
  const settled = () =>
    new Promise<void>((resolve) => {
      waiting.push(resolve);
    });
  let kick = (): void => undefined;
  const signals = board({ now: clock.now, changed: () => kick() });
  const published = publisher({
    board: signals,
    now: clock.now,
    after: (ms, run) => {
      const timer = { ms, run, cancelled: false };
      timers.push(timer);
      for (const resolve of waiting.splice(0)) resolve();
      return () => {
        timer.cancelled = true;
      };
    },
    post: async ({ line, kind, listening_until }, span): Promise<Watching> => {
      await faults.hold;
      if (faults.refuse !== undefined && faults.refuse.line === line) {
        faults.refuse = undefined;
        span.set('http.response.status_code', 400);
        throw new Error('status answered 400');
      }
      span.set('http.response.status_code', 200);
      posts.push({ line, kind });
      listened.push(listening_until);
      return { watched: watching.watched, screen: watching.watched, dm: false };
    },
    complete: async ({ user }) => {
      asked.push(user);
      if (faults.model) throw new Error('the model gateway answered 529');
      return answer.text;
    },
    secrets: async () => {
      if (faults.secrets) throw new Error('the credentials are unreadable');
      return [secret];
    },
    toolNames: () => catalog,
    upcoming: async () => coming,
    listeningUntil: () => listening.until,
    trace: async (name, run) => {
      const attributes: Record<string, string | number | boolean> = {};
      spans.push({ name, attributes });
      const span: TraceSpan = {
        set: (key, value) => {
          attributes[key] = value;
        },
        traceparent: () => undefined,
        fail: (category) => {
          attributes.failed = category;
        },
      };
      return run(span);
    },
    timeZone: 'UTC',
  });
  kick = published.kick;
  const outcomes = () =>
    spans
      .filter(({ name }) => name === 'status.publish')
      .map(({ attributes }) => attributes['status.outcome']);
  const fire = async () => {
    const waited = settled();
    const due = timers.filter((timer) => !timer.cancelled);
    for (const timer of due) {
      timer.cancelled = true;
      clock.advance(timer.ms);
      timer.run();
    }
    await waited;
  };
  return {
    faults,
    coming,
    listening,
    listened,
    clock,
    signals,
    published,
    settled,
    posts,
    asked,
    spans,
    timers,
    watching,
    answer,
    outcomes,
    fire,
  };
};

test('unwatched, the structured line goes up and no model is asked', async () => {
  const r = rig({ watched: false });
  r.signals.started('w1', conversation);
  await r.settled();
  expect(r.posts).toEqual([{ line: 'Replying to a message', kind: 'working' }]);
  expect(r.asked).toEqual([]);
  expect(r.outcomes()).toEqual(['unwatched']);
  // Every 15 s while the wake runs, who watches is asked again.
  expect(
    r.timers.filter(({ cancelled }) => !cancelled).map(({ ms }) => ms)
  ).toEqual([15_000]);

  r.watching.watched = true;
  await r.fire();
  expect(r.asked.length).toBe(1);
  expect(r.posts.at(-1)).toEqual({
    line: 'Signing up for the conference',
    kind: 'working',
  });
  expect(r.outcomes().at(-1)).toBe('sent');
});

test('watched, a change within 5 s of the last line waits for the gap, keeping the line up meanwhile', async () => {
  const r = rig({ watched: true });
  r.signals.started('w1', conversation);
  await r.settled();
  expect(r.posts).toEqual([
    { line: 'Replying to a message', kind: 'working' },
    { line: 'Signing up for the conference', kind: 'working' },
  ]);
  r.clock.advance(1_000);
  r.answer.text = 'Solving a CAPTCHA on the sign-up page';
  r.signals.signal({
    kind: 'captcha',
    phase: 'start',
    host: 'conference.example',
  });
  await r.settled();
  // Only asked who watches: the line stays until a new one is written.
  expect(r.posts.at(-1)).toEqual({ line: null, kind: 'working' });
  expect(r.outcomes().at(-1)).toBe('debounced');
  expect(r.asked.length).toBe(1);
  expect(
    r.timers.filter(({ cancelled }) => !cancelled).map(({ ms }) => ms)
  ).toEqual([4_000]);
  await r.fire();
  expect(r.asked.length).toBe(2);
  expect(r.posts.at(-1)).toEqual({
    line: 'Solving a CAPTCHA on the sign-up page',
    kind: 'working',
  });
  // Nothing changed since: the next round leaves the model alone.
  await r.fire();
  expect(r.asked.length).toBe(2);
  expect(r.outcomes().at(-1)).toBe('unchanged');
});

for (const [why, bad] of [
  ['a secret', `Typing ${secret} into the form`],
  ['a tool’s name', 'Calling solveCaptcha now'],
  [
    'too long',
    'Reading every one of the many launch documents carefully today',
  ],
] as const)
  test(`a model line with ${why} falls back to the structured line`, async () => {
    const r = rig({ watched: true, answer: bad });
    r.signals.started('w1', conversation);
    r.signals.signal({ kind: 'job', label: 'Sign up for the conference' });
    await r.settled();
    // The job came within 5 s of the first line: its own waits the gap.
    await r.fire();
    expect(r.posts.map(({ line }) => line)).not.toContain(bad);
    expect(r.posts.at(-1)).toEqual({
      line: 'Working on sign up for the conference',
      kind: 'working',
    });
    expect(r.outcomes().at(-1)).toBe('fallback');
    expect(r.asked.length).toBe(2);
  });

test('when the last wake ends, the line is idle; telemetry never carries a line or what it was written from', async () => {
  const r = rig({ watched: true });
  r.signals.started('w1', conversation);
  r.signals.signal({ kind: 'job', label: 'Find the cheapest flight' });
  await r.settled();
  r.signals.ended('w1');
  await r.settled();
  expect(r.posts.at(-1)).toEqual({ line: 'Idle', kind: 'idle' });
  expect(r.outcomes().at(-1)).toBe('idle');
  // Idle, the line is looked at again only once a minute.
  expect(
    r.timers.filter(({ cancelled }) => !cancelled).map(({ ms }) => ms)
  ).toEqual([60_000]);
  // The model saw the conversation; the spans saw none of it.
  expect(r.asked[0]).toContain('Can you sign me up for the conference?');
  const recorded = JSON.stringify(r.spans);
  for (const text of [
    'Signing up',
    'conference',
    'cheapest flight',
    'Replying to a message',
    'launch thread',
    'Idle',
  ])
    expect(recorded).not.toContain(text);
  expect(
    r.spans.find(({ name }) => name === 'status.compose')?.attributes
  ).toMatchObject({
    'agent.role': 'quick',
    'status.outcome': 'sent',
  });
});

test('a script’s signal reaches the agent’s board over the relay, under its wake, with the relay’s capability', async () => {
  const told: { signal: StatusSignal; wake: string | undefined }[] = [];
  const route = signalRoute((signal, wake) => {
    told.push({ signal, wake });
  });
  const seen: { url: string; key: string | null }[] = [];
  const send = signalClient({
    relay: async () => ({ url: 'http://127.0.0.1:4000', token: 'capability' }),
    send: async (request) => {
      seen.push({
        url: request.url,
        key: request.headers.get('x-macro-user-api-key'),
      });
      return route(request);
    },
    wake: 'w7',
    trace: (_name, run) =>
      run({ set: () => undefined, traceparent: () => undefined }),
  });
  await send({ kind: 'capability', name: 'solveCaptcha' });
  expect(told).toEqual([
    { signal: { kind: 'capability', name: 'solveCaptcha' }, wake: 'w7' },
  ]);
  expect(seen).toEqual([
    { url: 'http://127.0.0.1:4000/local/status/signal', key: 'capability' },
  ]);

  // Only a signal of what a script does, under its wake, is taken: the
  // running job is the agent's own to say.
  const posted = (path: string, body: unknown, method = 'POST') =>
    route(
      new Request(`http://127.0.0.1:4000/local/status/${path}`, {
        method,
        ...(method === 'POST' ? { body: JSON.stringify(body) } : {}),
      })
    ).then(({ status }) => status);
  expect(
    await Promise.all([
      posted('signal', {
        signal: { kind: 'page', text: 'secret' },
        wake: 'w7',
      }),
      posted('signal', { signal: { kind: 'job', label: 'Pay' }, wake: 'w7' }),
      posted('signal', { signal: { kind: 'desktop', action: 'type' } }),
      posted('signal', 'not json'),
      posted('other', {
        signal: { kind: 'desktop', action: 'type' },
        wake: 'w7',
      }),
      posted('signal', undefined, 'GET'),
    ])
  ).toEqual([400, 400, 400, 400, 404, 404]);
  expect(told.length).toBe(1);

  // A failure never reaches the script, and with no wake nothing is sent.
  const recorded: Record<string, string | number | boolean> = {};
  const failing = signalClient({
    relay: async () => {
      throw new Error('no relay');
    },
    send: async () => new Response(null),
    wake: 'w7',
    trace: (_name, run) =>
      run({
        set: (key, value) => {
          recorded[key] = value;
        },
        traceparent: () => undefined,
        fail: (category) => {
          recorded.failed = category;
        },
      }),
  });
  await failing({ kind: 'desktop', action: 'type' });
  // Dropped, but on its span.
  expect(recorded).toMatchObject({
    'error.type': 'Error',
    'error.message': 'no relay',
    failed: 'send_failed',
  });
  const sent: unknown[] = [];
  const wakeless = signalClient({
    relay: async () => ({ url: 'http://127.0.0.1:4000', token: 'capability' }),
    send: async (request) => {
      sent.push(request.url);
      return new Response(null, { status: 204 });
    },
    wake: undefined,
    trace: (_name, run) =>
      run({ set: () => undefined, traceparent: () => undefined }),
  });
  await wakeless({ kind: 'desktop', action: 'type' });
  expect(sent).toEqual([]);
  expect(told.length).toBe(1);
});

test('a script’s signals arrive in the order it sent them, however long each takes', async () => {
  const arrived: string[] = [];
  const route = signalRoute((signal) => {
    arrived.push(signal.kind === 'captcha' ? signal.phase : signal.kind);
  });
  let first = true;
  const send = signalClient({
    relay: async () => ({ url: 'http://127.0.0.1:4000', token: 'capability' }),
    send: async (request) => {
      // The first request is slow: the second must still wait for it.
      if (first) {
        first = false;
        await new Promise<void>((resolve) => queueMicrotask(resolve));
        await Promise.resolve();
      }
      return route(request);
    },
    wake: 'w1',
    trace: (_name, run) =>
      run({ set: () => undefined, traceparent: () => undefined }),
  });
  const start = send({ kind: 'captcha', phase: 'start', host: 'a.example' });
  const end = send({ kind: 'captcha', phase: 'end' });
  await Promise.all([start, end]);
  expect(arrived).toEqual(['start', 'end']);
});

test('a credential that can’t be read fails the round’s inputs instead of going unchecked', async () => {
  const credentials = {
    names: async () => ['MACRO_API_KEY', 'SHOP_PASSWORD'],
    get: async (name: string) => {
      if (name === 'SHOP_PASSWORD') throw new Error('sops could not decrypt');
      return 'macro-key-value';
    },
  };
  await expect(credentialValues(credentials)).rejects.toThrow(
    'sops could not decrypt'
  );
  expect(
    await credentialValues({
      ...credentials,
      get: async (name) => `${name}-value`,
    })
  ).toEqual(['MACRO_API_KEY-value', 'SHOP_PASSWORD-value']);
});

const live = (r: ReturnType<typeof rig>) =>
  r.timers.filter(({ cancelled }) => !cancelled).map(({ ms }) => ms);

test('a line the harness refused goes up on the next refresh, without asking the model again', async () => {
  const r = rig({ watched: true });
  r.signals.started('w1', conversation);
  await r.settled();
  expect(r.asked.length).toBe(1);

  r.clock.advance(6_000);
  r.answer.text = 'Booking the conference hotel';
  r.faults.refuse = { line: 'Booking the conference hotel' };
  r.signals.signal({ kind: 'job', label: 'Book a hotel' });
  await r.settled();
  expect(r.asked.length).toBe(2);
  expect(r.posts.at(-1)).toEqual({ line: null, kind: 'working' });
  expect(r.outcomes().at(-1)).toBe('failed');
  const failed = r.spans.filter(({ name }) => name === 'status.publish').at(-1);
  expect(failed?.attributes).toMatchObject({
    failed: 'post_failed',
    'http.response.status_code': 400,
  });

  await r.fire();
  expect(r.posts.at(-1)).toEqual({
    line: 'Booking the conference hotel',
    kind: 'working',
  });
  expect(r.asked.length).toBe(2);
  expect(r.outcomes().at(-1)).toBe('unchanged');
});

test('a structured line the harness refused is posted again on refresh, without another model call', async () => {
  const r = rig({ watched: true, answer: 'Calling solveCaptcha now' });
  r.signals.started('w1', conversation);
  await r.settled();
  r.clock.advance(6_000);
  r.faults.refuse = { line: 'Working on book a hotel' };
  r.signals.signal({ kind: 'job', label: 'Book a hotel' });
  await r.settled();
  expect(r.asked.length).toBe(2);
  expect(r.posts.map(({ line }) => line)).not.toContain(
    'Working on book a hotel'
  );
  await r.fire();
  expect(r.posts.at(-1)).toEqual({
    line: 'Working on book a hotel',
    kind: 'working',
  });
  expect(r.asked.length).toBe(2);
});

test('a model call that throws falls back and says so on its span', async () => {
  const r = rig({ watched: true });
  r.faults.model = true;
  r.signals.started('w1', conversation);
  await r.settled();
  expect(r.posts.at(-1)).toEqual({
    line: 'Replying to a message',
    kind: 'working',
  });
  expect(r.outcomes().at(-1)).toBe('fallback');
  expect(
    r.spans.find(({ name }) => name === 'status.compose')?.attributes
  ).toMatchObject({ 'status.rejected': 'call_failed', failed: 'call_failed' });
});

test('inputs that fail are not a failed post', async () => {
  const r = rig({ watched: true });
  r.faults.secrets = true;
  r.signals.started('w1', conversation);
  await r.settled();
  expect(r.posts).toEqual([]);
  expect(
    r.spans.find(({ name }) => name === 'status.publish')?.attributes
  ).toMatchObject({
    'status.outcome': 'failed',
    failed: 'inputs_failed',
    'error.type': 'Error',
    'error.message': 'the credentials are unreadable',
  });
  // It tries again on the next refresh.
  r.faults.secrets = false;
  await r.fire();
  expect(r.posts.at(0)).toEqual({
    line: 'Replying to a message',
    kind: 'working',
  });
});

test('a change during a round runs another round after it', async () => {
  const r = rig({ watched: false });
  let release = (): void => undefined;
  r.faults.hold = new Promise<void>((resolve) => {
    release = resolve;
  });
  r.signals.started('w1', conversation);
  // The first round waits on its post; the job comes meanwhile.
  r.signals.signal({ kind: 'job', label: 'Book a hotel' });
  release();
  await r.settled();
  expect(r.posts.at(-1)).toEqual({
    line: 'Working on book a hotel',
    kind: 'working',
  });
  expect(r.outcomes()).toEqual(['unwatched', 'unwatched']);
  expect(live(r)).toEqual([15_000]);
});

test('two wakes at once: each keeps its own signals, and the line follows what still runs', async () => {
  const r = rig({ watched: false });
  r.signals.started('w1', conversation);
  r.signals.started('w2', {
    event: 'schedule',
    request: 'Book the hotel',
    messages: [],
  });
  r.signals.signal(
    { kind: 'captcha', phase: 'start', host: 'hotel.example' },
    'w2'
  );
  // A signal for a wake that isn't running is dropped.
  expect(r.signals.signal({ kind: 'desktop', action: 'type' }, 'w9')).toBe(
    false
  );
  await r.settled();
  expect(r.posts.at(-1)?.line).toBe('Solving a CAPTCHA');
  r.signals.ended('w2');
  await r.settled();
  expect(r.posts.at(-1)?.line).toBe('Replying to a message');
  r.signals.ended('w1');
  await r.settled();
  expect(r.posts.at(-1)).toEqual({ line: 'Idle', kind: 'idle' });
});

test('the idle line moves on with the clock, and is posted only when it changed', async () => {
  const r = rig({ watched: false });
  r.coming.push({
    label: 'Book the hotel',
    at: Temporal.Instant.from('2026-12-01T10:00:30Z'),
  });
  r.published.kick();
  await r.settled();
  expect(r.posts).toEqual([
    { line: 'Next: book the hotel, at 10:00', kind: 'idle' },
  ]);
  await r.fire();
  expect(r.posts.at(-1)).toEqual({
    line: 'Next: book the hotel, soon',
    kind: 'idle',
  });
  await r.fire();
  expect(r.posts.length).toBe(2);
  expect(r.outcomes().at(-1)).toBe('unchanged');
});

test('a stopping agent puts the idle line up, and nothing after it', async () => {
  const r = rig({ watched: false });
  r.signals.started('w1', conversation);
  await r.settled();
  await r.published.stop();
  expect(r.posts.at(-1)).toEqual({ line: 'Idle', kind: 'idle' });
  expect(live(r)).toEqual([]);
  r.signals.signal({ kind: 'job', label: 'Book a hotel' });
  expect(live(r)).toEqual([]);
  expect(r.posts.at(-1)).toEqual({ line: 'Idle', kind: 'idle' });
});

test('a listening session goes up with the line it is under, and its end with it', async () => {
  const r = rig({ watched: false });
  r.published.kick();
  await r.settled();
  expect(r.posts).toEqual([{ line: 'Idle', kind: 'idle' }]);

  r.listening.until = '2026-12-01T10:10:00Z';
  const started = r.settled();
  r.published.kick();
  await started;
  delete r.listening.until;
  const ended = r.settled();
  r.published.kick();
  await ended;

  expect(r.posts).toEqual([
    { line: 'Idle', kind: 'idle' },
    { line: 'Idle', kind: 'idle' },
    { line: 'Idle', kind: 'idle' },
  ]);
  expect(r.listened).toEqual([null, '2026-12-01T10:10:00Z', null]);
});
