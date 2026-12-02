import type { GanttCreation } from '@app/components/gantt/create-gantt-creation';
import type { GanttGroupMove } from '@app/components/gantt/gantt-group-drag';
import type { TaskEntityWithProperties } from '@entity';
import {
  buildStartDateDefaultProperty,
  soupPropertyToProperty,
} from '@entity/extractors-property/property-helpers';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { selectablePropertyOptions } from '@property/utils/select-options';
import { rescheduledStartDue } from '@property/utils/start-due';
import { taskStatusCategories } from '@property/utils/task-status';
import { toPropertyDefinitionDomain } from '@property/utils/transforms';
import { useListPropertiesQuery } from '@queries/properties/definitions';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { isTaskBoardMove } from '../core/task-board';
import type { TaskGroupBy } from '../types';
import {
  taskBoardMoveValue,
  taskBoardPropertyId,
  toBoardTask,
} from './task-board';
import { taskGanttDates, taskGanttWholeDay } from './task-gantt';
import type { TasksDataSourceItem } from './use-tasks-query';

/** Leaves authorization to property saves, matching task-list editing. */
export function createTaskGanttQueries(options: {
  rows: Accessor<readonly TasksDataSourceItem[]>;
  grouping: Accessor<TaskGroupBy>;
}) {
  const grouping = () => {
    const group = options.grouping();
    return group === 'none' || group === 'date' || group === 'start_date'
      ? undefined
      : group;
  };
  const tasks = createMemo(() => {
    const result = new Map<string, TaskEntityWithProperties>();
    for (const row of options.rows()) {
      if (row.kind === 'entity') result.set(row.entity.id, row.entity);
    }
    return result;
  });
  const definitions = useListPropertiesQuery(() => ({
    scope: 'system',
    includeOptions: true,
  }));
  const statusOptions = createMemo(() => {
    const status = definitions.isSuccess
      ? definitions.data?.find(
          (item) =>
            ('definition' in item ? item.definition.id : item.id) ===
            SYSTEM_PROPERTY_IDS.STATUS
        )
      : undefined;
    return status && 'property_options' in status
      ? status.property_options
      : [];
  });
  const categories = createMemo(() => taskStatusCategories(statusOptions()));
  const groupProperty = createMemo(() => {
    const group = grouping();
    if (!group || !definitions.isSuccess) return;
    const item = definitions.data?.find(
      (item) =>
        ('definition' in item ? item.definition : item).id ===
        taskBoardPropertyId(group)
    );
    if (!item) return;
    const property = toPropertyDefinitionDomain(
      'definition' in item ? item.definition : item,
      'property_options' in item ? item.property_options : []
    );
    const expected =
      group === 'status' || group === 'priority' ? 'SELECT_STRING' : 'ENTITY';
    return property.isSystem &&
      property.owner.scope === 'system' &&
      !property.isMetadata &&
      (!property.specificEntityType ||
        property.specificEntityType === 'TASK') &&
      property.valueType === expected
      ? property
      : undefined;
  });
  const destinations = createMemo(() =>
    options
      .rows()
      .flatMap((row) => (row.kind === 'group-header' ? [row.groupId] : []))
  );
  const [saving, setSaving] = createSignal<string[]>([]);
  const save = useBulkSaveEntityPropertiesMutation();
  const canDrag = (id: string) =>
    tasks().has(id) && !saving().includes(id) && !!groupProperty();

  const resolveMove = (move: GanttGroupMove) => {
    const group = grouping();
    const property = groupProperty();
    const task = tasks().get(move.id);
    // A deadline move needs a day picked for its column, which only the board offers.
    if (
      !group ||
      group === 'due_date' ||
      !property ||
      !task ||
      !canDrag(move.id) ||
      !destinations().includes(move.toGroup)
    )
      return;
    const boardTask = toBoardTask(task, undefined, categories());
    const boardMove = {
      id: move.id,
      fromLane: move.fromGroup,
      toLane: move.toGroup,
    };
    if (!isTaskBoardMove(boardTask, group, boardMove)) return;
    if (
      group === 'assignee' &&
      !move.toGroup &&
      boardTask.assigneeIds.some((id) => id !== move.fromGroup)
    )
      return;
    if (
      (group === 'status' || group === 'priority') &&
      !(
        (!move.toGroup && group === 'priority') ||
        selectablePropertyOptions({
          propertyDefinitionId: property.id,
          options: property.options,
        }).some((option) => option.id === move.toGroup)
      )
    )
      return;
    return { group, property, task, boardMove };
  };

  const canReschedule = (id: string) => {
    const task = tasks().get(id);
    return (
      !!task && !saving().includes(id) && taskGanttDates(task, true).end != null
    );
  };

  return {
    statusOptions,
    statusCategories: categories,
    canDrag,
    canReschedule,
    /** Saves the dates a timeline bar was dropped at, the ends that moved only. */
    async reschedule(id: string, range: GanttCreation) {
      const task = tasks().get(id);
      if (!task || !canReschedule(id))
        throw new Error('Task is no longer editable');
      const end = (definitionId: string) =>
        task.properties?.find(
          (property) => property.definition.id === definitionId
        );
      const start = end(SYSTEM_PROPERTY_IDS.START_DATE);
      const due = end(SYSTEM_PROPERTY_IDS.DUE_DATE);
      if (!due) throw new Error('Task has no due date to move');
      const dates = taskGanttDates(task, true);
      if (dates.start == null) throw new Error('Task has no start to move');
      const ends = rescheduledStartDue(
        {
          start: new Date(dates.start),
          due: dates.end ? new Date(dates.end) : null,
          wholeDay: taskGanttWholeDay(task),
        },
        range
      );
      if (!ends.length) return;
      setSaving((ids) => [...ids, id]);
      try {
        await save.mutateAsync({
          properties: ends.map(({ field, value, hasTime }) => ({
            entityId: id,
            entityType: 'TASK' as const,
            property:
              field === 'due'
                ? soupPropertyToProperty(due)
                : start
                  ? soupPropertyToProperty(start)
                  : buildStartDateDefaultProperty(),
            apiValues: {
              valueType: 'DATE' as const,
              value,
              ...(hasTime ? { hasTime: true } : {}),
            },
          })),
        });
      } finally {
        setSaving((ids) => ids.filter((saved) => saved !== id));
      }
    },
    canMove: (move: GanttGroupMove) => !!resolveMove(move),
    async moveGroup(move: GanttGroupMove) {
      const resolved = resolveMove(move);
      if (!resolved)
        throw new Error('Task or destination is no longer editable');
      const { task, group, property, boardMove } = resolved;
      setSaving((ids) => [...ids, move.id]);
      try {
        await save.mutateAsync({
          properties: [
            {
              entityId: move.id,
              entityType: 'TASK',
              property,
              apiValues: taskBoardMoveValue(task, group, boardMove),
            },
          ],
        });
      } finally {
        setSaving((ids) => ids.filter((id) => id !== move.id));
      }
    },
  };
}
