import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import {
  isClosedCategory,
  isCompletedCategory,
  selectedOption,
  systemTaskStatusId,
  type TaskStatus,
  type TaskStatusCategory,
  taskStatusCategory,
} from '@property/utils/task-status';
import { storedDateInstant } from '@property/utils/whole-day';
import type { TaskEntityWithProperties } from '../types/entity';
import {
  getTaskPropertyByDefinitionId,
  isEntityReferenceArray,
} from './task-entity-references';

export { getTaskReferencedEntityIds } from './task-entity-references';

function getTaskDate(
  entity: TaskEntityWithProperties,
  definitionId: string
): string | undefined {
  const value = entity.properties?.find(
    (property) => property.definition.id === definitionId
  )?.value;
  return value?.type === 'Date' && typeof value.value === 'string'
    ? storedDateInstant(value.value, value.has_time)
    : undefined;
}

/** The stored due-date instant; absent and cleared DATE values are undated. */
export function getTaskDueDate(
  entity: TaskEntityWithProperties
): string | undefined {
  return getTaskDate(entity, SYSTEM_PROPERTY_IDS.DUE_DATE);
}

/** The stored start-date instant; absent and cleared DATE values are undated. */
export function getTaskStartDate(
  entity: TaskEntityWithProperties
): string | undefined {
  return getTaskDate(entity, SYSTEM_PROPERTY_IDS.START_DATE);
}

export const TASK_STATUS_OPTIONS = [
  { value: PROPERTY_OPTION_IDS.STATUS.NOT_STARTED, label: 'Not Started' },
  { value: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS, label: 'In Progress' },
  { value: PROPERTY_OPTION_IDS.STATUS.IN_REVIEW, label: 'In Review' },
  { value: PROPERTY_OPTION_IDS.STATUS.COMPLETED, label: 'Completed' },
  { value: PROPERTY_OPTION_IDS.STATUS.CANCELED, label: 'Canceled' },
] as const;

export const TASK_PRIORITY_OPTIONS = [
  { value: PROPERTY_OPTION_IDS.PRIORITY.URGENT, label: 'Urgent' },
  { value: PROPERTY_OPTION_IDS.PRIORITY.HIGH, label: 'High' },
  { value: PROPERTY_OPTION_IDS.PRIORITY.MEDIUM, label: 'Medium' },
  { value: PROPERTY_OPTION_IDS.PRIORITY.LOW, label: 'Low' },
] as const;

const PROPERTY_OPTION_LABELS: Record<string, string> = {
  ...Object.fromEntries(TASK_STATUS_OPTIONS.map((o) => [o.value, o.label])),
  ...Object.fromEntries(TASK_PRIORITY_OPTIONS.map((o) => [o.value, o.label])),
};

export const getPropertyOptionLabel = (
  option: TaskStatus
): string | undefined => {
  const id = typeof option === 'string' ? option : option.id;
  return PROPERTY_OPTION_LABELS[systemTaskStatusId(option) ?? id];
};

const isStringArray = (value: unknown): value is string[] => {
  return (
    Array.isArray(value) && value.every((item) => typeof item === 'string')
  );
};

/**
 * Extracts assignee user ids from task properties.
 */
export const getTaskAssigneeIds = (
  entity: TaskEntityWithProperties
): string[] => {
  const assigneesProperty = getTaskPropertyByDefinitionId(
    entity,
    SYSTEM_PROPERTY_IDS.ASSIGNEES
  );

  if (!assigneesProperty?.value) {
    return [];
  }

  const value = assigneesProperty.value;
  if (
    value.type !== 'EntityReference' ||
    !isEntityReferenceArray(value.value)
  ) {
    return [];
  }

  return value.value
    .filter((reference) => reference.entity_type === 'USER')
    .map((reference) => reference.entity_id);
};

/**
 * Whether one of a task's custom entity properties, a team's or a person's
 * own, references the entity. Built-in properties and database columns are
 * not custom properties.
 */
export const taskCustomPropertyReferences = (
  entity: TaskEntityWithProperties,
  entityType: string,
  entityId: string
): boolean => {
  return (entity.properties ?? []).some(({ definition, value }) => {
    if (definition.data_type !== 'ENTITY') return false;

    // Rows read over GraphQL carry no owner, so the built-in flag decides.
    if (definition.is_system || definition.owner.scope === 'database') {
      return false;
    }

    if (
      value?.type !== 'EntityReference' ||
      !isEntityReferenceArray(value.value)
    ) {
      return false;
    }

    return value.value.some(
      (reference) =>
        reference.entity_type === entityType && reference.entity_id === entityId
    );
  });
};

/**
 * Gets the status option id from task properties.
 */
export const getTaskStatusOptionId = (
  entity: TaskEntityWithProperties
): string | undefined => {
  const statusProperty = getTaskPropertyByDefinitionId(
    entity,
    SYSTEM_PROPERTY_IDS.STATUS
  );

  if (!statusProperty?.value) {
    return undefined;
  }

  const value = statusProperty.value;
  if (value.type !== 'SelectOption' || !isStringArray(value.value)) {
    return undefined;
  }

  return value.value[0];
};

/**
 * The task's Status option, with the group and source the server sent for it.
 */
export const getTaskStatus = (
  entity: TaskEntityWithProperties
): TaskStatus | undefined => {
  const status = getTaskPropertyByDefinitionId(
    entity,
    SYSTEM_PROPERTY_IDS.STATUS
  );
  const value = status?.value;
  if (value?.type !== 'SelectOption' || !isStringArray(value.value)) {
    return undefined;
  }
  return selectedOption(status?.selected_options, value.value[0]);
};

/**
 * Gets the priority option id from task properties.
 */
export const getTaskPriorityOptionId = (
  entity: TaskEntityWithProperties
): string | undefined => {
  const priorityProperty = getTaskPropertyByDefinitionId(
    entity,
    SYSTEM_PROPERTY_IDS.PRIORITY
  );

  if (!priorityProperty?.value) {
    return undefined;
  }

  const value = priorityProperty.value;
  if (value.type !== 'SelectOption' || !isStringArray(value.value)) {
    return undefined;
  }

  return value.value[0];
};

export const isTaskCompleted = (entity: TaskEntityWithProperties): boolean =>
  isCompletedCategory(getStatusCategory(entity));

/** A present Status assignment wins over the stored subtype completion hint. */
export const getStatusCategory = (
  entity: TaskEntityWithProperties
): TaskStatusCategory | undefined => {
  const status = getTaskPropertyByDefinitionId(
    entity,
    SYSTEM_PROPERTY_IDS.STATUS
  );
  if (status) {
    const value = status.value;
    if (
      value?.type !== 'SelectOption' ||
      !isStringArray(value.value) ||
      value.value.length !== 1
    )
      return undefined;
    return taskStatusCategory(
      selectedOption(status.selected_options, value.value[0])
    );
  }
  return entity.subType?.is_completed === true ? 'completed' : undefined;
};

/** Whether a task has a completed or canceled status. */
export const isTaskClosed = (entity: TaskEntityWithProperties): boolean =>
  isClosedCategory(getStatusCategory(entity));

/**
 * Checks if the current user is assigned to the task.
 * If a task has no assignees, it is treated as visible to everyone.
 */
export const isCurrentUserAssigned = (
  entity: TaskEntityWithProperties,
  currentUserId: string | undefined
): boolean => {
  if (!currentUserId) {
    return false;
  }

  const assigneeIds = getTaskAssigneeIds(entity);
  if (assigneeIds.length === 0) {
    return true;
  }

  return assigneeIds.includes(currentUserId);
};
