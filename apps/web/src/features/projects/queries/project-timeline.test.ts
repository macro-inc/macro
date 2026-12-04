import {
  deriveGanttRange,
  ganttBarGeometry,
  toGanttDay,
} from '@app/components/gantt/gantt-date';
import { ganttTimedBarGeometry } from '@app/components/gantt/gantt-time';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { describe, expect, it } from 'vitest';
import type { Project } from '../core/project';
import {
  projectTimelineDates,
  projectTimelineRescheduledEnds,
  projectTimelineTimed,
  projectTimelineWholeDay,
  projectTimelineWholeDayEnd,
} from './project-timeline';

const CREATED = '2026-11-10T09:12:00Z';

function row(dates: {
  start?: { value: Date; hasTime?: boolean };
  due?: { value: Date; hasTime?: boolean };
}) {
  const property = (
    propertyDefinitionId: string,
    end: { value: Date; hasTime?: boolean }
  ) =>
    ({
      propertyDefinitionId,
      valueType: 'DATE',
      value: end.value,
      ...(end.hasTime ? { hasTime: true } : {}),
    }) as Property;
  return {
    project: { createdAt: CREATED } as unknown as Project,
    properties: [
      ...(dates.start
        ? [property(SYSTEM_PROPERTY_IDS.START_DATE, dates.start)]
        : []),
      ...(dates.due ? [property(SYSTEM_PROPERTY_IDS.DUE_DATE, dates.due)] : []),
    ],
  };
}

const START = new Date('2026-11-23T05:00:00Z');
const DUE = new Date('2026-11-27T05:00:00Z');

describe('projectTimelineDates', () => {
  it('starts a bar at the Start Date with start dates on, else at the created date', () => {
    const withStart = row({ start: { value: START }, due: { value: DUE } });
    expect(projectTimelineDates(withStart, true)).toEqual({
      start: START,
      end: DUE,
    });
    expect(projectTimelineDates(withStart)).toEqual({
      start: CREATED,
      end: DUE,
    });
    expect(projectTimelineDates(row({ due: { value: DUE } }), true)).toEqual({
      start: CREATED,
      end: DUE,
    });
  });

  it('starts a project without a start that was due before it was created at its due date', () => {
    for (const due of [
      { value: new Date('2026-10-20T16:00:00Z'), hasTime: true },
      { value: new Date('2026-10-21T05:00:00Z') },
      { value: new Date('2026-11-10T08:00:00Z'), hasTime: true },
    ]) {
      for (const startDates of [true, false]) {
        const dates = projectTimelineDates(row({ due }), startDates);
        expect(dates).toEqual({ start: due.value, end: due.value });
        const range = deriveGanttRange([dates], CREATED);
        expect(range.start).toBeLessThanOrEqual(toGanttDay(due.value)!);
        expect(ganttBarGeometry(dates, range, 40)).toMatchObject({
          kind: 'scheduled',
          start: toGanttDay(due.value),
          end: toGanttDay(due.value),
          width: 40,
        });
      }
    }
  });

  it('draws a timed due date before creation as a mark at its time', () => {
    const at = new Date('2026-11-03T16:00:00Z');
    const dates = projectTimelineDates(
      row({ due: { value: at, hasTime: true } }),
      true
    );
    expect(dates).toEqual({ start: at, end: at });
    expect(
      ganttTimedBarGeometry(
        { start: at, end: at },
        deriveGanttRange([dates], CREATED),
        40
      )
    ).toMatchObject({ kind: 'scheduled', width: 6 });
  });

  it('keeps a Start Date after the due date, which the timeline reports', () => {
    const start = new Date('2026-11-12T05:00:00Z');
    const due = new Date('2026-11-08T05:00:00Z');
    const dates = projectTimelineDates(
      row({ start: { value: start }, due: { value: due } }),
      true
    );
    expect(dates).toEqual({ start, end: due });
    expect(
      ganttBarGeometry(dates, deriveGanttRange([dates], CREATED), 40).kind
    ).toBe('reversed');
  });

  it('marks a bar timed when either end has a time, and names the end without one', () => {
    const mixed = row({
      start: { value: START },
      due: { value: DUE, hasTime: true },
    });
    expect(projectTimelineTimed(mixed)).toBe(true);
    expect(projectTimelineWholeDay(mixed)).toBe('start');
    expect(projectTimelineWholeDayEnd(mixed)).toBe('start');
    const wholeDayDue = row({
      start: { value: START, hasTime: true },
      due: { value: DUE },
    });
    expect(projectTimelineWholeDayEnd(wholeDayDue)).toBe('end');
    const wholeDays = row({ start: { value: START }, due: { value: DUE } });
    expect(projectTimelineTimed(wholeDays)).toBe(false);
    expect(projectTimelineWholeDay(wholeDays)).toBeUndefined();
  });
});

describe('projectTimelineRescheduledEnds', () => {
  const day = (date: number) => new Date(2026, 9, date);

  it('keeps the start a bar drawn from its due date showed when only its end moves', () => {
    const dueEarly = row({ due: { value: day(21) } });
    expect(
      projectTimelineRescheduledEnds(dueEarly, {
        start: day(21),
        end: day(24),
        allDay: true,
      })
    ).toEqual([
      { field: 'start', value: day(21), hasTime: false },
      { field: 'due', value: day(24), hasTime: false },
    ]);
    expect(
      projectTimelineRescheduledEnds(dueEarly, {
        start: day(21),
        end: day(21),
        allDay: true,
      })
    ).toEqual([]);
  });

  it('keeps the start of a timed due date drawn at its time', () => {
    const at = new Date(2026, 9, 21, 15);
    const later = new Date(2026, 9, 21, 17);
    expect(
      projectTimelineRescheduledEnds(
        row({ due: { value: at, hasTime: true } }),
        { start: at, end: later, allDay: false }
      )
    ).toEqual([
      { field: 'start', value: at, hasTime: true },
      { field: 'due', value: later, hasTime: true },
    ]);
  });

  it('saves only the due date of a bar drawn from the created date', () => {
    expect(
      projectTimelineRescheduledEnds(
        row({ due: { value: new Date(2026, 10, 20) } }),
        { start: new Date(CREATED), end: new Date(2026, 10, 24), allDay: true }
      )
    ).toEqual([
      { field: 'due', value: new Date(2026, 10, 24), hasTime: false },
    ]);
  });
});
