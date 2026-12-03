import type { GanttDate } from '@app/components/gantt/gantt-date';
import {
  type GanttTimedEnd,
  toGanttInstant,
} from '@app/components/gantt/gantt-time';
import type { TaskEntityWithProperties } from '@entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { DateField } from '@property/utils/start-due';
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
    start: start ?? earlier(task.createdAt, end),
    end,
  };
}

function earlier(created: GanttDate, due: GanttDate): GanttDate {
  const createdAt = toGanttInstant(created);
  const dueAt = toGanttInstant(due);
  return createdAt && dueAt && dueAt < createdAt ? due : created;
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
    !dateValue(task, SYSTEM_PROPERTY_IDS.START_DATE) ||
    !dateValue(task, SYSTEM_PROPERTY_IDS.DUE_DATE)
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
