import { describe, expect, it } from 'vitest';
import {
  automatedRunsChoice,
  automatedRunsFor,
  type ChainRun,
  chainOutcomeLabel,
  chainRoutineName,
  chainRoutineOfRun,
  chainTree,
  describeBlock,
  isChainNodeFor,
  type RunChain,
  runsStartedBy,
} from './cascade';
import type { HistoryBlock } from './history';

const NAMES: Record<string, string> = {
  triage: 'Triage inbox',
  notify: 'Notify team',
  file: 'File follow-up task',
};
const name = (id: string) => NAMES[id] ?? 'another routine';

function run(
  id: string,
  routineId: string,
  parentRunId: string,
  overrides: Partial<ChainRun> = {}
): ChainRun {
  return {
    id,
    name: NAMES[routineId],
    routineId,
    runId: `run-${id}`,
    parentRunId,
    parentRoutineId: 'triage',
    depth: 1,
    via: 'event',
    outcome: 'admitted',
    blockedCount: 0,
    createdAt: '2026-12-07T10:02:00Z',
    ...overrides,
  };
}

// Triage inbox → Notify team → (File follow-up task, Triage inbox refused).
const CHAIN: RunChain = {
  cascadeId: 'root-run',
  hiddenRuns: 0,
  root: { routineId: 'triage', name: 'Triage inbox', runId: 'root-run' },
  runs: [
    run('a', 'notify', 'root-run'),
    run('b', 'file', 'run-a', { depth: 2 }),
    run('c', 'triage', 'run-a', {
      depth: 2,
      runId: undefined,
      outcome: 'cycle',
      blockedCount: 2,
    }),
  ],
};

describe('a run’s chain of routines', () => {
  it('nests each run under the run that started it, from the first run', () => {
    const tree = chainTree(CHAIN);
    expect(tree.routine.name).toBe('Triage inbox');
    expect(tree.children.map((node) => node.key)).toEqual(['a']);
    expect(tree.children[0]?.children.map((node) => node.key)).toEqual([
      'b',
      'c',
    ]);
  });

  it('hangs a run whose parent isn’t shown under the first run, behind the hidden runs', () => {
    const tree = chainTree({
      ...CHAIN,
      root: { others: true },
      hiddenRuns: 3,
      runs: [
        run('x', 'notify', 'run-missing'),
        run('y', 'file', '', { parentRunId: undefined }),
        run('z', 'file', 'run-x'),
      ],
    });
    expect(tree.children).toEqual([]);
    expect(tree.detached.map((node) => node.key)).toEqual(['x', 'y']);
    expect(tree.detached[0]?.children.map((node) => node.key)).toEqual(['z']);
  });

  it('finds this run by its run id, and a "Not started" record by its row id', () => {
    const [notify] = chainTree(CHAIN).children;
    expect(notify && isChainNodeFor(notify, 'run-a')).toBe(true);
    const refused = notify?.children[1];
    expect(refused && isChainNodeFor(refused, 'c')).toBe(true);
    expect(refused && isChainNodeFor(refused, 'run-a')).toBe(false);
  });

  it('finds the routine of a shown run, the first run included', () => {
    expect(chainRoutineOfRun(CHAIN, 'root-run')?.name).toBe('Triage inbox');
    expect(chainRoutineOfRun(CHAIN, 'run-b')?.name).toBe('File follow-up task');
    expect(chainRoutineOfRun(CHAIN, 'run-hidden')).toBeUndefined();
  });

  it('lists what one run started, refusals included', () => {
    expect(runsStartedBy(CHAIN, 'run-a').map((each) => each.id)).toEqual([
      'b',
      'c',
    ]);
    expect(runsStartedBy(CHAIN, 'run-b')).toEqual([]);
  });

  it('says how each entry ended, counting folded refusals', () => {
    const [, started, refused] = CHAIN.runs;
    expect(started && chainOutcomeLabel(started)).toBe('started');
    expect(refused && chainOutcomeLabel(refused)).toBe(
      'not started: loop (3 times)'
    );
  });

  it('names only the reader’s own routines', () => {
    expect(chainRoutineName({ routineId: 'a', name: 'Mine' })).toBe('Mine');
    expect(chainRoutineName({ others: true })).toBe('someone else’s routine');
    expect(chainRoutineName({ deleted: true })).toBe('a deleted routine');
  });
});

describe('why a trigger started nothing', () => {
  const block = (overrides: Partial<HistoryBlock>): HistoryBlock => ({
    reason: 'cycle',
    path: [],
    count: 1,
    ...overrides,
  });

  it('shows a loop as the chain back to this routine', () => {
    expect(
      describeBlock(block({ path: ['triage', 'notify'] }), 'triage', name)
    ).toBe(
      'Triage inbox → Notify team → Triage inbox. This routine was already part of the chain that triggered it.'
    );
  });

  it('names the limit reached and how many more triggers it stands for', () => {
    expect(describeBlock(block({ reason: 'depth', limit: 5 }), 'x', name)).toBe(
      'A chain can run through 6 routines. This would have been the 7th.'
    );
    expect(
      describeBlock(
        block({
          reason: 'fan_out',
          limit: 25,
          count: 5,
          causedBy: { routineId: 'triage', runId: 'r' },
        }),
        'x',
        name
      )
    ).toBe(
      'The run of Triage inbox had already started 25 runs, the most one run can. 4 more triggers were dropped.'
    );
    expect(
      describeBlock(
        block({ reason: 'automated_budget', limit: 20, count: 14 }),
        'x',
        name
      )
    ).toBe(
      'This routine already ran 20 times in the last hour, the most that agents, bots and other routines can start it. 13 more triggers were dropped. People’s changes still start it.'
    );
  });
});

describe('the limit on runs agents and routines start', () => {
  it('reads the stored value as a choice, the default stored as its number', () => {
    expect(automatedRunsChoice(undefined)).toBe('default');
    expect(automatedRunsChoice({ kind: 'per_hour', runs: 20 })).toBe('default');
    expect(automatedRunsChoice({ kind: 'per_hour', runs: 40 })).toBe('custom');
    expect(automatedRunsChoice({ kind: 'never' })).toBe('never');
  });

  it('stores a choice, keeping a typed number within 1 to 120 an hour', () => {
    expect(automatedRunsFor('default', 55)).toEqual({
      kind: 'per_hour',
      runs: 20,
    });
    expect(automatedRunsFor('custom', 500)).toEqual({
      kind: 'per_hour',
      runs: 120,
    });
    expect(automatedRunsFor('custom', 0)).toEqual({
      kind: 'per_hour',
      runs: 1,
    });
    expect(automatedRunsFor('never', 40)).toEqual({ kind: 'never' });
  });
});
