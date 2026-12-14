import {
  isClosedStatus,
  selectedOption,
  type TaskStatus,
} from '@property/utils/task-status';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property } from '../types';

export type DependencyMember = {
  id: string;
  visible: boolean;
  status?: TaskStatus;
  blocked?: boolean;
  factsKnown?: boolean;
};

type StatusProperties = readonly {
  propertyDefinitionId: string;
  value: {
    __typename?: string;
    optionIds?: readonly string[];
    selectedOptions?:
      | readonly {
          id: string;
          group?: string | null;
          sourceOptionId?: string | null;
          displayOrder?: number;
          color?: string | null;
        }[]
      | null;
  } | null;
}[];

/** The task's Status option, with the group, source and color the server sent. */
export function statusOf(properties: StatusProperties): TaskStatus | undefined {
  const value = properties.find(
    (property) => property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS
  )?.value;
  if (value?.__typename !== 'GraphqlSelectOptionPropertyValue') return;
  return selectedOption(
    value.selectedOptions?.map((option) => ({
      id: option.id,
      group: option.group,
      source_option_id: option.sourceOptionId,
      display_order: option.displayOrder,
      color: option.color,
    })),
    value.optionIds?.[0]
  );
}

export function isOpenStatus(status: TaskStatus | undefined) {
  return !isClosedStatus(status);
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
  currentStatus: TaskStatus | undefined
) {
  if (!isOpenStatus(currentStatus)) return [];
  return members.filter(
    (member) =>
      member.visible &&
      member.factsKnown === true &&
      isOpenStatus(member.status)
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
