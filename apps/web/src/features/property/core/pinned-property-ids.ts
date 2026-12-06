import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property } from '../types';

/** Resolve implicit defaults and placeholder pins using already-loaded properties. */
export function resolvePinnedPropertyIds(
  properties: readonly Pick<Property, 'propertyId' | 'propertyDefinitionId'>[],
  storedIds: readonly string[] | undefined,
  defaultDefinitionIds: readonly string[] = []
): string[] {
  const selected =
    storedIds ??
    defaultDefinitionIds.flatMap((definitionId) => {
      const property = properties.find(
        (property) => property.propertyDefinitionId === definitionId
      );
      return property ? [property.propertyId] : [];
    });
  const resolved = selected.map((id) => {
    if (!id.startsWith('pending:')) return id;
    const definitionId = id.slice('pending:'.length);
    return (
      properties.find(
        (property) =>
          property.propertyDefinitionId === definitionId &&
          !property.propertyId.startsWith('pending:')
      )?.propertyId ?? id
    );
  });
  return resolved.filter((id, index) => resolved.indexOf(id) === index);
}

/**
 * The property ids a pin or unpin of `definitionId` writes. With start dates,
 * Start Date and Due Date pin together, as one dates pill did before them:
 * pinning either stores only the due date, beside which the title draws the
 * start (`withStartDatePinned`), so readers without start dates never find a
 * Start Date pin; unpinning either removes both.
 */
export function pinnedTogether(
  properties: readonly Pick<Property, 'propertyId' | 'propertyDefinitionId'>[],
  definitionId: string | undefined,
  pairsDates: boolean,
  pin: boolean
): { propertyId: string; definitionId: string }[] | undefined {
  const dates: readonly string[] = pin
    ? [SYSTEM_PROPERTY_IDS.DUE_DATE]
    : [SYSTEM_PROPERTY_IDS.DUE_DATE, SYSTEM_PROPERTY_IDS.START_DATE];
  const paired: readonly string[] = [
    SYSTEM_PROPERTY_IDS.DUE_DATE,
    SYSTEM_PROPERTY_IDS.START_DATE,
  ];
  if (!pairsDates || !definitionId || !paired.includes(definitionId)) {
    return undefined;
  }
  return dates.flatMap((id) => {
    const property = properties.find(
      (candidate) => candidate.propertyDefinitionId === id
    );
    return property
      ? [{ propertyId: property.propertyId, definitionId: id }]
      : [];
  });
}

/**
 * `ids` with Start Date right before a pinned Due Date. Titles pinned before
 * start dates hold the due date alone, whose pill showed both dates then.
 */
export function withStartDatePinned(
  ids: readonly string[],
  properties: readonly Pick<Property, 'propertyId' | 'propertyDefinitionId'>[]
): string[] {
  const idOf = (definitionId: string) =>
    properties.find(
      (property) => property.propertyDefinitionId === definitionId
    )?.propertyId;
  const due = idOf(SYSTEM_PROPERTY_IDS.DUE_DATE);
  const start = idOf(SYSTEM_PROPERTY_IDS.START_DATE);
  if (!due || !start || !ids.includes(due) || ids.includes(start)) {
    return [...ids];
  }
  const at = ids.indexOf(due);
  return [...ids.slice(0, at), start, ...ids.slice(at)];
}
