import { PROPERTY_OPTION_IDS } from '../identifiers';

export type TaskStatusCategory =
  | 'backlog'
  | 'unstarted'
  | 'started'
  | 'completed'
  | 'canceled';

/**
 * A selected option as the server sends it with a property value: its id,
 * group, source, order and color. Status reads its category from `group`.
 */
export type SelectedOption = {
  id: string;
  group?: string | null;
  source_option_id?: string | null;
  display_order?: number;
  /** The color set on the option; absent or null uses its category's. */
  color?: string | null;
};

/**
 * A Status to read: a selected option the server described, or a bare id,
 * which only system options resolve.
 */
export type TaskStatus = SelectedOption | string;

type TaskStatusFacts = {
  category: TaskStatusCategory;
  displayOrder: number;
  /** The system option it was copied from; itself for a system option. */
  sourceOptionId?: string;
};

const SYSTEM = PROPERTY_OPTION_IDS.STATUS;

/** The system catalog's options; their ids, names and categories never change. */
export const SYSTEM_STATUS_OPTIONS: ReadonlyMap<
  string,
  { name: string; category: TaskStatusCategory; displayOrder: number }
> = new Map([
  [SYSTEM.BACKLOG, { name: 'Backlog', category: 'backlog', displayOrder: -1 }],
  [
    SYSTEM.NOT_STARTED,
    { name: 'Not Started', category: 'unstarted', displayOrder: 0 },
  ],
  [
    SYSTEM.IN_PROGRESS,
    { name: 'In Progress', category: 'started', displayOrder: 1 },
  ],
  [
    SYSTEM.IN_REVIEW,
    { name: 'In Review', category: 'started', displayOrder: 2 },
  ],
  [
    SYSTEM.COMPLETED,
    { name: 'Completed', category: 'completed', displayOrder: 3 },
  ],
  [
    SYSTEM.CANCELED,
    { name: 'Canceled', category: 'canceled', displayOrder: 4 },
  ],
  [
    SYSTEM.DUPLICATE,
    { name: 'Duplicate', category: 'canceled', displayOrder: 5 },
  ],
]);

const CATEGORY_ORDER: readonly TaskStatusCategory[] = [
  'backlog',
  'unstarted',
  'started',
  'completed',
  'canceled',
];

function asCategory(
  group: string | null | undefined
): TaskStatusCategory | undefined {
  return CATEGORY_ORDER.find((category) => category === group);
}

function taskStatusFacts(
  status: TaskStatus | undefined
): TaskStatusFacts | undefined {
  if (!status) return undefined;
  const id = typeof status === 'string' ? status : status.id;
  const system = SYSTEM_STATUS_OPTIONS.get(id);
  if (system) {
    return {
      category: system.category,
      displayOrder: system.displayOrder,
      sourceOptionId: id,
    };
  }
  if (typeof status === 'string') return undefined;
  const category = asCategory(status.group);
  if (!category) return undefined;
  return {
    category,
    displayOrder: status.display_order ?? 0,
    sourceOptionId: status.source_option_id ?? undefined,
  };
}

/** The color set on a Status option, if any; a bare id has none. */
export function taskStatusOwnColor(
  status: TaskStatus | undefined
): string | undefined {
  if (!status || typeof status === 'string') return undefined;
  return status.color || undefined;
}

/** The selected option for an id, as the server described it, else the id. */
export function selectedOption(
  options: readonly SelectedOption[] | null | undefined,
  id: string | undefined
): TaskStatus | undefined {
  if (!id) return undefined;
  return options?.find((option) => option.id === id) ?? id;
}

/** Whether the client can tell this Status's category. */
export function isKnownTaskStatus(status: TaskStatus | undefined): boolean {
  return taskStatusFacts(status) !== undefined;
}

export function taskStatusCategory(
  status: TaskStatus | undefined
): TaskStatusCategory | undefined {
  return taskStatusFacts(status)?.category;
}

/**
 * The system option a Status was copied from: itself for a system option,
 * its source for a copy, none for a custom option. A filter on a system
 * option matches exactly the statuses it returns that option for.
 */
export function sourceTaskStatusId(
  status: TaskStatus | undefined
): string | undefined {
  return taskStatusFacts(status)?.sourceOptionId;
}

/**
 * The system option whose presentation a Status uses: its source, else the
 * first system option of its category.
 */
export function systemTaskStatusId(
  status: TaskStatus | undefined
): string | undefined {
  const facts = taskStatusFacts(status);
  if (!facts) return undefined;
  if (facts.sourceOptionId) return facts.sourceOptionId;
  let first: string | undefined;
  let firstOrder = Number.POSITIVE_INFINITY;
  for (const [id, option] of SYSTEM_STATUS_OPTIONS) {
    if (option.category !== facts.category) continue;
    if (option.displayOrder < firstOrder) {
      first = id;
      firstOrder = option.displayOrder;
    }
  }
  return first;
}

/**
 * Orders statuses by category, then by their catalog's display order, so
 * tasks from different catalogs interleave by lifecycle. Unknown and missing
 * statuses sort last.
 */
export function compareTaskStatuses(
  left: TaskStatus | undefined,
  right: TaskStatus | undefined
): number {
  const leftFacts = taskStatusFacts(left);
  const rightFacts = taskStatusFacts(right);
  if (!leftFacts || !rightFacts) {
    return Number(!leftFacts) - Number(!rightFacts);
  }

  const byCategory =
    CATEGORY_ORDER.indexOf(leftFacts.category) -
    CATEGORY_ORDER.indexOf(rightFacts.category);
  if (byCategory !== 0) return byCategory;

  return leftFacts.displayOrder - rightFacts.displayOrder;
}

export function isCompletedCategory(
  category: TaskStatusCategory | undefined
): boolean {
  return category === 'completed';
}

export function isClosedCategory(
  category: TaskStatusCategory | undefined
): boolean {
  return category === 'completed' || category === 'canceled';
}

export function isCompletedStatus(status: TaskStatus | undefined): boolean {
  return isCompletedCategory(taskStatusCategory(status));
}

export function isClosedStatus(status: TaskStatus | undefined): boolean {
  return isClosedCategory(taskStatusCategory(status));
}
