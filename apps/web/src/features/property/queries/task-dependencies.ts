import { soupPropertyToProperty } from '@entity/extractors-property/property-helpers';
import {
  createTaskDependencyQuery,
  createTaskDependencyStatesSource,
} from '@queries/properties/graphql/task-dependency-source';
import { mapGraphqlProperties } from '@service-storage/graphql-soup';
import { type Accessor, createMemo } from 'solid-js';
import {
  type DependencyMember,
  openDependentMembers,
  statusOf,
} from '../core/task-dependencies';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';

/** One normalized primary record and bounded, authorized related-state batches. */
export function createTaskDependencyModel(
  taskId: Accessor<string>,
  direction?: 'blockers' | 'dependents'
) {
  const query = createTaskDependencyQuery(taskId);
  const state = () => query.data?.taskDependencies;
  const references = (definitionId: string) => {
    const value = state()?.properties.find(
      (property) => property.propertyDefinitionId === definitionId
    )?.value;
    return value?.__typename === 'GraphqlEntityReferencePropertyValue'
      ? value.references
      : [];
  };
  const related = createTaskDependencyStatesSource(() => {
    const ids: string[] = [];
    if (direction !== 'dependents') {
      ids.push(
        ...references(SYSTEM_PROPERTY_IDS.DEPENDS_ON)
          .filter((reference) =>
            state()?.visibleBlockerIds.includes(reference.entityId)
          )
          .map((reference) => reference.entityId)
      );
    }
    if (direction !== 'blockers') {
      ids.push(
        ...references(SYSTEM_PROPERTY_IDS.BLOCKING).map(
          (reference) => reference.entityId
        )
      );
    }
    return ids;
  });
  const createMembers = (definitionId: string) =>
    createMemo<DependencyMember[]>((previous) => {
      const next = references(definitionId).map((reference) => {
        const visible =
          definitionId === SYSTEM_PROPERTY_IDS.DEPENDS_ON
            ? !!state()?.visibleBlockerIds.includes(reference.entityId)
            : related.states().has(reference.entityId);
        const target = visible
          ? related.states().get(reference.entityId)
          : undefined;
        const member = {
          id: reference.entityId,
          visible,
          factsKnown: !!target,
          statusId: target ? statusOf(target.properties) : undefined,
          blocked: target?.isBlocked,
        };
        const prior = previous.find((item) => item.id === member.id);
        return prior &&
          prior.visible === member.visible &&
          prior.factsKnown === member.factsKnown &&
          prior.statusId === member.statusId &&
          prior.blocked === member.blocked
          ? prior
          : member;
      });
      return next.length === previous.length &&
        next.every((member, index) => member === previous[index])
        ? previous
        : next;
    }, []);
  const blockers = createMembers(SYSTEM_PROPERTY_IDS.DEPENDS_ON);
  const dependents = createMembers(SYSTEM_PROPERTY_IDS.BLOCKING);
  const statusId = () => statusOf(state()?.properties ?? []);
  const properties = createMemo(() =>
    mapGraphqlProperties(state()?.properties ?? []).map(soupPropertyToProperty)
  );
  return {
    state,
    properties,
    statusId,
    blockers,
    blocking: () => openDependentMembers(dependents(), statusId()),
    pending: () => !!taskId() && (query.isLoading || related.pending()),
    error: () => query.error || related.error(),
  };
}
