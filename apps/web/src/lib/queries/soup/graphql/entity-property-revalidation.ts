import { match } from 'ts-pattern';

/** Minimal structural shape of a Soup update patch needed for entity-property sync. */
export type EntityPropertySoupPatch =
  | {
      __typename: 'GraphqlCacheDeletion';
      graphqlTypeName: string;
      entityId: string;
    }
  | {
      __typename: 'SoupUpdated';
      item: { __typename: string; id?: string };
    };

const TRACKED_TYPENAMES = new Set<string>([
  'GraphqlSoupDocument',
  'GraphqlSoupInitiative',
  'GraphqlSoupCrmCompany',
  'GraphqlSoupCrmContact',
]);

type EntityPropertySoupReader = (changedKeys: ReadonlySet<string>) => void;

const readers = new Set<EntityPropertySoupReader>();

/**
 * Normalized cache identity key shared by entity-property source columns and
 * Soup update patches. Tasks and documents share `GraphqlSoupDocument`.
 */
export function entityPropertyRefKey(
  entityType: string,
  entityId: string
): string | undefined {
  const typename = match(entityType)
    .with('DOCUMENT', 'TASK', () => 'GraphqlSoupDocument')
    .with('INITIATIVE', () => 'GraphqlSoupInitiative')
    .with('COMPANY', () => 'GraphqlSoupCrmCompany')
    .with('CONTACT', () => 'GraphqlSoupCrmContact')
    .otherwise(() => undefined);
  return typename ? `${typename}:${entityId}` : undefined;
}

/** Extracts normalized keys for tracked entities updated, deleted, or revoked in `patches`. */
export function changedEntityPropertyKeys(
  patches: readonly EntityPropertySoupPatch[]
): Set<string> {
  const changed = new Set<string>();
  for (const patch of patches) {
    if (patch.__typename === 'GraphqlCacheDeletion') {
      if (TRACKED_TYPENAMES.has(patch.graphqlTypeName)) {
        changed.add(`${patch.graphqlTypeName}:${patch.entityId}`);
      }
      continue;
    }
    if (
      patch.__typename === 'SoupUpdated' &&
      TRACKED_TYPENAMES.has(patch.item.__typename) &&
      typeof patch.item.id === 'string'
    ) {
      changed.add(`${patch.item.__typename}:${patch.item.id}`);
    }
  }
  return changed;
}

/**
 * Registers a mounted database view that displays at least one entity-property
 * column so it can refresh when a visible referenced entity changes or loses
 * access. Returns its cleanup function.
 */
export function registerEntityPropertySoupReader(
  reader: EntityPropertySoupReader
): () => void {
  readers.add(reader);
  return () => {
    readers.delete(reader);
  };
}

function publishChangedKeys(changedKeys: ReadonlySet<string>): void {
  if (changedKeys.size === 0 || readers.size === 0) return;
  for (const reader of [...readers]) {
    try {
      reader(changedKeys);
    } catch (error) {
      console.warn('Entity property sync reader failed', error);
    }
  }
}

/** Notifies mounted entity-property views when live `soupUpdates` arrive. */
export function notifyEntityPropertySoupUpdates(
  patches: readonly EntityPropertySoupPatch[]
): void {
  if (readers.size === 0) return;
  publishChangedKeys(changedEntityPropertyKeys(patches));
}

/** Notifies mounted entity-property views after a same-tab entity property write. */
export function notifyEntityPropertyEntityChanged(
  entityType: string,
  entityId: string
): void {
  if (readers.size === 0) return;
  const key = entityPropertyRefKey(entityType, entityId);
  if (key) publishChangedKeys(new Set([key]));
}
