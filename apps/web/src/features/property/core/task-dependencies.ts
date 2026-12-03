import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property } from '../types';

export type DependencyMember = {
  id: string;
  visible: boolean;
  statusId?: string;
  blocked?: boolean;
  factsKnown?: boolean;
};

type StatusProperties = readonly {
  propertyDefinitionId: string;
  value: { __typename?: string; optionIds?: readonly string[] } | null;
}[];

export function statusOf(properties: StatusProperties) {
  const value = properties.find(
    (property) => property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS
  )?.value;
  return value?.__typename === 'GraphqlSelectOptionPropertyValue'
    ? value.optionIds?.[0]
    : undefined;
}

export function isOpenStatus(statusId: string | undefined) {
  return (
    statusId !== PROPERTY_OPTION_IDS.STATUS.COMPLETED &&
    statusId !== PROPERTY_OPTION_IDS.STATUS.CANCELED
  );
}

/** Membership stays opaque; only the primary task's aggregate controls visibility. */
export function blockerMembers(
  members: readonly DependencyMember[],
  isBlocked: boolean,
  showDone: boolean
) {
  return isBlocked || showDone ? members : [];
}

/** Never infer the completion state of an inaccessible or still-loading dependent. */
export function openDependentMembers(
  members: readonly DependencyMember[],
  currentStatus: string | undefined
) {
  if (!isOpenStatus(currentStatus)) return [];
  return members.filter(
    (member) =>
      member.visible &&
      member.factsKnown === true &&
      isOpenStatus(member.statusId)
  );
}

/** Exclude reciprocal links, including opaque or completed ones, from new picks. */
export function dependencyExcludedIds(
  canonicalProperties: readonly Property[] | undefined,
  hostProperties: readonly Property[],
  taskId: string,
  direction: 'blockers' | 'dependents'
): ReadonlySet<string> {
  const oppositeId =
    direction === 'blockers'
      ? SYSTEM_PROPERTY_IDS.BLOCKING
      : SYSTEM_PROPERTY_IDS.DEPENDS_ON;
  // An available canonical record wins even when its relationship is empty.
  const opposite = (canonicalProperties ?? hostProperties).find(
    (property) => property.propertyDefinitionId === oppositeId
  );
  const ids = new Set([taskId]);
  if (opposite?.valueType === 'ENTITY') {
    for (const reference of opposite.value ?? []) {
      ids.add(reference.entity_id);
    }
  }
  return ids;
}

export type TaskDependencyDisplayProperty = 'blockedBy' | 'blocking';
export type TaskDependencyCountValues = { blockedBy: number; blocking: number };
export const DEFAULT_TASK_DEPENDENCY_DISPLAY_PROPERTIES: readonly TaskDependencyDisplayProperty[] =
  [];
