import { expect, test } from 'bun:test';
import { behavior, serve } from '@macro-inc/muppet/core/behavior';
import { lifecycle } from '@macro-inc/muppet/core/hook';
import type { LoggedEvent } from '@macro-inc/sdk/generated/agent-harness';
import { fakeContext } from '../../../../testing/context.ts';
import type { Trace } from '../../../agent/trace.ts';
import type { MailNotice } from '../../../capabilities/mailbox/arrivals.ts';
import { teammateEventsSources } from '../../sources/teammate-events.ts';
import { handledBy, teammateEventsHandlers } from '../teammate-events.ts';

const traceparent = '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01';
const mailTrace = '00-1af7651916cd43dd8448eb211c80319c-c7ad6b7169203331-01';

const base = {
  occurredAt: '2026-12-06T09:59:58Z',
  traceparent: null,
} as const;

const events: readonly LoggedEvent[] = [
  {
    ...base,
    id: 'e1',
    seq: 1,
    traceparent,
    kind: 'message.posted',
    payload: { channelId: 'c1', messageId: 'm1' },
  },
  {
    ...base,
    id: 'e2',
    seq: 2,
    traceparent: mailTrace,
    kind: 'mail.received',
    payload: { providerMailboxId: 'b1', messageId: 'x1' },
  },
  {
    ...base,
    id: 'e3',
    seq: 3,
    kind: 'computer.control_taken',
    payload: { driveId: 'd1' },
  },
  {
    ...base,
    id: 'e5',
    seq: 5,
    kind: 'computer.control_returned',
    payload: { driveId: 'd1' },
  },
  {
    ...base,
    id: 'e6',
    seq: 6,
    kind: 'usage.restored',
    payload: { pauseId: 'p1' },
  },
  {
    ...base,
    id: 'e7',
    seq: 7,
    kind: 'events.overflowed',
    payload: { fromSeq: 7 },
  },
];

test('each kind names the area it is for', () => {
  expect(events.map(handledBy)).toEqual([
    'chat',
    'mailbox',
    'screen',
    'screen',
    'budget',
    'resync',
  ]);
});

test('the teammate events source reads the log through the SDK, delivers each event in its trace, catches the mailbox up for mail, and acks it', async () => {
  const spans: { name: string; parent?: string; [key: string]: unknown }[] = [];
  const trace: Trace = async (name, run, parent) => {
    const span: (typeof spans)[number] = {
      name,
      ...(parent === undefined ? {} : { parent }),
    };
    spans.push(span);
    return run({
      set: (key, value) => {
        span[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  const reads: { after?: number; waitSeconds?: number }[] = [];
  const acks: number[] = [];
  const allAcked = Promise.withResolvers<void>();
  const readAgain = Promise.withResolvers<void>();
  const context = fakeContext({ start: '2026-12-06T10:00:00Z', trace });
  const me = {
    teammateEvents: async (options: {
      after?: number;
      waitSeconds?: number;
    }) => {
      reads.push(options);
      if (reads.length === 1) return [...events];
      // Nothing more: the long poll never answers.
      readAgain.resolve();
      return new Promise<never>(() => {});
    },
    ackTeammateEvents: async (seq: number) => {
      acks.push(seq);
      if (seq === 7) allAcked.resolve();
      return seq;
    },
  };
  const sources = teammateEventsSources({
    ...context,
    macro: async () => ({ me }),
  });
  const mailNotices: MailNotice[] = [];
  const agent = behavior()
    .decorate({
      ...context,
      mailReceived: async (notice: MailNotice) => {
        mailNotices.push(notice);
      },
    })
    .use(teammateEventsHandlers(sources))
    .on(
      (sources) => sources.hooks.failed,
      async () => {}
    );
  void serve(agent, lifecycle(), {
    accept: async () => {},
    wakeFor: async () => ({ kind: 'done', reply: '' }),
  });
  await Promise.all([allAcked.promise, readAgain.promise]);

  expect(reads[0]).toEqual({ after: undefined, waitSeconds: 30 });
  expect(reads[1]).toEqual({ after: 7, waitSeconds: 30 });
  expect(
    spans
      .filter(({ name }) => name === 'teammate.event.deliver')
      .map(({ parent, ...span }) => ({
        seq: span['teammate.event.seq'],
        kind: span['teammate.event.kind'],
        parent,
      }))
  ).toEqual([
    { seq: 1, kind: 'message.posted', parent: traceparent },
    { seq: 2, kind: 'mail.received', parent: mailTrace },
    { seq: 3, kind: 'computer.control_taken', parent: undefined },
    { seq: 5, kind: 'computer.control_returned', parent: undefined },
    { seq: 6, kind: 'usage.restored', parent: undefined },
    { seq: 7, kind: 'events.overflowed', parent: undefined },
  ]);
  const ackSpans = spans.filter(({ name }) => name === 'teammate.event.ack');
  expect(ackSpans.at(-1)).toEqual({
    name: 'teammate.event.ack',
    'teammate.event.seq': 7,
    'teammate.event.lag_ms': 2_000,
  });
  expect(acks.at(-1)).toBe(7);
  expect(mailNotices).toEqual([{ messageId: 'x1', traceparent: mailTrace }]);
  expect(
    JSON.parse(
      context.files.files.get('/agent/state/run/server-events/cursor.json') ??
        'null'
    )
  ).toEqual({ seq: 7, id: 'e7', occurredAt: base.occurredAt });
  const logged = (
    context.files.files.get('/agent/state/log/teammate-events.jsonl') ?? ''
  )
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line));
  expect(logged.map(({ event, seq }) => ({ event, seq }))).toEqual(
    events.map(({ kind, seq }) => ({ event: kind, seq }))
  );
});
