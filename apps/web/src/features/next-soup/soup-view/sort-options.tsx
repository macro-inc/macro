import type { SortConfig } from '@app/features/next-soup/create-sort-state';
import type { SoupEntity } from '@app/features/next-soup/create-soup-state';
import { compareSoupNames } from '@app/features/soup/collection/transforms';
import { t } from '@app/lib/i18n';
import { compareDateDesc } from '@core/util/date';
import type { EntityData, TaskEntityWithProperties } from '@entity';
import { isTaskEntity } from '@entity/types/entity';
import {
  getTaskPriorityOptionId,
  getTaskStatusCategory,
} from '@entity/utils/task-properties';
import CalendarIcon from '@icon/system/regular/calendar.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import EyeIcon from '@icon/system/regular/eye.svg';
import FlagIcon from '@icon/system/regular/flag.svg';
import ListChecksIcon from '@icon/system/regular/list-checks.svg';
import EditIcon from '@icon/system/regular/pencil-simple.svg';
import SortAscendingIcon from '@icon/system/regular/sort-ascending.svg';
import SortDescendingIcon from '@icon/system/regular/sort-descending.svg';
import { PROPERTY_OPTION_IDS } from '@property/constants';
import type { TaskStatusCategories } from '@property/utils/task-status';
import { TaskStatusCategory } from '@service-properties/generated/schemas/taskStatusCategory';
import type { JSX } from 'solid-js';

export type SystemSortOption =
  | 'updated_at'
  | 'created_at'
  | 'viewed_at'
  | 'priority'
  | 'status'
  | 'name';

export interface SortOption {
  value: SystemSortOption;
  label: string;
  icon?: () => JSX.Element;
  /** The sort reversed, as a second click on its column header runs it. */
  reversed?: boolean;
}

// The inbox's order: when the viewer was last notified about each row,
// newest first. Only `notified_at` pages carry the stamp, so a row without
// one (a websocket insert, or a tab served by a recency sort) falls back to
// update recency — which keeps the All and Reminders tabs ordered as before.
function sortByNotifiedAt<T extends EntityData>(a: T, b: T): number {
  if (a.notifiedAt && b.notifiedAt) {
    return compareDateDesc(a.notifiedAt, b.notifiedAt);
  } else if (a.notifiedAt) {
    return -1;
  } else if (b.notifiedAt) {
    return 1;
  }

  return sortByUpdatedAt(a, b);
}

function sortByCreatedAt<T extends EntityData>(a: T, b: T): number {
  return compareDateDesc(a.sortTs ?? a.createdAt, b.sortTs ?? b.createdAt);
}

function sortByUpdatedAt<T extends EntityData>(a: T, b: T) {
  return compareDateDesc(a.sortTs ?? a.updatedAt, b.sortTs ?? b.updatedAt);
}

function sortByViewedAt<T extends EntityData>(a: T, b: T) {
  return compareDateDesc(a.sortTs ?? a.viewedAt, b.sortTs ?? b.viewedAt);
}

// The Recent feed's order: the viewer's latest own mutation, newest first.
// Untouched rows compare as epoch zero and sink below every touched row.
function sortByTouchedAt<T extends EntityData>(a: T, b: T) {
  return compareDateDesc(a.touchedAt, b.touchedAt);
}

/**
 * Soup's `name` order, the one its pages arrive in: names through
 * `compareSoupNames`, rows without one last whichever way the names run, then
 * the newest and the descending id.
 */
function compareByName<T extends EntityData>(
  a: T,
  b: T,
  ascending: boolean
): number {
  const aName = a.name?.trim() || undefined;
  const bName = b.name?.trim() || undefined;
  const names = compareSoupNames(aName, bName);
  if (names) {
    const missing = aName === undefined || bName === undefined;
    return ascending || missing ? names : -names;
  }

  const updated = sortByUpdatedAt(a, b);
  if (updated) return updated;
  if (a.id === b.id) return 0;

  return a.id > b.id ? -1 : 1;
}

/**
 * Priority sort order: Urgent (highest) -> High -> Medium -> Low -> No priority (lowest)
 */
const PRIORITY_ORDER: Record<string, number> = {
  [PROPERTY_OPTION_IDS.PRIORITY.URGENT]: 0,
  [PROPERTY_OPTION_IDS.PRIORITY.HIGH]: 1,
  [PROPERTY_OPTION_IDS.PRIORITY.MEDIUM]: 2,
  [PROPERTY_OPTION_IDS.PRIORITY.LOW]: 3,
};
const NO_PRIORITY_ORDER = 4;

const getPriorityOrder = (priority: string | undefined) => {
  if (!priority) return NO_PRIORITY_ORDER;

  return PRIORITY_ORDER[priority] ?? NO_PRIORITY_ORDER;
};

/** The generated backend category order keeps Backlog first and terminal states last. */
const STATUS_ORDER = Object.values(TaskStatusCategory);

const getStatusOrder = (status: TaskStatusCategory | undefined) => {
  const index = status === undefined ? -1 : STATUS_ORDER.indexOf(status);
  return index < 0 ? STATUS_ORDER.length : index;
};

/**
 * Sort tasks by priority (Urgent first, no priority last).
 * Non-task entities are sorted to the end.
 */
function sortByPriority<T extends EntityData>(a: T, b: T): number {
  // Cast to TaskEntityWithProperties - the getter safely handles missing properties
  const aPriority = getTaskPriorityOptionId(a as TaskEntityWithProperties);
  const bPriority = getTaskPriorityOptionId(b as TaskEntityWithProperties);

  const aOrder = getPriorityOrder(aPriority);
  const bOrder = getPriorityOrder(bPriority);

  if (aOrder !== bOrder) {
    return aOrder - bOrder;
  }

  // Fall back to updated_at for same priority
  return sortByUpdatedAt(a, b);
}

/**
 * Sort tasks by status (Not Started first, Canceled last).
 * Non-task entities are sorted to the end.
 */
export function sortByStatus<T extends EntityData>(
  a: T,
  b: T,
  categories?: TaskStatusCategories
): number {
  const aStatus = isTaskEntity(a)
    ? getTaskStatusCategory(a, categories)
    : undefined;
  const bStatus = isTaskEntity(b)
    ? getTaskStatusCategory(b, categories)
    : undefined;

  const aOrder = getStatusOrder(aStatus);
  const bOrder = getStatusOrder(bStatus);

  if (aOrder !== bOrder) {
    return aOrder - bOrder;
  }

  // Fall back to updated_at for same status
  return sortByUpdatedAt(a, b);
}

export const SORT_CONFIGS = {
  updated_at: {
    id: 'updated_at',
    fn: sortByUpdatedAt,
  },
  created_at: {
    id: 'created_at',
    fn: sortByCreatedAt,
  },
  viewed_at: {
    id: 'viewed_at',
    fn: sortByViewedAt,
  },
  touched_at: {
    id: 'touched_at',
    fn: sortByTouchedAt,
  },
  notified_at: {
    id: 'notified_at',
    fn: sortByNotifiedAt,
  },
  priority: {
    id: 'priority',
    fn: sortByPriority,
  },
  status: {
    id: 'status',
    fn: sortByStatus,
  },
  name: {
    id: 'name',
    fn: (a, b) => compareByName(a, b, true),
    reversedFn: (a, b) => compareByName(a, b, false),
  },
} satisfies Record<string, SortConfig<SoupEntity>>;

const SORT_OPTIONS = [
  {
    value: 'viewed_at',
    get label() {
      return t('viewMenus.sortLastViewed');
    },
    icon: () => <EyeIcon class="size-3.5" />,
  },
  {
    value: 'updated_at',
    get label() {
      return t('viewMenus.sortLastUpdated');
    },
    icon: () => <EditIcon class="size-3.5" />,
  },
  {
    value: 'created_at',
    get label() {
      return t('viewMenus.sortDateCreated');
    },
    icon: () => <CalendarIcon class="size-3.5" />,
  },
  {
    value: 'priority',
    get label() {
      return t('viewMenus.priority');
    },
    icon: () => <FlagIcon class="size-3.5" />,
  },
  {
    value: 'status',
    get label() {
      return t('viewMenus.status');
    },
    icon: () => <ListChecksIcon class="size-3.5" />,
  },
] as const satisfies SortOption[];

type OptionValue = (typeof SORT_OPTIONS)[number]['value'];

const buildSortOptions = (options: OptionValue[]) => {
  return SORT_OPTIONS.filter((o) => options.includes(o.value));
};

export const DEFAULT_SORT_OPTIONS = buildSortOptions([
  'viewed_at',
  'updated_at',
  'created_at',
]);

export const TASK_SORT_OPTIONS = buildSortOptions([
  'viewed_at',
  'updated_at',
  'created_at',
  'status',
  'priority',
]);

export const DOCUMENT_SORT_OPTIONS = buildSortOptions([
  'viewed_at',
  'updated_at',
  'created_at',
]);

export const EMAIL_SORT_OPTIONS = buildSortOptions([
  'viewed_at',
  'updated_at',
  'created_at',
]);

const NAME_SORT_OPTIONS = [
  {
    value: 'name',
    get label() {
      return t('viewMenus.sortAToZ');
    },
    icon: () => <SortAscendingIcon class="size-3.5" />,
  },
  {
    value: 'name',
    reversed: true,
    get label() {
      return t('viewMenus.sortZToA');
    },
    icon: () => <SortDescendingIcon class="size-3.5" />,
  },
] satisfies SortOption[];

/** CRM Companies: the Last Interaction and Customer column headers' sorts. */
export const CRM_COMPANY_SORT_OPTIONS: SortOption[] = [
  {
    value: 'updated_at',
    get label() {
      return t('viewMenus.sortLastInteraction');
    },
    icon: () => <ClockIcon class="size-3.5" />,
  },
  ...NAME_SORT_OPTIONS,
];

/** CRM People: the Last contacted and Person column headers' sorts. */
export const CRM_PEOPLE_SORT_OPTIONS: SortOption[] = [
  {
    value: 'updated_at',
    get label() {
      return t('viewMenus.sortLastContacted');
    },
    icon: () => <ClockIcon class="size-3.5" />,
  },
  ...NAME_SORT_OPTIONS,
];

export const CHANNEL_SORT_OPTIONS = buildSortOptions([
  'viewed_at',
  'updated_at',
  'created_at',
]);
