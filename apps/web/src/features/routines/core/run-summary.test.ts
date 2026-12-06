import { describe, expect, it } from 'vitest';
import type { HistoryCall, HistoryRecord } from './history';
import type { StepDraft } from './routine-steps';
import {
  callErrorLine,
  callTally,
  defaultRun,
  failurePoint,
  fieldLabel,
  filterCounts,
  firstProblemCall,
  foldedWith,
  foldReach,
  foldSkips,
  groupReads,
  matchesFilter,
  outputPreview,
  pageEnd,
  runActions,
  runSteps,
  sentenceLabel,
  stepTally,
  stepTitle,
  writesFirst,
} from './run-summary';

function call(
  operation: string,
  overrides: Partial<HistoryCall> = {}
): HistoryCall {
  return {
    operation,
    label: operation.split('.')[1] ?? operation,
    write: false,
    status: 'completed',
    startedMs: 0,
    durationMs: 10,
    ...overrides,
  };
}

const READ = call('email.getMessage', { label: 'Get Message' });
const LABEL = call('email.addLabel', { label: 'Add Label', write: true });

function code(calls: HistoryCall[], error?: string) {
  return {
    path: '0',
    kind: 'code' as const,
    calls,
    callsTruncated: false,
    ...(error ? { error } : {}),
  };
}

describe('call summary', () => {
  it('counts writes, reads and problems over the calls’ span', () => {
    expect(
      callTally([
        call('a', { startedMs: 100, durationMs: 50 }),
        call('b', { write: true, startedMs: 120, durationMs: 400 }),
        call('c', { status: 'failed', startedMs: 600, durationMs: 20 }),
      ])
    ).toEqual({
      calls: 3,
      writes: 1,
      reads: 2,
      problems: 1,
      elapsedMs: 520,
    });
    expect(callTally([])).toEqual({
      calls: 0,
      writes: 0,
      reads: 0,
      problems: 0,
    });
  });

  it('counts every call from a step’s totals, past the recorded ones', () => {
    const recorded = [
      call('a', { startedMs: 0, durationMs: 100 }),
      call('b', { write: true, status: 'refused', startedMs: 100 }),
      call('c', { status: 'unknown', startedMs: 200 }),
    ];
    expect(
      stepTally({
        ...code(recorded),
        callsTruncated: true,
        totals: { reads: 140, writes: 3, failed: 1 },
      })
    ).toEqual({ calls: 143, writes: 3, reads: 140, problems: 2 });
    expect(
      stepTally({
        ...code(recorded.slice(0, 1)),
        totals: { reads: 1, writes: 0, failed: 0 },
      })
    ).toEqual({ calls: 1, writes: 0, reads: 1, problems: 0, elapsedMs: 100 });
    expect(stepTally(code(recorded))).toEqual(callTally(recorded));
  });

  it('reads a call error as its code and message', () => {
    expect(
      callErrorLine({ status: 409, code: 'conflict', message: 'Exists' })
    ).toBe('conflict: Exists');
    expect(callErrorLine({ message: 'offline' })).toBe('offline');
    expect(callErrorLine({ status: 500 })).toBeUndefined();
  });

  it('lists problems, then writes, then reads grouped by operation', () => {
    const failedRead = call('email.getThread', { status: 'failed' });
    const refusedWrite = call('crm.update', { write: true, status: 'refused' });
    const unfinished = call('email.getMessage', { status: 'unknown' });
    const calls = [
      READ,
      LABEL,
      failedRead,
      READ,
      call('contacts.get'),
      refusedWrite,
      unfinished,
      READ,
    ];
    expect(writesFirst(calls)).toEqual({
      problems: [failedRead, refusedWrite, unfinished],
      writes: [LABEL],
      reads: [
        {
          operation: 'email.getMessage',
          label: 'Get Message',
          calls: [READ, READ, READ],
        },
        {
          operation: 'contacts.get',
          label: 'get',
          calls: [call('contacts.get')],
        },
      ],
    });
    expect(groupReads([LABEL])).toEqual([]);
    expect(firstProblemCall(calls)).toEqual({ call: failedRead, index: 2 });
    expect(firstProblemCall([READ])).toBeUndefined();
  });
});

describe('what a run did', () => {
  it('lists completed writes once per operation, Ask AI and created routines', () => {
    const record: HistoryRecord = {
      id: 'run',
      success: true,
      steps: [
        code([
          READ,
          LABEL,
          LABEL,
          call('email.archive', { label: 'Archive Thread', write: true }),
          call('email.send', { write: true, status: 'skipped' }),
          call('crm.update', { write: true, status: 'failed' }),
        ]),
        { path: '1', kind: 'agent' },
      ],
      created: [{ id: 'child', name: 'Follow up' }],
    };
    expect(runActions(record)).toEqual([
      {
        kind: 'write',
        operation: 'email.addLabel',
        label: 'Add label',
        count: 2,
      },
      {
        kind: 'write',
        operation: 'email.archive',
        label: 'Archive thread',
        count: 1,
      },
      { kind: 'askedAi' },
      { kind: 'created', routine: { id: 'child', name: 'Follow up' } },
    ]);
  });

  it('counts a run from before steps that asked its agent, not a failed Ask AI', () => {
    expect(
      runActions({
        id: 'old',
        success: true,
        resource: { type: 'chat', id: 'c' },
      })
    ).toEqual([{ kind: 'askedAi' }]);
    expect(
      runActions({
        id: 'run',
        success: false,
        steps: [{ path: '0', kind: 'agent', error: 'Model unavailable' }],
      })
    ).toEqual([]);
    expect(
      runActions({
        id: 'run',
        success: true,
        steps: [{ path: '0', kind: 'agent', toolCalls: 4, changes: 0 }],
      })
    ).toEqual([]);
  });

  it('writes labels as sentences, keeping acronyms', () => {
    expect(sentenceLabel('Archive Thread')).toBe('Archive thread');
    expect(sentenceLabel('Update CRM Record')).toBe('Update CRM record');
    expect(sentenceLabel('Search workspace')).toBe('Search workspace');
  });
});

describe('run filters', () => {
  const acted: HistoryRecord = {
    id: 'a',
    success: true,
    steps: [code([LABEL])],
  };
  const nothing: HistoryRecord = {
    id: 'n',
    success: true,
    steps: [code([READ])],
  };
  const failed: HistoryRecord = { id: 'f', success: false, error: 'Broke' };
  const skipped: HistoryRecord = {
    id: 's',
    success: true,
    skipped: { reason: 'not_met', probability: 0.1 },
  };
  const stopped: HistoryRecord = { id: 'x', success: false, stopped: true };
  const running: HistoryRecord = {};

  it('counts each chip, with changed-nothing runs under Skipped', () => {
    expect(
      filterCounts([acted, nothing, failed, skipped, stopped, running])
    ).toEqual({ all: 6, acted: 1, failed: 1, skipped: 2 });
    expect(matchesFilter(nothing, 'skipped')).toBe(true);
    expect(matchesFilter(stopped, 'failed')).toBe(false);
    expect(matchesFilter(running, 'all')).toBe(true);
  });
});

describe('output preview', () => {
  it('names each field and summarises nested values', () => {
    expect(
      outputPreview({
        needsReply: true,
        amount_due: 4180,
        vendor: 'Northwind',
        invoices: [1, 2, 3],
        contact: { id: 'c', name: 'Dana' },
        note: null,
      })
    ).toEqual({
      kind: 'fields',
      fields: [
        {
          key: 'needsReply',
          label: 'Needs reply',
          value: { kind: 'boolean', value: true },
        },
        {
          key: 'amount_due',
          label: 'Amount due',
          value: { kind: 'number', value: 4180 },
        },
        {
          key: 'vendor',
          label: 'Vendor',
          value: { kind: 'text', text: 'Northwind' },
        },
        {
          key: 'invoices',
          label: 'Invoices',
          value: { kind: 'list', count: 3 },
        },
        {
          key: 'contact',
          label: 'Contact',
          value: { kind: 'record', count: 2 },
        },
        { key: 'note', label: 'Note', value: { kind: 'none' } },
      ],
      more: 0,
    });
  });

  it('shows the first fields of a large object and a lone value as itself', () => {
    const wide = Object.fromEntries(
      Array.from({ length: 11 }, (_, index) => [`f${index}`, index])
    );
    const preview = outputPreview(wide);
    expect(preview.kind === 'fields' && preview.fields.length).toBe(8);
    expect(preview.kind === 'fields' && preview.more).toBe(3);
    expect(outputPreview('done')).toEqual({
      kind: 'value',
      value: { kind: 'text', text: 'done' },
    });
    expect(outputPreview([1, 2])).toEqual({
      kind: 'value',
      value: { kind: 'list', count: 2 },
    });
    expect(outputPreview('x'.repeat(250))).toEqual({
      kind: 'value',
      value: { kind: 'text', text: `${'x'.repeat(200)}…` },
    });
    expect(fieldLabel('_')).toBe('_');
  });
});

describe('run steps', () => {
  const planned: StepDraft[] = [
    {
      id: 'triage',
      kind: 'code',
      title: 'Triage the thread',
      summary: '',
      source: '',
      knobs: [],
    },
    {
      id: 'log',
      kind: 'code',
      title: 'Log it on the deal',
      summary: '',
      source: '',
      knobs: [],
    },
    {
      id: 'reply',
      kind: 'agent',
      target: { kind: 'model', model: 'm' },
      instructions: 'Draft a renewal reply\nKeep it short.',
    },
  ];

  it('lists the steps a failed run never reached, with their names', () => {
    const failure = call('crm.searchDeals', { status: 'failed' });
    const record: HistoryRecord = {
      id: 'run',
      success: false,
      steps: [
        code([READ]),
        { ...code([READ, failure], 'No connection'), path: '1' },
      ],
    };
    const steps = runSteps(record, planned);
    expect(steps.map((step) => [step.kind, step.index])).toEqual([
      ['ran', 0],
      ['ran', 1],
      ['notRun', 2],
    ]);
    expect(
      steps.map((step) => stepTitle(step, step.planned?.kind ?? 'code'))
    ).toEqual([
      'Triage the thread',
      'Log it on the deal',
      'Draft a renewal reply',
    ]);
    expect(failurePoint(record)).toEqual({
      index: 1,
      step: record.steps?.[1],
      call: { call: failure, index: 1 },
    });
    // A run that went through ran every step it had.
    expect(runSteps({ ...record, success: true }, planned)).toHaveLength(2);
    // Another configuration's steps can't be named.
    expect(runSteps(record, undefined)).toHaveLength(2);
  });

  it('shows the Ask AI step of a run from before steps were recorded', () => {
    expect(
      runSteps(
        {
          id: 'old',
          success: false,
          error: 'Model unavailable',
          resource: { type: 'agent', id: 's' },
        },
        undefined
      )
    ).toEqual([
      {
        kind: 'ran',
        index: 0,
        step: { path: '0', kind: 'agent', error: 'Model unavailable' },
      },
    ]);
  });
});

describe('run list', () => {
  const skip = (id: string): HistoryRecord => ({
    id,
    success: true,
    skipped: { reason: 'not_met', probability: 0.1 },
  });
  const ran = (id: string): HistoryRecord => ({ id, success: true });
  const records = [
    ran('a'),
    skip('b'),
    skip('c'),
    skip('d'),
    ran('e'),
    skip('f'),
  ];
  const rows = (open: string[], fold?: boolean) =>
    foldSkips(
      records,
      (folded) => folded.some((record) => open.includes(record.id ?? '')),
      fold
    ).map((entry) =>
      entry.kind === 'run'
        ? entry.record.id
        : `${entry.records.length} more as ${entry.key}`
    );

  it('folds the skips after the first of a run of them, and lists them when open', () => {
    expect(rows([])).toEqual(['a', 'b', '2 more as skips:d', 'e', 'f']);
    expect(rows(['c'])).toEqual([
      'a',
      'b',
      '2 more as skips:d',
      'c',
      'd',
      'e',
      'f',
    ]);
    expect(rows([], false)).toEqual(['a', 'b', 'c', 'd', 'e', 'f']);
  });

  it('asks whether a fold is open with the runs in it', () => {
    const asked: string[] = [];
    foldSkips(records, (folded) => {
      asked.push(folded.map((record) => record.id).join(','));
      return false;
    });
    expect(asked).toEqual(['c,d']);
  });

  it("keeps a fold's key when a newer skip arrives above it", () => {
    const key = (list: HistoryRecord[]) =>
      foldSkips(list, () => false).find((entry) => entry.kind === 'moreSkipped')
        ?.key;
    expect(key([skip('b'), skip('c'), skip('d')])).toBe('skips:d');
    expect(key([skip('x'), skip('b'), skip('c'), skip('d')])).toBe('skips:d');
  });

  it('lists the runs someone is looking at ahead of a fold', () => {
    const list = [
      ran('a'),
      skip('b'),
      skip('c'),
      skip('d'),
      skip('e'),
      ran('f'),
    ];
    const rows = (lead: number) =>
      foldSkips(
        list,
        () => false,
        true,
        () => lead
      ).map((entry) =>
        entry.kind === 'run'
          ? entry.record.id
          : `${entry.records.length} more as ${entry.key}`
      );
    expect(rows(0)).toEqual(['a', 'b', '3 more as skips:e', 'f']);
    expect(rows(1)).toEqual(['a', 'b', 'c', '2 more as skips:e', 'f']);
    expect(rows(2)).toEqual(['a', 'b', 'c', 'd', 'e', 'f']);
  });

  it('folds past the page only through the skips of the day it stops in', () => {
    const now = new Date('2026-11-30T18:00:00');
    const at = (record: HistoryRecord, day: number, hour: number) => ({
      ...record,
      startedAt: new Date(2026, 10, day, hour).toISOString(),
    });
    const list = [
      at(ran('a'), 30, 12),
      at(skip('b'), 30, 11),
      at(skip('c'), 30, 10),
      at(skip('d'), 30, 9),
      at(skip('e'), 29, 23),
      at(skip('f'), 29, 22),
    ];
    expect(foldReach(list, 1, now)).toBe(1);
    expect(foldReach(list, 2, now)).toBe(4);
    expect(foldReach(list, 4, now)).toBe(4);
    expect(foldReach(list, 5, now)).toBe(6);
  });

  it('ends a page past the first skip of a fold, so the fold shows', () => {
    const now = new Date('2026-11-30T18:00:00');
    const at = (record: HistoryRecord, day: number, hour: number) => ({
      ...record,
      startedAt: new Date(2026, 10, day, hour).toISOString(),
    });
    const list = [
      at(ran('a'), 30, 13),
      at(skip('b'), 30, 12),
      at(skip('c'), 30, 11),
      at(skip('d'), 30, 10),
      at(ran('e'), 30, 9),
      at(skip('f'), 30, 8),
      at(skip('g'), 30, 7),
      at(skip('h'), 29, 23),
    ];
    expect(pageEnd(list, 1, now)).toBe(1);
    expect(pageEnd(list, 2, now)).toBe(3);
    expect(pageEnd(list, 3, now)).toBe(3);
    // Two skips of the day are no fold, and the next day starts its own.
    expect(pageEnd(list, 6, now)).toBe(6);
  });

  it('finds the fold a run is in where skips fold', () => {
    const list = [ran('a'), skip('b'), skip('c'), skip('d'), ran('e')];
    const none = () => 0;
    expect(foldedWith(list, list[3]!, none).map((record) => record.id)).toEqual(
      ['c', 'd']
    );
    expect(foldedWith(list, list[1]!, none)).toEqual([]);
    expect(foldedWith(list, list[4]!, none)).toEqual([]);
  });

  it('finds no fold for a run the list keeps ahead of its fold', () => {
    const list = [skip('a'), skip('b'), skip('c'), skip('d')];
    // b is kept listed after a, so only c and d fold.
    const keepsB = () => 1;
    expect(foldedWith(list, list[1]!, keepsB)).toEqual([]);
    expect(
      foldedWith(list, list[2]!, keepsB).map((record) => record.id)
    ).toEqual(['c', 'd']);
  });

  it('lists two skips in a row without folding either', () => {
    expect(
      foldSkips([ran('a'), skip('b'), skip('c'), ran('d')], () => false).map(
        (entry) => entry.kind === 'run' && entry.record.id
      )
    ).toEqual(['a', 'b', 'c', 'd']);
  });

  it('keys a run still starting by its place, so it never collides', () => {
    const starting: HistoryRecord = { startedAt: '2026-11-30T09:00:00Z' };
    expect(
      foldSkips([starting, starting], () => false).map((entry) => entry.key)
    ).toEqual([
      'running:2026-11-30T09:00:00Z:0',
      'running:2026-11-30T09:00:00Z:1',
    ]);
  });

  it('shows the newest run that did something before anyone chooses', () => {
    expect(defaultRun([{}, skip('s'), ran('r')])?.id).toBe('r');
    expect(defaultRun([{}, skip('s')])?.id).toBe('s');
    expect(defaultRun([{}])).toBeUndefined();
  });
});
