import { expect, test } from 'bun:test';
import { fixedClock, memoryDisk } from '../../../context/test/fakes.ts';
import { mailArrived } from '../../../events/handlers/mailbox.ts';
import type { Receipt } from '../../chat/receipts.ts';
import { readBehavior } from '../../settings/registry.ts';
import { catchUp, incomingMail, mailLedger } from '../arrivals.ts';
import type { Arrival, MailArrivals, Recorded } from '../macro.ts';

const ledgerFile = 'state/run/mailbox/handled.json';
const serverTrace = '00-0123456789abcdef0123456789abcdef-0123456789abcdef-01';

const arrival: Arrival = {
  messageId: 'in-new',
  receivedAt: '2026-12-01T10:10:00Z',
  injectionRisk: 'low',
  expected: undefined,
  traceparent: serverTrace,
};

const ownerDm = 'dm-owner';

/**
 * A mail turn's context over a real ledger on a memory disk; the wake and
 * the trace are recorded. Each wake is `wake-<n>` and files `sent` as its
 * receipts; the wake ends saying `said`. `behavior` is the agent's
 * `config/behavior.json`.
 */
const rig = (
  disk = memoryDisk(),
  {
    sent = [],
    said = 'read it',
    behavior,
    wakeFails = false,
    ownerUnreachable = false,
  }: {
    readonly sent?: readonly Receipt[];
    readonly said?: string;
    readonly behavior?: string;
    /** The wake fails instead of ending `said`. */
    readonly wakeFails?: boolean;
    /** Every DM to the owner fails. */
    readonly ownerUnreachable?: boolean;
  } = {}
) => {
  const clock = fixedClock('2026-12-01T10:10:05Z');
  const wakes: string[] = [];
  const told: string[] = [];
  const receipts = new Map<string, readonly Receipt[]>();
  /** The latest wake: the turn's, as the agent's registry joins a wake to its arrival. */
  let latest: string | undefined;
  const spans: {
    name: string;
    parent: string | undefined;
    attributes: Record<string, string | number | boolean>;
  }[] = [];
  const context = {
    mailLedger: mailLedger({ file: ledgerFile, disk }),
    log: { event: async () => undefined },
    clock,
    trace: async <Value>(
      name: string,
      run: (span: {
        set: (key: string, value: string | number | boolean) => void;
        traceparent: () => string | undefined;
      }) => Promise<Value>,
      parent?: string
    ): Promise<Value> => {
      const attributes: Record<string, string | number | boolean> = {};
      spans.push({ name, parent, attributes });
      return run({
        set: (key, value) => {
          attributes[key] = value;
        },
        traceparent: () => undefined,
      });
    },
    wake: async (request: string) => {
      wakes.push(request);
      const id = `wake-${wakes.length}`;
      receipts.set(id, sent);
      latest = id;
      return wakeFails
        ? { kind: 'failed' as const, error: 'model unavailable' }
        : { kind: 'done' as const, reply: said };
    },
    tellOwner: async (text: string) => {
      if (ownerUnreachable) throw new Error('chat unavailable');
      told.push(text);
    },
    ownerDm: async () => ownerDm,
    receipts: {
      of: async (wakeId: string) => receipts.get(wakeId) ?? [],
      clear: async (wakeId: string) => {
        receipts.delete(wakeId);
      },
    },
    wakes: {
      of: () => latest,
    },
    behaviorSettings: {
      read: () =>
        readBehavior({
          read: async (path) =>
            path === '/agent/config/behavior.json' ? behavior : undefined,
          root: '/agent',
        }),
    },
  };
  return { context, wakes, told, spans, disk, receipts };
};

test('mail rated a high injection risk wakes no model and tells the owner what was screened out and why', async () => {
  const { context, wakes, told, spans, disk } = rig();
  const started = await mailArrived(
    { ...arrival, messageId: 'in-risky', injectionRisk: 'high' },
    context
  );
  await started?.turn;
  expect(wakes).toEqual([]);
  expect(told).toEqual([
    "An email to my mailbox was rated a high prompt-injection risk by the mail\nprovider, so I didn't open it or act on it. It's in my Mail if you want to\nlook at it.",
  ]);
  expect(spans).toEqual([
    {
      name: 'mailbox.turn',
      parent: serverTrace,
      attributes: {
        'mailbox.message_id': 'in-risky',
        'mailbox.injection_risk': 'high',
        'mailbox.turn.caught_up': false,
        'mailbox.turn.queued_ms': 5_000,
        'mailbox.turn.result': 'told_owner',
        'mailbox.turn.notice': 'sent',
      },
    },
  ]);
  expect(JSON.parse(disk.files.get(ledgerFile) ?? '{}')).toEqual({
    ids: ['in-risky'],
  });
});

test("one arrival is one turn, in the server's trace, told the message id and nothing the mail says", async () => {
  const { context, wakes, spans, disk } = rig();
  const started = await mailArrived(arrival, context);
  await started?.turn;
  expect(wakes).toHaveLength(1);
  expect(wakes[0]).toContain('in-new');
  expect(wakes[0]).toContain("readMyEmail({ messageId: 'in-new' })");
  for (const content of ['Lunch?', 'person@example.org', 'Free on Friday?'])
    expect(wakes[0]).not.toContain(content);
  expect(spans).toEqual([
    {
      name: 'mailbox.turn',
      parent: serverTrace,
      attributes: {
        'mailbox.message_id': 'in-new',
        'mailbox.injection_risk': 'low',
        'mailbox.turn.caught_up': false,
        'mailbox.turn.queued_ms': 5_000,
        'mailbox.turn.outcome': 'done',
        'mailbox.turn.result': 'done',
        'mailbox.turn.unanswered': true,
        'mailbox.turn.told_owner': true,
        'mailbox.turn.notice': 'sent',
      },
    },
  ]);
  expect(JSON.parse(disk.files.get(ledgerFile) ?? '{}')).toEqual({
    ids: ['in-new'],
  });
});

test('a turn that replied by email tells the owner nothing, and forgets its receipts', async () => {
  const { context, told, spans, receipts } = rig(memoryDisk(), {
    sent: [
      {
        kind: 'email',
        channelId: 'email',
        messageId: 'reply-1',
        at: '2026-12-01T10:10:09Z',
      },
    ],
    said: 'Replied with the word they asked for.',
  });
  await (await mailArrived(arrival, context))?.turn;
  expect(told).toEqual([]);
  expect(spans[0]?.attributes['mailbox.turn.told_owner']).toBe(false);
  expect([...receipts.keys()]).toEqual([]);
});

test('a turn that told the owner itself gets no second DM', async () => {
  const { context, told } = rig(memoryDisk(), {
    sent: [
      {
        kind: 'post',
        channelId: ownerDm,
        messageId: 'dm-1',
        at: '2026-12-01T10:10:09Z',
      },
    ],
  });
  await (await mailArrived(arrival, context))?.turn;
  expect(told).toEqual([]);
});

test('a turn that asked its owner on an approval card gets no second DM about the same mail', async () => {
  const { context, told, spans } = rig(memoryDisk(), {
    sent: [
      {
        kind: 'approval',
        channelId: ownerDm,
        messageId: 'request-1',
        at: '2026-12-01T10:10:09Z',
      },
    ],
    said: 'Asked my owner before confirming the sign-up.',
  });
  await (await mailArrived(arrival, context))?.turn;
  expect(told).toEqual([]);
  expect(spans[0]?.attributes['mailbox.turn.unanswered']).toBe(false);
});

test("what the owner is told of mail names no message id, even where the agent's own words did", async () => {
  const messageId = '710e2d63-5b1f-4c3e-9a40-7f2d8c1e6b55';
  for (const [said, shown] of [
    [
      `Message \`${messageId}\` is a newsletter; I left it.`,
      'This email is a newsletter; I left it.',
    ],
    [
      `I left ${messageId}: it asked for nothing.`,
      'I left this email: it asked for nothing.',
    ],
  ] as const) {
    const { context, told } = rig(memoryDisk(), { said });
    await (await mailArrived({ ...arrival, messageId }, context))?.turn;
    expect(told).toEqual([
      `An email came in to my mailbox and I didn't reply.\n${shown}`,
    ]);
  }
  for (const options of [{ wakeFails: true }, {}]) {
    const { context, told } = rig(memoryDisk(), options);
    const mail = options.wakeFails
      ? { ...arrival, messageId }
      : { ...arrival, messageId, injectionRisk: 'high' as const };
    await (await mailArrived(mail, context))?.turn;
    expect(told).toHaveLength(1);
    expect(told[0]).not.toContain(messageId);
  }
});

test('a turn that answered nobody tells the owner what it made of the mail, not what the mail says', async () => {
  const { context, told } = rig(memoryDisk(), {
    sent: [
      {
        kind: 'post',
        channelId: 'some-other-channel',
        messageId: 'post-1',
        at: '2026-12-01T10:10:09Z',
      },
    ],
    said: 'I left it: it asked for nothing you need.',
  });
  await (await mailArrived(arrival, context))?.turn;
  expect(told).toEqual([
    "An email came in to my mailbox and I didn't reply.\nI left it: it asked for nothing you need.",
  ]);
});

test('with reportUnansweredMail off, a turn that answered nobody ends without a DM to the owner', async () => {
  const { context, told, spans } = rig(memoryDisk(), {
    said: 'I left it: it asked for nothing you need.',
    behavior: '{ "reportUnansweredMail": false }',
  });
  await (await mailArrived(arrival, context))?.turn;
  expect(told).toEqual([]);
  expect(spans[0]?.attributes['mailbox.turn.unanswered']).toBe(true);
  expect(spans[0]?.attributes['mailbox.turn.told_owner']).toBe(false);
});

test('a turn that ended with no words still tells the owner', async () => {
  const { context, told } = rig(memoryDisk(), { said: '  ' });
  await (await mailArrived(arrival, context))?.turn;
  expect(told).toEqual([
    "An email came in to my mailbox and I didn't reply.\nI had nothing to add.",
  ]);
});

test('a turn that failed tells the owner it failed, and the mail is handled', async () => {
  const { context, told, spans, disk } = rig(memoryDisk(), { wakeFails: true });
  await (await mailArrived(arrival, context))?.turn;
  expect(told).toEqual([
    "An email came in to my mailbox, but my run for it failed, so I may not have\nread or answered it. It's in my Mail if you want to look at it.",
  ]);
  expect(spans[0]?.attributes['mailbox.turn.result']).toBe('failed');
  expect(spans[0]?.attributes['mailbox.turn.notice']).toBe('sent');
  expect(JSON.parse(disk.files.get(ledgerFile) ?? '{}')).toEqual({
    ids: ['in-new'],
  });
});

test('mail whose owner notice could not be sent stays unhandled, so the next catch-up takes it again', async () => {
  for (const options of [
    { wakeFails: true, ownerUnreachable: true },
    { ownerUnreachable: true },
  ]) {
    const risky = {
      ...arrival,
      messageId: 'in-risky',
      injectionRisk: 'high' as const,
    };
    const mail = options.wakeFails ? arrival : risky;
    const { context, spans, disk } = rig(memoryDisk(), options);
    await (await mailArrived(mail, context))?.turn;
    expect(spans[0]?.attributes['mailbox.turn.notice']).toBe('failed');
    expect(disk.files.get(ledgerFile)).toBeUndefined();
    expect(context.mailLedger.claimed(mail.messageId)).toBe(false);
    expect(await context.mailLedger.claim(mail.messageId)).toBe(true);
  }
});

test('the same message arriving again never wakes twice: while its turn runs, after it, or after a restart', async () => {
  const { context, wakes, disk } = rig();
  const first = await mailArrived(arrival, context);
  expect(await mailArrived(arrival, context)).toBeUndefined();
  await first?.turn;
  expect(await mailArrived(arrival, context)).toBeUndefined();
  const restarted = rig(disk);
  expect(await mailArrived(arrival, restarted.context)).toBeUndefined();
  expect(wakes).toHaveLength(1);
  expect(restarted.wakes).toEqual([]);
});

/** What Macro recorded: `m1` to `m<count>`, under events `e1` to `e<count>`, oldest first. */
const recorded = (count: number): readonly Recorded[] =>
  Array.from({ length: count }, (_, index) => ({
    eventId: `e${index + 1}`,
    arrival: {
      messageId: `m${index + 1}`,
      receivedAt: '2026-12-01T10:00:00Z',
      injectionRisk: 'none' as const,
      expected: undefined,
      traceparent: undefined,
    },
  }));

/** Macro's arrivals over `all`, 50 a page, recording each `after` asked for. */
const macroArrivals = (all: readonly Recorded[]) => {
  const asked: (string | undefined)[] = [];
  const arrivals: MailArrivals = async (after) => {
    asked.push(after);
    const from =
      after === undefined
        ? 0
        : all.findIndex(({ eventId }) => eventId === after) + 1;
    return all.slice(from, from + 50);
  };
  return { arrivals, asked };
};

const ids = (arrivals: readonly Arrival[]) =>
  arrivals.map(({ messageId }) => messageId);

test('catching up wakes exactly the arrivals after the cursor not yet handled, and resumes from the cursor', async () => {
  const disk = memoryDisk({
    [ledgerFile]: JSON.stringify({ ids: ['m2'], cursor: 'e1' }),
  });
  const ledger = mailLedger({ file: ledgerFile, disk });
  const { arrivals, asked } = macroArrivals(recorded(4));

  expect(ids(await catchUp({ arrivals, ledger }))).toEqual(['m3', 'm4']);
  expect(asked).toEqual(['e1']);
  // Past m2, which was handled; not past m3, whose turn hasn't ended.
  expect((await ledger.read()).cursor).toBe('e2');

  // Their turns end; the next catch-up resumes after e2 and wakes for nothing.
  await ledger.done('m3');
  await ledger.done('m4');
  expect(await catchUp({ arrivals, ledger })).toEqual([]);
  expect(asked).toEqual(['e1', 'e2']);
  expect((await ledger.read()).cursor).toBe('e4');
  expect(await catchUp({ arrivals, ledger })).toEqual([]);
  expect(asked).toEqual(['e1', 'e2', 'e4']);
});

test('catching up keeps the domain an arrival was expected from, and none on mail that woke anyway', async () => {
  const disk = memoryDisk({
    [ledgerFile]: JSON.stringify({ ids: [], cursor: 'e1' }),
  });
  const ledger = mailLedger({ file: ledgerFile, disk });
  const [first, plain, code] = recorded(3);
  if (first === undefined || plain === undefined || code === undefined)
    throw new Error('three recorded');
  const { arrivals } = macroArrivals([
    first,
    plain,
    {
      eventId: code.eventId,
      arrival: { ...code.arrival, expected: { fromDomain: 'example.com' } },
    },
  ]);

  expect(
    (await catchUp({ arrivals, ledger })).map(({ messageId, expected }) => ({
      messageId,
      expected,
    }))
  ).toEqual([
    { messageId: 'm2', expected: undefined },
    { messageId: 'm3', expected: { fromDomain: 'example.com' } },
  ]);
});

test('catching up pages through every arrival until a short page', async () => {
  const disk = memoryDisk({
    [ledgerFile]: JSON.stringify({ ids: [], cursor: 'e1' }),
  });
  const ledger = mailLedger({ file: ledgerFile, disk });
  const { arrivals, asked } = macroArrivals(recorded(61));
  const found = await catchUp({ arrivals, ledger });
  expect(found).toHaveLength(60);
  expect(found.at(0)?.messageId).toBe('m2');
  expect(found.at(-1)?.messageId).toBe('m61');
  expect(asked).toEqual(['e1', 'e51']);
});

test('the first catch-up ever wakes for none of what Macro kept, and resumes after it', async () => {
  const disk = memoryDisk();
  const ledger = mailLedger({ file: ledgerFile, disk });
  const all = recorded(3);
  const { arrivals, asked } = macroArrivals(all);
  expect(await catchUp({ arrivals, ledger })).toEqual([]);
  expect(asked).toEqual([undefined]);
  expect(JSON.parse(disk.files.get(ledgerFile) ?? '{}')).toEqual({
    ids: [],
    cursor: 'e3',
  });
});

test('after an empty first catch-up, mail recorded while the stream was down wakes at the next reopen', async () => {
  const disk = memoryDisk();
  const ledger = mailLedger({ file: ledgerFile, disk });
  const all: Recorded[] = [];
  const { arrivals } = macroArrivals(all);
  expect(await catchUp({ arrivals, ledger })).toEqual([]);

  // The stream drops; two messages arrive before it reopens.
  all.push(...recorded(2));
  expect(ids(await catchUp({ arrivals, ledger }))).toEqual(['m1', 'm2']);
});

const trace = (span: string) =>
  `00-0123456789abcdef0123456789abcdef-${span.padStart(16, '0')}-01`;

test("the same arrivals and server events make the same turns: one per message, each in its event's trace, repeats and replays waking nothing", async () => {
  const disk = memoryDisk({
    [ledgerFile]: JSON.stringify({ ids: ['m1'], cursor: 'e1' }),
  });
  const ledger = mailLedger({ file: ledgerFile, disk });
  const all: Recorded[] = [...recorded(1)];
  const { arrivals } = macroArrivals(all);
  const failures: unknown[] = [];
  const incoming = incomingMail({
    arrivals,
    ledger,
    failed: (error) => void failures.push(error),
  });
  const stream = incoming.arrivals[Symbol.asyncIterator]();
  const { context, wakes, told, spans } = rig(disk, {
    behavior: '{ "reportUnansweredMail": false }',
  });
  const turnContext = { ...context, mailLedger: ledger };
  /** Takes the next `count` arrivals off the stream and runs each one's turn to its end. */
  const run = async (count: number) => {
    for (let index = 0; index < count; index += 1) {
      const { value } = await stream.next();
      await (await mailArrived(value, turnContext))?.turn;
    }
  };
  /** Records `m<n>` in Macro, as its webhook does with its event. */
  const record = (number: number, injectionRisk: Arrival['injectionRisk']) => {
    const made = recorded(number)[number - 1];
    if (made === undefined) throw new Error(`m${number} recorded`);
    all.push({ ...made, arrival: { ...made.arrival, injectionRisk } });
  };

  // At start the log replays m1's event, handled before: nothing to wake for.
  await incoming.received({ messageId: 'm1', traceparent: trace('1') });
  // Mail arrives: its event catches up, and its turn joins the event's trace.
  record(2, 'none');
  await incoming.received({ messageId: 'm2', traceparent: trace('2') });
  await run(1);
  // Two more, one screened out as a high risk; the first event finds both.
  record(3, 'high');
  record(4, 'none');
  await incoming.received({ messageId: 'm3', traceparent: trace('3') });
  await run(2);
  // m4's own event, a redelivered m2 event and a replay of m3 find nothing new.
  await incoming.received({ messageId: 'm4', traceparent: trace('4') });
  await incoming.received({ messageId: 'm2', traceparent: trace('2') });
  await incoming.received({ messageId: 'm3', traceparent: trace('3') });

  expect(failures).toEqual([]);
  expect(wakes.map((wake) => wake.match(/`(m\d)`/)?.[1])).toEqual(['m2', 'm4']);
  expect(told).toEqual([
    "An email to my mailbox was rated a high prompt-injection risk by the mail\nprovider, so I didn't open it or act on it. It's in my Mail if you want to\nlook at it.",
  ]);
  expect(
    spans.map(({ attributes, parent }) => ({
      message: attributes['mailbox.message_id'],
      parent,
      caughtUp: attributes['mailbox.turn.caught_up'],
    }))
  ).toEqual([
    { message: 'm2', parent: trace('2'), caughtUp: false },
    { message: 'm3', parent: trace('3'), caughtUp: false },
    // Found by m3's event: its own event came after its turn.
    { message: 'm4', parent: undefined, caughtUp: true },
  ]);
  expect(await ledger.read()).toEqual({
    ids: new Set(['m1', 'm2', 'm3', 'm4']),
    cursor: 'e4',
    started: true,
  });
});

test('the first catch-up ever runs before any server event: mail Macro kept before it wakes nothing, mail recorded after it wakes once', async () => {
  const disk = memoryDisk();
  const ledger = mailLedger({ file: ledgerFile, disk });
  const all: Recorded[] = [...recorded(1)];
  const { arrivals, asked } = macroArrivals(all);
  const incoming = incomingMail({ arrivals, ledger, failed: () => undefined });
  const stream = incoming.arrivals[Symbol.asyncIterator]();

  // The log replays m1's event from before this computer kept a ledger.
  await incoming.received({ messageId: 'm1', traceparent: trace('1') });
  expect(asked).toEqual([undefined, 'e1']);
  expect((await ledger.read()).cursor).toBe('e1');

  all.push(...recorded(2).slice(1));
  await incoming.received({ messageId: 'm2', traceparent: trace('2') });
  const { value } = await stream.next();
  expect(value).toEqual({
    messageId: 'm2',
    receivedAt: '2026-12-01T10:00:00Z',
    injectionRisk: 'none',
    expected: undefined,
    traceparent: trace('2'),
  });
});

test('a catch-up that fails is told, and the next event catches up again', async () => {
  const disk = memoryDisk({
    [ledgerFile]: JSON.stringify({ ids: [], cursor: 'e1' }),
  });
  const ledger = mailLedger({ file: ledgerFile, disk });
  const { arrivals: working } = macroArrivals(recorded(2));
  let down = true;
  const arrivals: MailArrivals = async (after) => {
    if (down) throw new Error('macro unavailable');
    return working(after);
  };
  const failures: unknown[] = [];
  const incoming = incomingMail({
    arrivals,
    ledger,
    failed: (error) => void failures.push(error),
  });

  await incoming.received({ messageId: 'm2', traceparent: trace('2') });
  expect(failures).toHaveLength(2);
  down = false;
  await incoming.received({ messageId: 'm2', traceparent: trace('2') });
  const { value } = await incoming.arrivals[Symbol.asyncIterator]().next();
  expect(value.messageId).toBe('m2');
  expect(value.traceparent).toBe(trace('2'));
});
