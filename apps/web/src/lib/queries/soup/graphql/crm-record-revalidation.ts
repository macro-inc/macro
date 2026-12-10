import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];
type SoupItem = Extract<SoupPatch, { __typename: 'SoupUpdated' }>['item'];

/** A person as a Soup patch carries them. */
export type CrmContactPatch = Extract<
  SoupItem,
  { __typename: 'GraphqlSoupCrmContact' }
>;

/** A company as a Soup patch carries it. */
export type CrmCompanyPatch = Extract<
  SoupItem,
  { __typename: 'GraphqlSoupCrmCompany' }
>;

/** The CRM records a batch of Soup patches carries. */
export type CrmRecordPatches = {
  readonly contacts: readonly CrmContactPatch[];
  readonly companies: readonly CrmCompanyPatch[];
};

type CrmRecordReader = (patches: CrmRecordPatches) => Promise<unknown> | void;

const readers = new Map<object, { read: CrmRecordReader; holders: number }>();

/**
 * Registers a reader for CRM reads the normalized cache cannot keep current
 * (open people and companies and their Team lists: REST reads with fields no
 * Soup item carries). Every view holding the same `owner`'s reader shares one
 * run per batch. Returns its cleanup.
 */
export function registerCrmRecordReader(
  owner: object,
  read: CrmRecordReader
): () => void {
  const entry = readers.get(owner) ?? { read, holders: 0 };
  entry.holders += 1;
  readers.set(owner, entry);
  let held = true;
  return () => {
    if (!held) return;
    held = false;
    entry.holders -= 1;
    if (entry.holders === 0) readers.delete(owner);
  };
}

function readPatches(patches: readonly SoupPatch[]): CrmRecordPatches {
  const contacts: CrmContactPatch[] = [];
  const companies: CrmCompanyPatch[] = [];
  for (const patch of patches) {
    if (patch.__typename !== 'SoupUpdated') continue;
    if (patch.item.__typename === 'GraphqlSoupCrmContact')
      contacts.push(patch.item);
    if (patch.item.__typename === 'GraphqlSoupCrmCompany')
      companies.push(patch.item);
  }
  return { contacts, companies };
}

/**
 * A person or company changed on another device reaches the viewer as a Soup
 * patch; each mounted reader decides whether its record changed and reads it
 * again. Patches about nothing else read nothing.
 */
export async function revalidateCrmRecordsForSoupUpdates(
  patches: readonly SoupPatch[]
): Promise<void> {
  const change = readPatches(patches);
  if (change.contacts.length === 0 && change.companies.length === 0) return;
  await Promise.all(
    [...readers.values()].map(async ({ read }) => {
      try {
        await read(change);
      } catch (error) {
        console.warn('CRM record revalidation failed', error);
      }
    })
  );
}
