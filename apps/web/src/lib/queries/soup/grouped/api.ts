import { TASK_PRIORITY_OPTIONS } from '@entity/utils/task-properties';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { SoupProperty } from '@service-storage/generated/schemas';
import { match } from 'ts-pattern';
import { type GroupByField, type GroupMeta, NOT_SET_GROUP_KEY } from './types';

const DATE_GROUP_BUCKETS = [
  ['today', 'Today'],
  ['yesterday', 'Yesterday'],
  ['this_week', 'This Week'],
  ['last_week', 'Last Week'],
  ['this_month', 'This Month'],
  ['last_month', 'Last Month'],
  ['older', 'Older'],
] as const;

const ENTITY_TYPE_META: Record<
  string,
  { label: string; displayOrder: number }
> = {
  document: { label: 'Documents', displayOrder: 0 },
  email: { label: 'Emails', displayOrder: 1 },
  channel: { label: 'Messages', displayOrder: 2 },
  chat: { label: 'Chats', displayOrder: 3 },
  project: { label: 'Projects', displayOrder: 4 },
  call: { label: 'Calls', displayOrder: 5 },
};

export type ResolvedGroupMeta = Pick<
  GroupMeta,
  'key' | 'label' | 'displayOrder'
>;

export function resolveGroupMetaForKey(
  groupBy: GroupByField | undefined,
  key: string,
  /** The first row's properties, for a property group (`graphqlSoupRecordProperties`). */
  properties?: readonly SoupProperty[]
): ResolvedGroupMeta | undefined {
  if (!groupBy) return;

  return match(groupBy)
    .with({ type: 'entity_type' }, () => {
      const meta = ENTITY_TYPE_META[key] ?? { label: 'Other', displayOrder: 6 };

      return { key, label: meta.label, displayOrder: meta.displayOrder };
    })
    .with({ type: 'project' }, () => {
      if (key === NOT_SET_GROUP_KEY) {
        return {
          key,
          label: 'No Project',
          displayOrder: Number.MAX_SAFE_INTEGER,
        };
      }

      return;
    })
    .with({ type: 'property' }, (propertyGroupBy) => {
      if (propertyGroupBy.bucketing) {
        const { ranges, missingValueBucketKey } = propertyGroupBy.bucketing;
        const order = ranges.findIndex((range) => range.key === key);
        if (order === -1 && key !== missingValueBucketKey) return;
        return {
          key,
          label: key,
          displayOrder: order === -1 ? ranges.length : order,
        };
      }
      if (key === NOT_SET_GROUP_KEY) {
        return { key, label: 'Not Set', displayOrder: Number.MAX_SAFE_INTEGER };
      }

      const propertyValueType = properties?.find(
        (property) =>
          property.definition?.id === propertyGroupBy.propertyDefinitionId
      )?.value?.type;

      if (propertyValueType === 'SelectOption') {
        return {
          key,
          label: key,
          displayOrder: null,
        };
      }

      return;
    })
    .with({ type: 'date' }, () => {
      const displayOrder = DATE_GROUP_BUCKETS.findIndex(
        ([bucketKey]) => bucketKey === key
      );
      if (displayOrder === -1) return;
      return { key, label: DATE_GROUP_BUCKETS[displayOrder][1], displayOrder };
    })
    .exhaustive(() => undefined);
}

const PRIORITY_GROUP_ORDER: readonly string[] = TASK_PRIORITY_OPTIONS.map(
  (option) => option.value
);

function keyRank(order: readonly string[], key: string): number {
  const i = order.indexOf(key);
  return i === -1 ? order.length : i;
}

function defaultOrder(a: GroupMeta, b: GroupMeta): number {
  if (a.displayOrder === null && b.displayOrder === null) return 0;
  if (a.displayOrder === null) return 1;
  if (b.displayOrder === null) return -1;
  return a.displayOrder - b.displayOrder;
}

/** Returns the stable display ordering used by grouped Soup parent results. */
export function makeGroupComparator(
  groupBy: GroupByField | undefined
): (a: GroupMeta, b: GroupMeta) => number {
  if (groupBy?.type === 'property') {
    if (groupBy.bucketing) {
      const { ranges, missingValueBucketKey } = groupBy.bucketing;
      const order = [
        ...ranges.map((range) => range.key),
        missingValueBucketKey,
      ];
      return (a, b) => keyRank(order, a.key) - keyRank(order, b.key);
    }
    if (
      groupBy.propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES ||
      groupBy.propertyDefinitionId === SYSTEM_PROPERTY_IDS.AGENT ||
      groupBy.propertyDefinitionId === SYSTEM_PROPERTY_IDS.PROJECT
    ) {
      return notSetLastByLabel;
    }
    return (a, b) => {
      const aNotSet = a.key === NOT_SET_GROUP_KEY;
      const bNotSet = b.key === NOT_SET_GROUP_KEY;
      if (aNotSet && bNotSet) return 0;
      if (aNotSet) return 1;
      if (bNotSet) return -1;
      if (groupBy.propertyDefinitionId === SYSTEM_PROPERTY_IDS.PRIORITY) {
        const priority =
          keyRank(PRIORITY_GROUP_ORDER, a.key) -
          keyRank(PRIORITY_GROUP_ORDER, b.key);
        if (priority !== 0) return priority;
      }
      // Server metadata uses the definition's option display_order, also used by item sorting.
      return defaultOrder(a, b);
    };
  }
  if (groupBy?.type === 'project') return notSetLastByLabel;
  return defaultOrder;
}

/** People, agents and projects sort by name; the unassigned group closes the list. */
function notSetLastByLabel(a: GroupMeta, b: GroupMeta): number {
  const aNotSet = a.key === NOT_SET_GROUP_KEY;
  const bNotSet = b.key === NOT_SET_GROUP_KEY;
  if (aNotSet && bNotSet) return 0;
  if (aNotSet) return 1;
  if (bNotSet) return -1;
  return a.label.localeCompare(b.label);
}
