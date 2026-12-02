import { type EntityData, getEntityProjectId } from '@entity';

/** Which root a row at no folder lives in, for the viewer. */
export type RootPlace = 'mine' | 'shared';

/** The kinds Drive files in a folder or at a root; tasks it never lists. */
const FILED_TYPES: ReadonlySet<string> = new Set([
  'document',
  'chat',
  'project',
  'database',
  'form',
]);

const isFiled = (entity: EntityData) =>
  FILED_TYPES.has(entity.type) &&
  !(entity.type === 'document' && entity.subType?.type === 'task');

/**
 * The root each listed item at no folder lives in, kept only where a row of
 * the same name lives somewhere else, so naming the root tells the two
 * apart. Same-named items in one place are left alone: nothing tells them
 * apart but the items themselves.
 */
export function rootsOfRepeatedNames(
  entities: readonly EntityData[],
  viewerId: string | undefined
): Map<string, RootPlace> {
  if (!viewerId) return new Map();
  const byName = new Map<string, Map<string, EntityData>>();
  for (const entity of entities) {
    if (!isFiled(entity)) continue;
    const name = entity.name?.trim().toLowerCase();
    if (!name) continue;
    const named = byName.get(name) ?? new Map<string, EntityData>();
    named.set(entity.id, entity);
    byName.set(name, named);
  }

  const rootOf = (entity: EntityData): RootPlace =>
    entity.ownerId === viewerId ? 'mine' : 'shared';
  const placeOf = (entity: EntityData) =>
    getEntityProjectId(entity) || rootOf(entity);

  const roots = new Map<string, RootPlace>();
  for (const named of byName.values()) {
    const group = [...named.values()];
    if (new Set(group.map(placeOf)).size < 2) continue;
    for (const entity of group) {
      if (!getEntityProjectId(entity)) roots.set(entity.id, rootOf(entity));
    }
  }
  return roots;
}
