import type { TeammateWorkLogEntry } from '@service-agent-harness/teammate-work-log';
import { describe, expect, it } from 'vitest';
import { groupActivity, parseActivity } from './activity';

function entry(
  overrides: Partial<TeammateWorkLogEntry> & Pick<TeammateWorkLogEntry, 'id'>
): TeammateWorkLogEntry {
  return {
    kind: 'note',
    summary: overrides.id,
    links: [],
    occurredAt: '2026-12-01T12:00:00Z',
    ...overrides,
  };
}

describe('parseActivity', () => {
  it('marks a self change whose revert was asked, without a line for the ask', () => {
    const { lines } = parseActivity([
      entry({
        id: 'ask',
        kind: 'revertRequested',
        detail: { selfChange: 'change', by: 'macro|owner@example.com' },
      }),
      entry({
        id: 'change',
        kind: 'selfChange',
        summary: 'Changed PRINCIPLES.md: shorter replies',
        detail: {
          cause: 'wake 1',
          files: [{ path: 'PRINCIPLES.md', before: 'a', after: 'b' }],
        },
      }),
    ]);
    expect(lines).toHaveLength(1);
    expect(lines[0]).toMatchObject({
      id: 'change',
      files: ['PRINCIPLES.md'],
      revertAsked: true,
    });
  });

  it('reads test outcomes and job events as the tone of the line', () => {
    const { lines } = parseActivity([
      entry({
        id: 'tests',
        kind: 'tests',
        detail: { outcome: 'failed', failing: ['signs up', 'logs in'] },
      }),
      entry({ id: 'job', kind: 'job', detail: { event: 'finished' } }),
      entry({ id: 'blocked', kind: 'job', detail: { event: 'blocked' } }),
    ]);
    expect(lines.map((line) => line.tone)).toEqual([
      'failed',
      'done',
      'waiting',
    ]);
    expect(lines[0]?.notes).toEqual(['signs up', 'logs in']);
  });

  it('shows a row whose detail it can’t read from its summary, and names it', () => {
    const { lines, unreadDetails } = parseActivity([
      entry({ id: 'odd', kind: 'tests', detail: { outcome: 'sideways' } }),
      entry({ id: 'ask', kind: 'revertRequested', detail: {} }),
    ]);
    expect(lines).toMatchObject([{ id: 'odd', tone: 'neutral', notes: [] }]);
    expect(unreadDetails).toEqual([
      { id: 'odd', kind: 'tests' },
      { id: 'ask', kind: 'revertRequested' },
    ]);
  });

  it('names the kinds it can’t show instead of dropping them silently', () => {
    const { lines, skippedKinds } = parseActivity([
      entry({ id: 'a', kind: 'somethingNew' }),
      entry({ id: 'b', kind: 'somethingNew' }),
      entry({ id: 'c', kind: 'takeOver' }),
    ]);
    expect(lines.map((line) => line.id)).toEqual(['c']);
    expect(skippedKinds).toEqual(['somethingNew']);
  });
});

describe('groupActivity', () => {
  it('gives each task one card and the rest a card per day, newest first', () => {
    const { lines } = parseActivity([
      entry({ id: '1', taskId: 'task-a', occurredAt: '2026-12-02T15:00:00' }),
      entry({ id: '2', occurredAt: '2026-12-02T14:00:00' }),
      entry({ id: '3', taskId: 'task-a', occurredAt: '2026-12-01T15:00:00' }),
      entry({ id: '4', occurredAt: '2026-12-01T14:00:00' }),
    ]);
    const groups = groupActivity(lines);
    expect(
      groups.map((group) => (group.kind === 'task' ? group.taskId : group.day))
    ).toEqual(['task-a', '2026-12-02', '2026-12-01']);
    expect(groups[0]?.lines.map((line) => line.id)).toEqual(['1', '3']);
  });
});
