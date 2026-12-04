import type { GanttCreation } from '@app/components/gantt/create-gantt-creation';
import {
  type GanttTimedEnd,
  toGanttInstant,
} from '@app/components/gantt/gantt-time';
import type { TaskEntityWithProperties } from '@entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import {
  type DateField,
  type RescheduledEnd,
  rescheduledStartDue,
} from '@property/utils/start-due';
import { storedDateInstant } from '@property/utils/whole-day';

function dateValue(task: TaskEntityWithProperties, definitionId: string) {
  const value = task.properties?.find(
    (property) => property.definition.id === definitionId
  )?.value;
  return value?.type === 'Date' ? value : undefined;
}

function storedDate(task: TaskEntityWithProperties, definitionId: string) {
  const value = dateValue(task, definitionId);
  return typeof value?.value === 'string'
    ? storedDateInstant(value.value, value.has_time)
    : value?.value;
}

/**
 * Timeline dates come from the existing task payload, not another query. With
 * start dates on, a bar starts at the Start Date. A task without one starts at
 * its created date, or at its due date when that came first, as if it had
 * been created then.
 */
export function taskGanttDates(
  task: TaskEntityWithProperties,
  startDates = false
) {
  const start = startDates
    ? storedDate(task, SYSTEM_PROPERTY_IDS.START_DATE)
    : undefined;
  const end = storedDate(task, SYSTEM_PROPERTY_IDS.DUE_DATE);
  return {
    start: start ?? (dueBeforeCreation(task) ? end : task.createdAt),
    end,
  };
}

function dueBeforeCreation(task: TaskEntityWithProperties): boolean {
  const created = toGanttInstant(task.createdAt);
  const due = toGanttInstant(storedDate(task, SYSTEM_PROPERTY_IDS.DUE_DATE));
  return !!created && !!due && due < created;
}

/**
 * The saves a timeline drag of the task makes (`rescheduledStartDue`), with
 * start dates on. A bar drawn from its due date also saves the start it
 * showed when only its end moved; without it, the start would follow the new
 * due date.
 */
export function taskGanttRescheduledEnds(
  task: TaskEntityWithProperties,
  range: GanttCreation
): RescheduledEnd[] {
  const dates = taskGanttDates(task, true);
  if (dates.start == null) return [];
  const ends = rescheduledStartDue(
    {
      start: new Date(dates.start),
      due: dates.end ? new Date(dates.end) : null,
      wholeDay: taskGanttWholeDay(task),
    },
    range
  );
  const startsAtDue =
    storedDate(task, SYSTEM_PROPERTY_IDS.START_DATE) == null &&
    dueBeforeCreation(task);
  if (
    !startsAtDue ||
    !ends.length ||
    ends.some(({ field }) => field === 'start')
  )
    return ends;
  return [
    { field: 'start', value: range.start, hasTime: !range.allDay },
    ...ends,
  ];
}

function hasTime(task: TaskEntityWithProperties, definitionId: string) {
  const value = dateValue(task, definitionId);
  return !!value && 'has_time' in value && value.has_time === true;
}

/** Whether the task's Start Date or Due Date has its time of day set. */
export function taskGanttTimed(task: TaskEntityWithProperties): boolean {
  return (
    hasTime(task, SYSTEM_PROPERTY_IDS.START_DATE) ||
    hasTime(task, SYSTEM_PROPERTY_IDS.DUE_DATE)
  );
}

/** With both ends set and only one of them timed, the end saved as a day. */
export function taskGanttWholeDay(
  task: TaskEntityWithProperties
): DateField | undefined {
  if (
    storedDate(task, SYSTEM_PROPERTY_IDS.START_DATE) == null ||
    storedDate(task, SYSTEM_PROPERTY_IDS.DUE_DATE) == null
  )
    return undefined;
  const start = hasTime(task, SYSTEM_PROPERTY_IDS.START_DATE);
  const due = hasTime(task, SYSTEM_PROPERTY_IDS.DUE_DATE);
  if (start === due) return undefined;
  return start ? 'due' : 'start';
}

/** `taskGanttWholeDay` as a timeline bar names its ends. */
export function taskGanttWholeDayEnd(
  task: TaskEntityWithProperties
): GanttTimedEnd | undefined {
  const end = taskGanttWholeDay(task);
  return end === 'due' ? 'end' : end;
}
