import type { Entry, SplitLocation } from '@app/lib/split-router';
import type { SplitRouter } from '@app/lib/split-router/router/create-router';
import { claimOf } from '@app/lib/split-router/routes/queries';
import {
  type DeletedEntryPage,
  leaveDeletedEntry,
} from '@components/app/split-layout/leave-deleted-entry';
import type { DeletedRecords } from './core/mailbox-removal';
import { crmListLocation } from './crm-hosted-content';
import {
  crmItemStateSchema,
  crmRecordClaim,
  crmRecordTrailSchema,
} from './crm-route';

type RecordType = 'company' | 'contact';

const claimKey = (recordType: RecordType, recordId: string) => {
  const claim = crmRecordClaim({
    recordType,
    recordId: recordId.toLowerCase(),
  });
  return `${claim.namespace}:${claim.id}`;
};

/**
 * Where a page that showed a deleted record goes when nothing came before it:
 * a pipeline's record to its pipeline, as its Back does, else Companies or
 * People.
 */
function listOf(entry: Entry, type: RecordType): SplitLocation {
  const [root, ...rest] = entry.location.route.matches;
  if (root && rest.at(-1)?.id === 'companies-pipeline-record')
    return { route: { matches: [root, ...rest.slice(0, -1)] } };
  return crmListLocation(type);
}

/** A Customers entry's state without the deleted records its trail passed. */
function stateWithout(entry: Entry, gone: (key: string) => boolean) {
  const kept = (trail: readonly { type: RecordType; id: string }[]) =>
    trail.filter((record) => !gone(claimKey(record.type, record.id)));
  const trail = crmRecordTrailSchema.safeParse(entry.state);
  if (trail.success) {
    const left = kept(trail.data);
    return left.length > 0 && left.length < trail.data.length
      ? left
      : undefined;
  }
  const item = crmItemStateSchema.safeParse(entry.state);
  if (!item.success || !item.data.trail) return undefined;
  const left = kept(item.data.trail);
  if (left.length === item.data.trail.length) return undefined;
  return { ...item.data, trail: left.length > 0 ? left : undefined };
}

/**
 * After a deletion, leaves every page that shows one of its companies or
 * people the way the page's Back does, and drops them from every split's
 * history (`leaveDeletedEntry`). A record page in Customers and a record's
 * own page claim the same record. The Customers page each split lands on
 * stops listing them in its breadcrumbs, so its Back can't reopen them.
 */
export async function leaveDeletedRecords(
  router: SplitRouter,
  deleted: DeletedRecords
) {
  const types = new Map<string, RecordType>();
  for (const id of deleted.companies)
    types.set(claimKey('company', id), 'company');
  for (const id of deleted.contacts)
    types.set(claimKey('contact', id), 'contact');
  const gone = (key: string) => types.has(key);
  const typeShown = (entry: Entry) =>
    types.get(
      claimOf(router.routes, entry.location.route)?.toLowerCase() ?? ''
    );
  const shows = (entry: Entry) => typeShown(entry) !== undefined;
  await router.settled();
  const pages: DeletedEntryPage[] = [];
  for (const pane of router.retainedPanes()) {
    const entry = router.entry(pane);
    const type = entry && typeShown(entry);
    if (!type) continue;
    pages.push({
      pane,
      openList: () =>
        router.navigatePane(
          pane,
          { location: listOf(entry, type) },
          { replace: true, allowDuplicate: !router.panes().includes(pane) }
        ),
    });
  }
  await leaveDeletedEntry(router, shows, pages);
  for (const pane of router.retainedPanes()) {
    const entry = router.entry(pane);
    const leaf = entry?.location.route.matches.at(-1);
    if (!entry || !leaf?.id.startsWith('companies-')) continue;
    const state = stateWithout(entry, gone);
    if (!state) continue;
    // A navigation the person started since then wins over the rewrite.
    await router.settled();
    if (router.entry(pane)?.id !== entry.id) continue;
    await router.navigatePane(
      pane,
      { location: entry.location },
      { replace: true, state, allowDuplicate: true }
    );
  }
}
