import type { Property } from '../../types';

/**
 * The definitions Add property leaves out: those the row already shows, plus
 * the host's hidden ones. A row that pins properties, and can pin, shows only
 * its pinned ones, so its unpinned assignments are offered again to pin them.
 */
export function takenDefinitionIds(
  properties: readonly Property[],
  options: {
    pinnedPropertyIds: readonly string[] | undefined;
    canPin: boolean;
    hiddenDefinitionIds: readonly string[];
  }
): string[] {
  const pinned = options.canPin ? options.pinnedPropertyIds : undefined;
  const shown = pinned
    ? properties.filter((property) => pinned.includes(property.propertyId))
    : properties;
  return [
    ...shown.map((property) => property.propertyDefinitionId),
    ...options.hiddenDefinitionIds,
  ];
}
