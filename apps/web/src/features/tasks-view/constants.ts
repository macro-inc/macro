import type { SortDefinition } from '@app/features/soup';
import {
  compareSoupNames,
  type SortSelection,
  sortItems,
} from '@app/features/soup/collection/transforms';
import { t } from '@app/lib/i18n';
import { compareDateDesc } from '@core/util/date';
import type { TaskEntityWithProperties } from '@entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyDefinitionDomain } from '@property/types';
import { propertyDateSortKey, propertySortKey } from '@property/utils/sort';
import { match } from 'ts-pattern';
import type { TaskStartDateBucket } from './core/task-due-date';
import type { ProjectTab, TaskGroupBy, TaskSortId, TasksTab } from './types';

export type TaskTabItem = {
  id: TasksTab;
  label: string;
};

export const BUILT_IN_TASK_TABS: TaskTabItem[] = [
  {
    id: 'my-tasks',
    get label() {
      return t('viewMenus.myTasks');
    },
  },
  {
    id: 'team-tasks',
    get label() {
      return t('viewMenus.allTasks');
    },
  },
  {
    id: 'created-by-me',
    get label() {
      return t('viewMenus.createdByMe');
    },
  },
];

export const PROJECT_TABS: (TaskTabItem & { id: ProjectTab })[] = [
  {
    id: 'my-projects',
    get label() {
      return t('viewMenus.myProjects');
    },
  },
  {
    id: 'projects',
    get label() {
      return t('viewMenus.allProjects');
    },
  },
  {
    id: 'created-projects',
    get label() {
      return t('viewMenus.createdByMe');
    },
  },
];

export const TASK_TABS: TaskTabItem[] = [
  ...BUILT_IN_TASK_TABS,
  ...PROJECT_TABS,
];

export const TASK_DEFAULT_GROUP_BY: Record<TasksTab, TaskGroupBy> = {
  'my-tasks': 'priority',
  'created-by-me': 'status',
  'team-tasks': 'priority',
  projects: 'status',
  'my-projects': 'status',
  'created-projects': 'status',
};

export const TASK_GROUP_OPTIONS: {
  id: TaskGroupBy;
  label: string;
}[] = [
  {
    id: 'none',
    get label() {
      return t('viewMenus.groupNone');
    },
  },
  {
    id: 'status',
    get label() {
      return t('viewMenus.status');
    },
  },
  {
    id: 'priority',
    get label() {
      return t('viewMenus.priority');
    },
  },
  {
    id: 'assignee',
    get label() {
      return t('viewMenus.assignee');
    },
  },
  {
    id: 'project',
    get label() {
      return t('viewMenus.project');
    },
  },
  {
    id: 'date',
    get label() {
      return t('viewMenus.date');
    },
  },
  {
    id: 'due_date',
    get label() {
      return t('viewMenus.dueDate');
    },
  },
  {
    id: 'start_date',
    get label() {
      return t('viewMenus.startDate');
    },
  },
];

export const TASK_SORT_DEFINITIONS: SortDefinition<
  TaskEntityWithProperties,
  TaskSortId
>[] = [
  {
    id: 'updated_at',
    compare: (left, right) =>
      compareDateDesc(
        left.sortTs ?? left.updatedAt,
        right.sortTs ?? right.updatedAt
      ),
  },
  {
    id: 'created_at',
    compare: (left, right) =>
      compareDateDesc(
        left.sortTs ?? left.createdAt,
        right.sortTs ?? right.createdAt
      ),
  },
  {
    id: 'viewed_at',
    compare: (left, right) =>
      compareDateDesc(
        left.sortTs ?? left.viewedAt,
        right.sortTs ?? right.viewedAt
      ),
  },
];

export type TaskPropertySort = {
  propertyDefinitionId: string;
  direction: 'asc' | 'desc';
};

export const TASK_SORT_OPTIONS: {
  id: TaskSortId;
  label: string;
  property?: TaskPropertySort;
  /** Unselected direction for sorts without a property. */
  direction?: 'asc' | 'desc';
}[] = [
  {
    id: 'viewed_at',
    get label() {
      return t('tasksView.sortViewed');
    },
  },
  {
    id: 'updated_at',
    get label() {
      return t('viewMenus.updated');
    },
  },
  {
    id: 'created_at',
    get label() {
      return t('viewMenus.created');
    },
  },
  {
    id: 'title',
    get label() {
      return t('viewMenus.sortTitle');
    },
    direction: 'asc',
  },
  {
    id: 'status',
    get label() {
      return t('viewMenus.status');
    },
    property: {
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
      direction: 'asc',
    },
  },
  {
    id: 'priority',
    get label() {
      return t('viewMenus.priority');
    },
    property: {
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.PRIORITY,
      direction: 'desc',
    },
  },
  {
    id: 'due_date_earliest',
    get label() {
      return t('tasksView.sortDueSoonest');
    },
    property: {
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.DUE_DATE,
      direction: 'asc',
    },
  },
  {
    id: 'due_date_latest',
    get label() {
      return t('tasksView.sortDueFurthestAway');
    },
    property: {
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.DUE_DATE,
      direction: 'desc',
    },
  },
  {
    id: 'start_date_earliest',
    get label() {
      return t('viewMenus.sortStartsSoonest');
    },
    property: {
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.START_DATE,
      direction: 'asc',
    },
  },
  {
    id: 'start_date_latest',
    get label() {
      return t('viewMenus.sortStartsFurthestAway');
    },
    property: {
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.START_DATE,
      direction: 'desc',
    },
  },
];

/** A Start date group or filter choice as the interface language reads it. */
export function taskStartDateBucketLabel(bucket: TaskStartDateBucket): string {
  return match(bucket)
    .with('started', () => t('viewMenus.startDateStarted'))
    .with('today', () => t('viewMenus.startDateToday'))
    .with('tomorrow', () => t('viewMenus.startDateTomorrow'))
    .with('next_7_days', () => t('viewMenus.startDateNext7Days'))
    .with('later', () => t('viewMenus.startDateLater'))
    .with('no_start_date', () => t('viewMenus.noStartDate'))
    .exhaustive();
}

const START_DATE_SORTS: readonly TaskSortId[] = [
  'start_date_earliest',
  'start_date_latest',
];

/** The sort choices offered: Start date ones only with start dates on. */
export function taskSortOptions(startDates: boolean) {
  return startDates
    ? TASK_SORT_OPTIONS
    : TASK_SORT_OPTIONS.filter(
        (option) => !START_DATE_SORTS.includes(option.id)
      );
}

/** The grouping choices offered: Start date only with start dates on. */
export function taskGroupOptions(startDates: boolean) {
  return startDates
    ? TASK_GROUP_OPTIONS
    : TASK_GROUP_OPTIONS.filter((option) => option.id !== 'start_date');
}

/** The grouping a view runs with when start dates are off. */
export function withoutStartDateGrouping(
  groupBy: TaskGroupBy,
  tab: TasksTab
): TaskGroupBy {
  return groupBy === 'start_date' ? TASK_DEFAULT_GROUP_BY[tab] : groupBy;
}

/** The sort a view runs with when start dates are off. */
export function withoutStartDateSort(
  sort: SortSelection<TaskSortId>[]
): SortSelection<TaskSortId>[] {
  const primary = sort[0];
  return primary && START_DATE_SORTS.includes(primary.id)
    ? [{ id: 'updated_at' }]
    : sort;
}

/**
 * Date sorts keep tasks without the date last whichever way they run, so
 * they are never reversed.
 */
export function isTaskDateSort(id: TaskSortId): boolean {
  return id.startsWith('due_date_') || id.startsWith('start_date_');
}

/**
 * Whether a list query rerun for a text search keeps this sort. It swaps a
 * date sort for Updated, newest first.
 */
export function searchKeepsTaskSort(id: TaskSortId): boolean {
  return !isTaskDateSort(id);
}

export function taskPropertySort(id: TaskSortId): TaskPropertySort | undefined {
  return TASK_SORT_OPTIONS.find((option) => option.id === id)?.property;
}

/** The direction a sort runs in before the viewer reverses it. */
export function taskSortDirection(id: TaskSortId): 'asc' | 'desc' {
  const option = TASK_SORT_OPTIONS.find((item) => item.id === id);
  return option?.property?.direction ?? option?.direction ?? 'desc';
}

/** Matches the server's `name` order: case-insensitive, then newest update and descending ID. */
function sortTasksByTitle(
  items: TaskEntityWithProperties[],
  ascending: boolean
): TaskEntityWithProperties[] {
  return [...items].sort((left, right) => {
    const names = compareSoupNames(left.name, right.name);
    // Missing names stay last whichever way the names run.
    if (names) {
      const missing = left.name == null || right.name == null;
      return ascending || missing ? names : -names;
    }
    const updated =
      (propertyDateSortKey(right.updatedAt) ?? 0) -
      (propertyDateSortKey(left.updatedAt) ?? 0);
    if (updated) return updated;
    if (left.id === right.id) return 0;
    return left.id > right.id ? -1 : 1;
  });
}

/**
 * Property order matches Soup: missing last, then newest update and
 * descending ID. `timeZone` is the one the list's Soup input sent.
 */
export function sortTasks(
  items: TaskEntityWithProperties[],
  selections: SortSelection<TaskSortId>[],
  definitions?: ReadonlyMap<string, PropertyDefinitionDomain>,
  timeZone?: string
): TaskEntityWithProperties[] {
  const selection = selections[0];
  if (selection?.id === 'title') {
    return sortTasksByTitle(items, !selection.reversed);
  }
  const propertySort = selection && taskPropertySort(selection.id);
  if (!propertySort) return sortItems(items, selections, TASK_SORT_DEFINITIONS);
  const definition = definitions?.get(propertySort.propertyDefinitionId);
  // Keep server order until selectable option metadata is available.
  if (selection.id === 'status' || selection.id === 'priority') {
    if (!definition?.options) return items;
  }
  let ascending = propertySort.direction === 'asc';
  if (selection.reversed && !isTaskDateSort(selection.id))
    ascending = !ascending;
  const key = (item: TaskEntityWithProperties) =>
    propertySortKey(
      item.properties?.find(
        (property) =>
          property.definition.id === propertySort.propertyDefinitionId
      ),
      definition?.options,
      timeZone
    );
  return [...items].sort((left, right) => {
    const a = key(left);
    const b = key(right);
    if (a === undefined && b !== undefined) return 1;
    if (a !== undefined && b === undefined) return -1;
    if (a !== undefined && b !== undefined && a !== b)
      return ascending ? a - b : b - a;
    const updated =
      (propertyDateSortKey(right.updatedAt) ?? 0) -
      (propertyDateSortKey(left.updatedAt) ?? 0);
    if (updated) return updated;
    if (left.id === right.id) return 0;
    return left.id > right.id ? -1 : 1;
  });
}
