// Asking people for a yes before a dangerous action, and learning their answer: on each wake and on a schedule while anything is pending.
import { expect, test } from 'bun:test';
import type { Trace } from '../../../agent/trace.ts';
import { log as makeLog } from '../../../context/log.ts';
import { state as makeState } from '../../../context/state.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import {
  answeredApprovalHint,
  noteApprovals,
  pollApprovals,
} from '../../../events/handlers/approvals.ts';
import type { Danger } from '../../browser/danger.ts';
import type { Receipt } from '../../chat/receipts.ts';
import { pollSchedule } from '../config.ts';
import { approvalStatus, confirmWithPeople } from '../index.ts';
import { readPending } from '../pending.ts';
import type { ApprovalsPorts } from '../ports.ts';
import type { ApprovalStatus, ApprovalView } from '../wire.ts';

/** The agent's approval routes in memory, with people who answer when told. */
const rig = () => {
  const clock = fixedClock('2026-12-04T12:00:00Z');
  const disk = memoryDisk();
  const requests = new Map<
    string,
    ApprovalView & {
      readonly channelId: string;
      readonly question: string;
      readonly screenshot: unknown;
      used: boolean;
    }
  >();
  const stored: string[] = [];
  const polling = { on: false };
  const spans: { name: string; fields: Record<string, unknown> }[] = [];
  const trace: Trace = (name, run) => {
    const span = { name, fields: {} as Record<string, unknown> };
    spans.push(span);
    return run({
      set: (key, value) => {
        span.fields[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  const approvals: ApprovalsPorts = {
    ask: async ({ channelId, danger, question, screenshot }) => {
      const requestId = `r${requests.size + 1}`;
      const view = {
        requestId,
        status: 'open' as const,
        danger,
        expiresAt: '2026-12-04T13:00:00Z',
        answeredAt: null,
      };
      requests.set(requestId, {
        ...view,
        channelId,
        question,
        screenshot,
        used: false,
      });
      return view;
    },
    get: async (requestId) => {
      const found = requests.get(requestId);
      if (found === undefined) return undefined;
      const { requestId: id, status, danger, expiresAt, answeredAt } = found;
      return { requestId: id, status, danger, expiresAt, answeredAt };
    },
    use: async (requestId: string, danger: Danger) => {
      const found = requests.get(requestId);
      if (
        found === undefined ||
        found.status !== 'approved' ||
        found.danger !== danger ||
        found.used
      )
        return false;
      found.used = true;
      return true;
    },
    store: async ({ path, width, height }) => {
      stored.push(path);
      return { fileId: 'file-1', width, height };
    },
    ownerChannel: async () => 'owner-dm',
    polling: {
      ensure: async () => {
        polling.on = true;
      },
      stop: async () => {
        polling.on = false;
      },
    },
    answers: () => ({
      [Symbol.asyncIterator]: () => ({
        next: async () => ({ done: true as const, value: undefined }),
      }),
    }),
  };
  const filed: Omit<Receipt, 'at'>[] = [];
  const context = {
    approvals,
    receipts: {
      record: async (receipt: Omit<Receipt, 'at'>) => {
        filed.push(receipt);
      },
    },
    disk,
    join,
    state: makeState({ root: '/agent', join }),
    log: makeLog({ directory: '/agent/state/log/agent', join, disk, clock }),
    trace,
    clock,
  };
  const answer = (requestId: string, status: ApprovalStatus, at: string) => {
    const found = requests.get(requestId);
    if (found === undefined) throw new Error('no request');
    requests.set(requestId, { ...found, status, answeredAt: at });
  };
  const woken: string[] = [];
  const handling = {
    ...context,
    wake: async (request: string) => {
      woken.push(request);
      return { kind: 'done' as const, reply: '' };
    },
  };
  return {
    context,
    handling,
    requests,
    stored,
    polling,
    spans,
    answer,
    woken,
    filed,
  };
};

const shot = { path: '/agent/shots/pay.png', width: 640, height: 220 };
const firing = { name: pollSchedule, due: '2026-12-04T12:05:00Z' };

test("an ask puts a card with the question, the danger and the stored screenshot in the owner's DM, returns at once, and polls; its span has the danger, never the question", async () => {
  const { context, requests, stored, polling, spans } = rig();
  const asked = await confirmWithPeople(context, {
    question: 'Pay $49 for the Pro plan on acme.example, as you asked?',
    danger: 'payment',
    screenshot: shot,
  });
  expect(asked).toEqual({
    requestId: 'r1',
    status: 'open',
    expiresAt: '2026-12-04T13:00:00Z',
  });
  expect(stored).toEqual([shot.path]);
  expect(requests.get('r1')).toMatchObject({
    channelId: 'owner-dm',
    danger: 'payment',
    question: 'Pay $49 for the Pro plan on acme.example, as you asked?',
    screenshot: { fileId: 'file-1', width: 640, height: 220 },
  });
  expect(polling.on).toBe(true);
  expect(await readPending(context)).toEqual([
    {
      requestId: 'r1',
      danger: 'payment',
      askedAt: '2026-12-04T12:00:00Z',
      asked: expect.any(String),
    },
  ]);
  expect(spans).toEqual([
    {
      name: 'approvals.ask',
      fields: {
        'approvals.danger': 'payment',
        'approvals.screenshot': true,
        'approvals.channel': 'owner',
        'approvals.asked_again': false,
        'approvals.request_id': 'r1',
        'approvals.status': 'open',
      },
    },
  ]);
  expect(JSON.stringify(spans)).not.toContain('Pro plan');
});

test('an ask files a receipt for the card in its conversation, so the wake that asked counts as having told the owner', async () => {
  const { context, filed } = rig();
  await confirmWithPeople(context, {
    question: 'Confirm the sign-up on acme.example?',
    danger: 'accept_terms',
  });
  await confirmWithPeople(context, {
    question: 'Delete the old staging project?',
    danger: 'delete_data',
    channelId: 'ops',
  });
  expect(filed).toEqual([
    { kind: 'approval', channelId: 'owner-dm', messageId: 'r1' },
    { kind: 'approval', channelId: 'ops', messageId: 'r2' },
  ]);
});

test('asking again about an open action returns its request: one card per action, a new one once it is answered', async () => {
  const { context, requests, answer, spans, filed } = rig();
  const first = await confirmWithPeople(context, {
    question: 'Email the vendor about the invoice?',
    danger: 'contact_outsider',
    action: 'email: invoice-42',
  });
  const again = await confirmWithPeople(context, {
    question: 'May I send the vendor the invoice email now?',
    danger: 'contact_outsider',
    action: 'email: invoice-42',
  });
  const other = await confirmWithPeople(context, {
    question: 'Email the vendor about the invoice?',
    danger: 'contact_outsider',
    action: 'email: invoice-43',
  });
  const sameQuestion = await confirmWithPeople(context, {
    question: 'Delete the old staging project?',
    danger: 'delete_data',
  });
  const sameQuestionAgain = await confirmWithPeople(context, {
    question: 'Delete the old staging project?',
    danger: 'delete_data',
  });

  expect(again).toEqual(first);
  expect(other.requestId).not.toBe(first.requestId);
  expect(sameQuestionAgain).toEqual(sameQuestion);
  expect([...requests.keys()]).toEqual(['r1', 'r2', 'r3']);
  expect(spans.map(({ fields }) => fields['approvals.asked_again'])).toEqual([
    false,
    true,
    false,
    false,
    true,
  ]);

  answer('r1', 'declined', '2026-12-04T12:01:00Z');
  const afterAnswer = await confirmWithPeople(context, {
    question: 'Email the vendor about the invoice?',
    danger: 'contact_outsider',
    action: 'email: invoice-42',
  });
  expect(afterAnswer.requestId).toBe('r4');
  // Asking again still counts as having told them, in the card's conversation.
  expect(filed.map(({ messageId }) => messageId)).toEqual([
    'r1',
    'r1',
    'r2',
    'r3',
    'r3',
    'r4',
  ]);
});

test('an ask can go to a named channel, with no screenshot; an empty question is refused', async () => {
  const { context, requests } = rig();
  await confirmWithPeople(context, {
    question: 'Delete the old staging project?',
    danger: 'delete_data',
    channelId: 'ops',
  });
  expect(requests.get('r1')).toMatchObject({
    channelId: 'ops',
    screenshot: null,
  });
  await expect(
    confirmWithPeople(context, { question: '  ', danger: 'payment' })
  ).rejects.toThrow('question: empty');
});

test('an approval wakes the agent once with the id to do the step with, records how long people took, and polling stops when nothing is left', async () => {
  const { context, handling, answer, woken, polling, spans } = rig();
  await confirmWithPeople(context, {
    question: 'Pay $49?',
    danger: 'payment',
  });
  await confirmWithPeople(context, {
    question: 'Accept the terms of acme.example?',
    danger: 'accept_terms',
  });
  await pollApprovals(firing, handling);
  expect(woken).toEqual([]);

  answer('r1', 'approved', '2026-12-04T12:03:00Z');
  await pollApprovals(firing, handling);
  expect(woken).toHaveLength(1);
  expect(woken[0]).toContain(
    "- payment (r1): approved: do it with approval 'r1', before 2026-12-04T13:00:00Z"
  );
  expect(woken[0]).not.toContain('r2');
  expect(polling.on).toBe(true);
  expect(spans.find(({ name }) => name === 'approvals.answered')).toEqual({
    name: 'approvals.answered',
    fields: {
      'approvals.request_id': 'r1',
      'approvals.danger': 'payment',
      'approvals.outcome': 'approved',
      'approvals.latency_ms': 180_000,
    },
  });

  answer('r2', 'declined', '2026-12-04T12:04:00Z');
  await pollApprovals(firing, handling);
  expect(woken[1]).toContain("- accept_terms (r2): declined: don't do it");
  expect(polling.on).toBe(false);
  expect(await readPending(context)).toEqual([]);
  await pollApprovals(firing, handling);
  expect(woken).toHaveLength(2);
});

test('every wake checks too and is told; a request it cannot read now keeps waiting; one that expired says so', async () => {
  const { context, answer, requests } = rig();
  await confirmWithPeople(context, {
    question: 'Post it?',
    danger: 'post_publicly',
  });
  const added: string[] = [];
  const unreadable = {
    ...context,
    approvals: {
      ...context.approvals,
      get: () => Promise.reject(new Error('storage is down')),
    },
  };
  await noteApprovals({ add: (text) => added.push(text) }, unreadable);
  expect(added).toEqual([]);
  expect(await readPending(context)).toHaveLength(1);

  answer('r1', 'expired', '2026-12-04T13:00:00Z');
  await noteApprovals({ add: (text) => added.push(text) }, context);
  expect(added).toEqual([
    '## Approvals you asked for\n\n- post_publicly (r1): expired unanswered: ask again only if it still matters',
  ]);
  expect(requests.size).toBe(1);
});

test("a request's status reads where it stands", async () => {
  const { context, answer } = rig();
  await confirmWithPeople(context, { question: 'Pay?', danger: 'payment' });
  answer('r1', 'approved', '2026-12-04T12:01:00Z');
  expect(await approvalStatus(context, { requestId: 'r1' })).toEqual({
    requestId: 'r1',
    status: 'approved',
    expiresAt: '2026-12-04T13:00:00Z',
  });
  await expect(approvalStatus(context, { requestId: 'r9' })).rejects.toThrow(
    'no approval request r9'
  );
});

test('an approval answer SSE hint wakes the agent immediately without waiting for the poll schedule', async () => {
  const { context, handling, answer, woken, polling } = rig();
  await confirmWithPeople(context, {
    question: 'Pay $49?',
    danger: 'payment',
  });
  expect(polling.on).toBe(true);
  answer('r1', 'approved', '2026-12-04T12:01:00Z');
  await answeredApprovalHint({ requestId: 'r1' }, handling);
  expect(woken).toHaveLength(1);
  expect(woken[0]).toContain(
    "- payment (r1): approved: do it with approval 'r1'"
  );
  expect(polling.on).toBe(false);
  expect(await readPending(context)).toEqual([]);
});
