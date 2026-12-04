import type { GanttCreation } from '@app/components/gantt/create-gantt-creation';
import type { GanttTimedEnd } from '@app/components/gantt/gantt-time';
import type { TaskEntityWithProperties } from '@entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import {
  type DateField,
  type RescheduledEnd,
  rescheduledStartDue,
  startsAtDue,
  type TimelineEnds,
  timelineDates,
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

function timelineEnds(
  task: TaskEntityWithProperties,
  startDates: boolean
): TimelineEnds {
  return {
    start: startDates
      ? storedDate(task, SYSTEM_PROPERTY_IDS.START_DATE)
      : undefined,
    due: storedDate(task, SYSTEM_PROPERTY_IDS.DUE_DATE),
    dueHasTime: hasTime(task, SYSTEM_PROPERTY_IDS.DUE_DATE),
    created: task.createdAt,
  };
}

/**
 * Timeline dates come from the existing task payload, not another query. With
 * start dates on, a bar starts at the Start Date (`timelineDates`).
 */
export function taskGanttDates(
  task: TaskEntityWithProperties,
  startDates = false
) {
  return timelineDates(timelineEnds(task, startDates));
}

/** The saves a timeline drag of the task makes, with start dates on. */
export function taskGanttRescheduledEnds(
  task: TaskEntityWithProperties,
  range: GanttCreation
): RescheduledEnd[] {
  const dates = taskGanttDates(task, true);
  if (dates.start == null) return [];
  return rescheduledStartDue(
    {
      start: new Date(dates.start),
      due: dates.end ? new Date(dates.end) : null,
      wholeDay: taskGanttWholeDay(task),
      startsAtDue: startsAtDue(timelineEnds(task, true)),
    },
    range
  );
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
