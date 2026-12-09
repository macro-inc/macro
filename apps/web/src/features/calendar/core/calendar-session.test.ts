import { PROPERTY_OPTION_IDS } from '@property/identifiers';
import { describe, expect, it } from 'vitest';
import {
  blockDropsOnTaskClose,
  blockShowsRunningTimer,
  blockSpans,
  calendarSessionBlocks,
  draggedTaskOf,
  droppedSessionSpan,
  isSessionBlockId,
  nextPlannedSessionByTask,
  plannedTaskIds,
  sessionBlockLayout,
  sessionOfBlockId,
  sessionStatusTone,
  shouldShowSessionTime,
  sidebarPlannedLabel,
  taskDragEventData,
} from './calendar-session';
import { taskDueFlagId } from './calendar-task';
import {
  buildCheckedLocalDateTime,
  changeSessionDay,
  changeSessionDuration,
  changeSessionEnd,
  changeSessionStart,
  MAX_SESSION_MINUTES,
  sameSessionSpan,
  sessionEndTimeOptions,
} from './session-edit';

const at = (date: number, hour: number, minute = 0) =>
  new Date(2026, 11, date, hour, minute);
const NOW = at(8, 12);

const task = (state: { completed?: boolean; canceled?: boolean } = {}) => ({
  id: 'task-1',
  title: 'Write proposal',
  timed: false,
  completed: state.completed ?? false,
  canceled: state.canceled ?? false,
});

const span = (
  id: string,
  start: Date,
  end: Date,
  owner = task() as ReturnType<typeof task> | undefined
) => ({ id, taskId: 'task-1', start, end, task: owner });

describe('calendarSessionBlocks', () => {
  it('draws planned time ahead, missed time behind, and logged time, each under its own id', () => {
    const blocks = calendarSessionBlocks(
      [
        span('ahead', at(8, 14), at(8, 15)),
        span('now', at(8, 11), at(8, 13)),
        span('behind', at(8, 9), at(8, 10)),
      ],
      [span('entry', at(8, 9), at(8, 9, 45))],
      NOW
    );
    expect(blocks.map((block) => [block.id, block.kind])).toEqual([
      ['ahead', 'planned'],
      ['now', 'planned'],
      ['behind', 'missed'],
      ['entry', 'logged'],
    ]);
    expect(blocks.map((block) => sessionOfBlockId(block.blockId))).toEqual([
      { kind: 'planned', id: 'ahead' },
      { kind: 'planned', id: 'now' },
      { kind: 'planned', id: 'behind' },
      { kind: 'logged', id: 'entry' },
    ]);
  });

  it('lets a closed task’s sessions that have not started go, keeping what started and what was logged', () => {
    for (const closed of [
      task({ completed: true }),
      task({ canceled: true }),
    ]) {
      const blocks = calendarSessionBlocks(
        [
          span('ahead', at(8, 14), at(8, 15), closed),
          span('now', at(8, 11), at(8, 13), closed),
          span('behind', at(8, 9), at(8, 10), closed),
        ],
        [span('entry', at(8, 9), at(8, 10), closed)],
        NOW
      );
      expect(blocks.map((block) => block.id)).toEqual([
        'now',
        'behind',
        'entry',
      ]);
      expect(blocks.some((block) => block.movable)).toBe(false);
    }
  });

  it('lets planned time of an open task move, and keeps logged time put', () => {
    expect(
      calendarSessionBlocks(
        [
          span('ahead', at(8, 14), at(8, 15)),
          span('behind', at(8, 9), at(8, 10)),
          span('unread', at(8, 14), at(8, 15), undefined),
        ],
        [span('entry', at(8, 9), at(8, 10))],
        NOW
      ).map((block) => [block.id, block.movable])
    ).toEqual([
      ['ahead', true],
      ['behind', true],
      ['unread', true],
      ['entry', false],
    ]);
  });

  it('keeps a session whose task could not be read', () => {
    expect(
      calendarSessionBlocks(
        [span('ahead', at(8, 14), at(8, 15), undefined)],
        [],
        NOW
      ).map((block) => block.kind)
    ).toEqual(['planned']);
  });
});

describe('block ids', () => {
  it('never reads an event or a due flag as a block', () => {
    expect(isSessionBlockId('event-1:occurrence')).toBe(false);
    expect(isSessionBlockId(taskDueFlagId('task-1'))).toBe(false);
  });
});

describe('plannedTaskIds', () => {
  it('marks a task while one of its sessions has not ended', () => {
    expect([
      ...plannedTaskIds(
        [
          { taskId: 'ended', end: at(8, 10) },
          { taskId: 'running', end: at(8, 13) },
          { taskId: 'ahead', end: at(9, 10) },
        ],
        NOW
      ),
    ]).toEqual(['running', 'ahead']);
  });
});

describe('dropping a task', () => {
  it('plans an hour from the slot it lands on', () => {
    expect(droppedSessionSpan(at(8, 14, 30))).toEqual({
      start: at(8, 14, 30),
      end: at(8, 15, 30),
    });
  });

  it('carries the dragged task on its preview, and nothing else reads as one', () => {
    const preview = taskDragEventData({
      id: 'task-1',
      title: 'Write proposal',
    });
    expect(draggedTaskOf(preview.extendedProps)).toBe('task-1');
    expect(preview.create).toBe(false);
    expect(draggedTaskOf({})).toBeUndefined();
  });
});

describe('blockSpans', () => {
  it('holds from the start up to, not at, the end', () => {
    const block = { start: at(8, 11), end: at(8, 12) };
    expect(blockSpans(block, at(8, 11).getTime())).toBe(true);
    expect(blockSpans(block, at(8, 12).getTime())).toBe(false);
  });
});

describe('blockDropsOnTaskClose', () => {
  it('drops only non-logged sessions that have not started yet', () => {
    expect(
      blockDropsOnTaskClose({ kind: 'planned', start: at(8, 14) }, NOW)
    ).toBe(true);
    expect(
      blockDropsOnTaskClose({ kind: 'planned', start: at(8, 12) }, NOW)
    ).toBe(false);
    expect(
      blockDropsOnTaskClose({ kind: 'planned', start: at(8, 11) }, NOW)
    ).toBe(false);
    expect(
      blockDropsOnTaskClose({ kind: 'missed', start: at(8, 9) }, NOW)
    ).toBe(false);
    expect(
      blockDropsOnTaskClose({ kind: 'logged', start: at(8, 14) }, NOW)
    ).toBe(false);
  });
});

describe('shouldShowSessionTime', () => {
  it('keeps time on wide calendars, live drags, and narrow Day/3-day/Month views, hiding only narrow Week', () => {
    expect(
      shouldShowSessionTime({ isNarrow: false, viewType: 'timeGridWeek' })
    ).toBe(true);
    expect(
      shouldShowSessionTime({ isNarrow: true, viewType: 'timeGridDay' })
    ).toBe(true);
    expect(
      shouldShowSessionTime({ isNarrow: true, viewType: 'timeGridThreeDay' })
    ).toBe(true);
    expect(
      shouldShowSessionTime({ isNarrow: true, viewType: 'dayGridMonth' })
    ).toBe(true);
    expect(
      shouldShowSessionTime({ isNarrow: true, viewType: 'timeGridWeek' })
    ).toBe(false);
    expect(
      shouldShowSessionTime({
        isNarrow: true,
        viewType: 'timeGridWeek',
        isLiveDrag: true,
      })
    ).toBe(true);
  });
});

describe('blockShowsRunningTimer', () => {
  const futureBlock = {
    id: 'session-future',
    taskId: 'task-1',
    kind: 'planned' as const,
    start: at(8, 14),
    end: at(8, 15),
  };
  const currentBlock = {
    id: 'session-now',
    taskId: 'task-1',
    kind: 'planned' as const,
    start: at(8, 11),
    end: at(8, 13),
  };
  const missedBlock = {
    id: 'session-missed',
    taskId: 'task-1',
    kind: 'missed' as const,
    start: at(8, 9),
    end: at(8, 10),
  };
  const loggedBlock = {
    id: 'entry-1',
    taskId: 'task-1',
    kind: 'logged' as const,
    start: at(8, 11),
    end: at(8, 13),
  };

  it('shows the count on the planned or missed block the timer was started from, even outside now', () => {
    const timer = { taskId: 'task-1', plannedSessionId: 'session-future' };
    expect(blockShowsRunningTimer(futureBlock, timer, NOW.getTime())).toBe(
      true
    );
    expect(blockShowsRunningTimer(currentBlock, timer, NOW.getTime())).toBe(
      false
    );
    expect(blockShowsRunningTimer(loggedBlock, timer, NOW.getTime())).toBe(
      false
    );

    const missedTimer = {
      taskId: 'task-1',
      plannedSessionId: 'session-missed',
    };
    expect(
      blockShowsRunningTimer(missedBlock, missedTimer, NOW.getTime())
    ).toBe(true);
  });

  it('falls back to whichever non-logged block spans now when the timer has no planned session', () => {
    const timer = { taskId: 'task-1', plannedSessionId: null };
    expect(blockShowsRunningTimer(currentBlock, timer, NOW.getTime())).toBe(
      true
    );
    expect(blockShowsRunningTimer(futureBlock, timer, NOW.getTime())).toBe(
      false
    );
    expect(blockShowsRunningTimer(loggedBlock, timer, NOW.getTime())).toBe(
      false
    );
    expect(
      blockShowsRunningTimer(
        currentBlock,
        { taskId: 'other-task', plannedSessionId: null },
        NOW.getTime()
      )
    ).toBe(false);
    expect(blockShowsRunningTimer(currentBlock, undefined, NOW.getTime())).toBe(
      false
    );
  });
});

describe('sessionBlockLayout', () => {
  it('uses single-line at 15m, compact at 30m, and standard above 30m', () => {
    expect(sessionBlockLayout(at(8, 11, 15), at(8, 11, 30))).toBe(
      'single-line'
    );
    expect(sessionBlockLayout(at(8, 10, 0), at(8, 10, 30))).toBe('compact');
    expect(sessionBlockLayout(at(8, 12, 0), at(8, 12, 45))).toBe('standard');
    expect(sessionBlockLayout(at(8, 12, 0), at(8, 13, 0))).toBe('standard');
  });
});

describe('sessionStatusTone', () => {
  it('maps task status to its rail tone', () => {
    expect(sessionStatusTone(undefined)).toBe('open');
    expect(sessionStatusTone({ completed: false })).toBe('open');
    expect(
      sessionStatusTone({
        completed: false,
        statusId: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
      })
    ).toBe('in-progress');
    expect(
      sessionStatusTone({
        completed: false,
        statusId: PROPERTY_OPTION_IDS.STATUS.IN_REVIEW,
      })
    ).toBe('in-review');
    expect(sessionStatusTone({ completed: true })).toBe('completed');
    expect(
      sessionStatusTone({
        completed: false,
        statusId: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
      })
    ).toBe('completed');
  });
});

describe('nextPlannedSessionByTask & sidebarPlannedLabel', () => {
  it('picks the earliest not-yet-ended session per task', () => {
    const picked = nextPlannedSessionByTask(
      [
        {
          id: 'ended',
          taskId: 'task-a',
          startsAt: at(8, 9).toISOString(),
          endsAt: at(8, 10).toISOString(),
        },
        {
          id: 'later',
          taskId: 'task-a',
          startsAt: at(10, 14).toISOString(),
          endsAt: at(10, 15).toISOString(),
        },
        {
          id: 'sooner',
          taskId: 'task-a',
          startsAt: at(8, 14).toISOString(),
          endsAt: at(8, 15).toISOString(),
        },
        {
          id: 'active',
          taskId: 'task-b',
          startsAt: at(8, 11, 30).toISOString(),
          endsAt: at(8, 12, 30).toISOString(),
        },
      ],
      NOW
    );
    expect(picked.get('task-a')?.id).toBe('sooner');
    expect(picked.get('task-b')?.id).toBe('active');
    expect(picked.size).toBe(2);
  });

  it('formats same-day planned time with clock time, coming week as weekday, and later as date', () => {
    const formatTime = (date: Date) => `${date.getHours()}:00`;
    expect(sidebarPlannedLabel(at(8, 14), NOW, 'en-US', formatTime)).toBe(
      '14:00'
    );
    expect(sidebarPlannedLabel(at(10, 14), NOW, 'en-US', formatTime)).toBe(
      'Thu'
    );
    expect(sidebarPlannedLabel(at(18, 14), NOW, 'en-US', formatTime)).toBe(
      'Dec 18'
    );
    expect(
      sidebarPlannedLabel(new Date(2027, 0, 5, 10), NOW, 'en-US', formatTime)
    ).toBe('Jan 5, 2027');
  });
});

describe('session-edit', () => {
  it('moves to another day while preserving start clock time and duration', () => {
    const next = changeSessionDay(
      at(8, 12, 30),
      at(8, 14, 0),
      new Date(2026, 11, 11)
    );
    expect(next).toEqual({
      start: at(11, 12, 30),
      end: at(11, 14, 0),
    });
  });

  it('shifts start time on the same day while preserving duration', () => {
    const next = changeSessionStart(at(8, 12, 0), at(8, 13, 30), '15:15');
    expect(next).toEqual({
      start: at(8, 15, 15),
      end: at(8, 16, 45),
    });
    expect(
      changeSessionStart(at(8, 12, 0), at(8, 13, 0), 'invalid')
    ).toBeUndefined();
  });

  it('updates end time and rolls into the next day when ending past midnight', () => {
    expect(
      changeSessionEnd(at(8, 12, 0), { value: '13:30', dayOffset: 0 })
    ).toEqual({
      start: at(8, 12, 0),
      end: at(8, 13, 30),
    });
    expect(
      changeSessionEnd(at(8, 23, 0), { value: '00:30', dayOffset: 1 })
    ).toEqual({
      start: at(8, 23, 0),
      end: at(9, 0, 30),
    });
    expect(
      changeSessionEnd(at(8, 23, 0), { value: '00:30', dayOffset: 0 })
    ).toEqual({
      start: at(8, 23, 0),
      end: at(9, 0, 30),
    });
  });

  it('updates duration in minutes and rejects non-positive durations', () => {
    expect(changeSessionDuration(at(8, 12, 0), 45)).toEqual({
      start: at(8, 12, 0),
      end: at(8, 12, 45),
    });
    expect(changeSessionDuration(at(8, 12, 0), 0)).toBeUndefined();
    expect(changeSessionDuration(at(8, 12, 0), -15)).toBeUndefined();
    expect(
      changeSessionDuration(at(8, 12, 0), MAX_SESSION_MINUTES + 1)
    ).toBeUndefined();
  });

  it('rejects nonexistent DST gap clock times instead of silently shifting them', () => {
    // Simulate a spring-forward gap where requesting 02:30 produces 03:30.
    expect(
      buildCheckedLocalDateTime(
        '2027-03-14',
        '02:30',
        (year, month, day, _hour, minute) =>
          new Date(year, month, day, 3, minute, 0, 0)
      )
    ).toBeUndefined();
    expect(buildCheckedLocalDateTime('2026-12-08', '14:15')).toEqual(
      at(8, 14, 15)
    );
  });

  it('builds end-time options within the 24-hour maximum', () => {
    const options = sessionEndTimeOptions(at(8, 10, 0), '24-hour');
    expect(options.length).toBeGreaterThan(0);
    for (const option of options) {
      const span = changeSessionEnd(at(8, 10, 0), option);
      expect(span).toBeDefined();
      const minutes = (span!.end.getTime() - span!.start.getTime()) / 60_000;
      expect(minutes).toBeGreaterThan(0);
      expect(minutes).toBeLessThanOrEqual(MAX_SESSION_MINUTES);
    }
  });

  it('treats spans matching to the minute as equal', () => {
    expect(
      sameSessionSpan(
        { start: new Date(2026, 11, 8, 12, 0, 10), end: at(8, 13, 0) },
        { start: new Date(2026, 11, 8, 12, 0, 45), end: at(8, 13, 0) }
      )
    ).toBe(true);
    expect(
      sameSessionSpan(
        { start: at(8, 12, 0), end: at(8, 13, 0) },
        { start: at(8, 12, 0), end: at(8, 13, 15) }
      )
    ).toBe(false);
  });
});
