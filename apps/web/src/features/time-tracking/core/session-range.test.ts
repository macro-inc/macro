import { describe, expect, it } from 'vitest';
import {
  loggedBlocksInRange,
  readsStaleAfter,
  sessionsInRange,
} from './session-range';

const at = (date: number, hour: number) => new Date(2026, 11, date, hour);
const WEEK = { start: at(6, 0), end: at(13, 0) };

const session = (id: string, start: Date, end: Date) => ({
  id,
  startsAt: start.toISOString(),
  endsAt: end.toISOString(),
});

const entry = (
  id: string,
  span: { start: Date; end: Date } | undefined,
  taskId = 'task-1'
) => ({
  id,
  taskId,
  startedAt: span ? span.start.toISOString() : null,
  endedAt: span ? span.end.toISOString() : null,
});

describe('sessionsInRange', () => {
  it('keeps a session listed by both windows once, and only those the page shows', () => {
    const edge = session('edge', at(5, 23), at(6, 1));
    const inside = session('inside', at(8, 14), at(8, 15));
    const before = session('before', at(5, 9), at(5, 10));
    const after = session('after', at(13, 0), at(13, 1));
    expect(
      sessionsInRange(
        [
          [before, edge],
          [edge, inside, after],
        ],
        WEEK
      ).map((kept) => kept.id)
    ).toEqual(['edge', 'inside']);
  });
});

describe('loggedBlocksInRange', () => {
  it('places entries with a span on the page with their task, and leaves out a length alone', () => {
    const task = { id: 'task-1', name: 'Write proposal' };
    const blocks = loggedBlocksInRange(
      [
        {
          entries: [
            entry('timed', { start: at(8, 14), end: at(8, 15) }),
            entry('typed', undefined),
            entry('elsewhere', { start: at(1, 9), end: at(1, 10) }),
          ],
          tasks: [task],
        },
        {
          entries: [
            entry('timed', { start: at(8, 14), end: at(8, 15) }),
            entry('unseen task', { start: at(9, 9), end: at(9, 10) }, 'task-2'),
          ],
          tasks: [],
        },
      ],
      WEEK
    );
    expect(
      blocks.map((block) => ({
        id: block.entry.id,
        start: block.start,
        task: block.task?.id,
      }))
    ).toEqual([
      { id: 'timed', start: at(8, 14), task: 'task-1' },
      { id: 'unseen task', start: at(9, 9), task: undefined },
    ]);
  });
});

describe('readsStaleAfter', () => {
  it('reads sessions again only when the hint names them, and logged time on timer or entry changes', () => {
    expect(
      readsStaleAfter({ timer: false, taskId: null, plannedSessions: true })
    ).toEqual({ planned: true, logged: false });
    expect(readsStaleAfter({ timer: true, taskId: null })).toEqual({
      planned: false,
      logged: true,
    });
    expect(readsStaleAfter({ timer: false, taskId: 'task-1' })).toEqual({
      planned: false,
      logged: true,
    });
  });
});
