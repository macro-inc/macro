import { expect, test } from 'bun:test';
import { postSelfChange, revertRequests, summaryOf } from '../activity.ts';
import { changesIn } from '../changes.ts';
import { movedOn, pendingWake, revertedWake, toRevert } from '../revert.ts';

const owner = 'macro|owner@example.com';
const line = (
  id: string,
  change: string,
  outcome: string,
  target = 'PRINCIPLES.md'
) =>
  JSON.stringify({
    id,
    at: '2026-12-04T09:00:00Z',
    kind: 'file',
    target,
    why: 'shorter replies in channels',
    cause: 'wake w1',
    outcome,
    change,
    before: 'aaa',
    after: 'bbb',
  });

test("only the owner's request for a landed change that nothing acted on is reverted", () => {
  const history = changesIn(
    [
      line('1', 'c1', 'applied'),
      line('2', 'c2', 'applied'),
      line('3', 'c3', 'applied'),
      line('3', 'c3', 'reverted'),
    ].join('\n')
  );
  const plans = toRevert(
    [
      { change: 'c1', by: 'MACRO|owner@example.com' },
      { change: 'c1', by: owner },
      { change: 'c2', by: 'macro|someone@example.com' },
      { change: 'c3', by: owner },
      { change: 'unknown', by: owner },
    ],
    history,
    owner
  );
  expect(plans).toEqual([
    {
      change: 'c1',
      by: 'MACRO|owner@example.com',
      why: 'shorter replies in channels',
      files: [{ path: 'PRINCIPLES.md', before: 'aaa', after: 'bbb' }],
    },
  ]);
  const [plan] = plans;
  if (plan === undefined) throw new Error('no plan');
  expect(movedOn(plan, { 'PRINCIPLES.md': 'bbb' })).toEqual([]);
  expect(movedOn(plan, { 'PRINCIPLES.md': 'ccc' })).toEqual(['PRINCIPLES.md']);
  expect(revertedWake(plan)).toContain('reverted your change to PRINCIPLES.md');
  expect(pendingWake(plan, ['PRINCIPLES.md'])).toContain('changed again since');
});

test('the Activity row and the revert requests go through the relay with the agent’s capability', async () => {
  const sent: Request[] = [];
  const relayed = (body: unknown, status = 200) => ({
    relay: async () => ({ url: 'http://127.0.0.1:9/', token: 'cap' }),
    fetch: async (request: Request) => {
      sent.push(request);
      return new Response(JSON.stringify(body), { status });
    },
  });
  const row = {
    id: 'c1',
    why: 'shorter replies',
    cause: 'wake w1',
    files: [{ path: 'PRINCIPLES.md', before: 'aaa', after: 'bbb' }],
  };
  expect(await postSelfChange(relayed({ written: true }), row)).toBe('written');
  expect(sent[0]?.url).toBe('http://127.0.0.1:9/brain/teammate/work-log');
  expect(sent[0]?.headers.get('authorization')).toBe('Bearer cap');
  expect(await sent[0]?.json()).toEqual({
    id: 'c1',
    kind: 'selfChange',
    summary: summaryOf(row),
    detail: { cause: 'wake w1', files: row.files },
    entities: [],
  });
  expect(await postSelfChange(relayed({}, 503), row)).toBe('refused');
  expect(
    await revertRequests(
      relayed({
        requests: [
          { detail: { selfChange: 'c1', by: owner } },
          { detail: null },
        ],
      })
    )
  ).toEqual([{ change: 'c1', by: owner }]);
  await expect(revertRequests(relayed({}, 401))).rejects.toThrow('401');
});
