import type { GanttCreation } from '@app/components/gantt/create-gantt-creation';
import type { GanttTimedEnd } from '@app/components/gantt/gantt-time';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { DateProperty, Property } from '@property/types';
import {
  type DateField,
  type RescheduledEnd,
  rescheduledStartDue,
  startsAtDue,
  type TimelineEnds,
  timelineDates,
} from '@property/utils/start-due';
import type { Project } from '../core/project';

type ProjectTimelineRow = {
  project: Pick<Project, 'createdAt'>;
  properties: readonly Property[];
};

function dateProperty(
  row: ProjectTimelineRow,
  definitionId: string
): DateProperty | undefined {
  const property = row.properties.find(
    (property) => property.propertyDefinitionId === definitionId
  );
  return property?.valueType === 'DATE' ? property : undefined;
}

function timelineEnds(
  row: ProjectTimelineRow,
  startDates: boolean
): TimelineEnds {
  return {
    start: startDates
      ? dateProperty(row, SYSTEM_PROPERTY_IDS.START_DATE)?.value
      : undefined,
    due: dateProperty(row, SYSTEM_PROPERTY_IDS.DUE_DATE)?.value,
    dueHasTime: hasTime(row, SYSTEM_PROPERTY_IDS.DUE_DATE),
    created: row.project.createdAt,
  };
}

/** With start dates on, a bar starts at the Start Date (`timelineDates`). */
export function projectTimelineDates(
  row: ProjectTimelineRow,
  startDates = false
) {
  return timelineDates(timelineEnds(row, startDates));
}

/** The saves a timeline drag of the project makes, with start dates on. */
export function projectTimelineRescheduledEnds(
  row: ProjectTimelineRow,
  range: GanttCreation
): RescheduledEnd[] {
  const dates = projectTimelineDates(row, true);
  if (dates.start == null) return [];
  return rescheduledStartDue(
    {
      start: new Date(dates.start),
      due: dates.end ? new Date(dates.end) : null,
      wholeDay: projectTimelineWholeDay(row),
      startsAtDue: startsAtDue(timelineEnds(row, true)),
    },
    range
  );
}

function hasTime(row: ProjectTimelineRow, definitionId: string) {
  return dateProperty(row, definitionId)?.hasTime === true;
}

/** Whether the project's Start Date or Due Date has its time of day set. */
export function projectTimelineTimed(row: ProjectTimelineRow): boolean {
  return (
    hasTime(row, SYSTEM_PROPERTY_IDS.START_DATE) ||
    hasTime(row, SYSTEM_PROPERTY_IDS.DUE_DATE)
  );
}

/** With both ends set and only one of them timed, the end saved as a day. */
export function projectTimelineWholeDay(
  row: ProjectTimelineRow
): DateField | undefined {
  if (
    dateProperty(row, SYSTEM_PROPERTY_IDS.START_DATE)?.value == null ||
    dateProperty(row, SYSTEM_PROPERTY_IDS.DUE_DATE)?.value == null
  )
    return undefined;
  const start = hasTime(row, SYSTEM_PROPERTY_IDS.START_DATE);
  if (start === hasTime(row, SYSTEM_PROPERTY_IDS.DUE_DATE)) return undefined;
  return start ? 'due' : 'start';
}

/** `projectTimelineWholeDay` as a timeline bar names its ends. */
export function projectTimelineWholeDayEnd(
  row: ProjectTimelineRow
): GanttTimedEnd | undefined {
  const end = projectTimelineWholeDay(row);
  return end === 'due' ? 'end' : end;
}
