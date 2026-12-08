import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

/** What a batch of Soup patches says about projects. */
export type InitiativePatches = {
  /** Projects created, shared with the viewer, or changed. */
  readonly updated: ReadonlySet<string>;
  /** Whether a project was deleted or the viewer lost it. */
  readonly deleted: boolean;
  /** Projects of the tasks the batch changed: their progress may move. */
  readonly taskProjects: ReadonlySet<string>;
};

type InitiativeReader = (patches: InitiativePatches) => Promise<unknown> | void;

const readers = new Set<InitiativeReader>();

/**
 * Registers a mounted project reader the normalized cache cannot keep current
 * (`ProjectSoup`: its rows carry counts and membership no patch updates; an
 * identity read whose cached `null` outranks a later record). Returns its
 * cleanup.
 */
export function registerInitiativeListReader(
  refresh: InitiativeReader
): () => void {
  readers.add(refresh);
  return () => readers.delete(refresh);
}

/** The projects a task patch's Project property names. */
function taskProjectIds(patch: SoupPatch): string[] {
  if (
    patch.__typename !== 'SoupUpdated' ||
    patch.item.__typename !== 'GraphqlSoupDocument' ||
    patch.item.subType?.__typename !== 'GraphqlTaskSubType'
  )
    return [];
  return (patch.item.properties ?? []).flatMap((property) =>
    property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.PROJECT &&
    property.value?.__typename === 'GraphqlEntityReferencePropertyValue'
      ? property.value.references.map((reference) => reference.entityId)
      : []
  );
}

function readPatches(patches: readonly SoupPatch[]): InitiativePatches {
  const updated = new Set<string>();
  const taskProjects = new Set<string>();
  let deleted = false;
  for (const patch of patches) {
    if (patch.__typename === 'GraphqlCacheDeletion') {
      deleted ||= patch.graphqlTypeName === 'GraphqlSoupInitiative';
      continue;
    }
    if (
      patch.__typename === 'SoupUpdated' &&
      patch.item.__typename === 'GraphqlSoupInitiative'
    )
      updated.add(patch.item.id);
    for (const id of taskProjectIds(patch)) taskProjects.add(id);
  }
  return { updated, deleted, taskProjects };
}

/**
 * A project created, shared with the viewer, changed or deleted, or a task in
 * one changed, reaches the viewer as a Soup patch; each mounted reader decides
 * whether it reads again. Patches about nothing else read nothing.
 */
export async function revalidateInitiativeListsForSoupUpdates(
  patches: readonly SoupPatch[]
): Promise<void> {
  const change = readPatches(patches);
  if (
    change.updated.size === 0 &&
    !change.deleted &&
    change.taskProjects.size === 0
  )
    return;
  await refreshInitiativeReaders(change);
}

/**
 * Tells every mounted reader about a project change that arrives without a
 * Soup patch, such as the viewer gaining access to it through a request.
 */
export async function refreshInitiativeReaders(
  change: InitiativePatches
): Promise<void> {
  await Promise.all(
    [...readers].map(async (refresh) => {
      try {
        await refresh(change);
      } catch (error) {
        console.warn('Project revalidation failed', error);
      }
    })
  );
}
