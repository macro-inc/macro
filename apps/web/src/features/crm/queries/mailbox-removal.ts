import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import { fireAndForget } from '@core/util/fireAndForget';
import { ThrownResultError, throwOnErr } from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import { soupKeys } from '@queries/soup/keys';
import { invalidateCachedCrmContacts } from '@service-storage/crm-contacts';
import {
  type CrmRemovalErrorCode,
  type crmMailboxRemovalClient,
  isCrmRemovalErrorCode,
  type RecordRemoval,
  type RecordRemovalDetail,
} from '@service-storage/crm-mailbox-removal';
import { forgetRemovedCrmRecords } from '@service-storage/crm-record-merge';
import {
  deleteGraphqlCrmRecords,
  removeGraphqlCrmMailboxRecords,
  restoreGraphqlCrmTrashRecords,
} from '@service-storage/graphql-crm-edits';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { match } from 'ts-pattern';
import type { MailboxRemovalSource } from '../context/crm-sources';
import {
  MAX_DELETE_RECORDS,
  type RemovalRefusal,
  type TrashRecord,
  type TrashRemoval,
  type TrashRemovalDetail,
} from '../core/mailbox-removal';
import { refreshCrmCreateLists } from './create-refresh';
import type { CrmCreateDependencies } from './dependencies';
import { crmKeys } from './keys';
import { invalidatePipelineRecordQueries } from './pipeline-record-previews';
import { CRM_TEAM_SETTINGS_QUERY_KEY } from './team-config';

export type RemovalEffects = {
  remove: typeof removeGraphqlCrmMailboxRecords;
  delete: typeof deleteGraphqlCrmRecords;
  restore: typeof restoreGraphqlCrmTrashRecords;
  forgetRemoved: typeof forgetRemovedCrmRecords;
  invalidateContacts: typeof invalidateCachedCrmContacts;
  refreshLists: typeof refreshCrmCreateLists;
};

const removalEffects: RemovalEffects = {
  remove: removeGraphqlCrmMailboxRecords,
  delete: deleteGraphqlCrmRecords,
  restore: restoreGraphqlCrmTrashRecords,
  forgetRemoved: forgetRemovedCrmRecords,
  invalidateContacts: invalidateCachedCrmContacts,
  refreshLists: refreshCrmCreateLists,
};

type RemovalDependencies = Pick<
  CrmCreateDependencies,
  'client' | 'hasLiveCache'
> & {
  removals: typeof crmMailboxRemovalClient;
  effects?: RemovalEffects;
};

function refusalOf(code: string | undefined): RemovalRefusal {
  if (!isCrmRemovalErrorCode(code)) return 'failed';
  return match<CrmRemovalErrorCode, RemovalRefusal>(code)
    .with('removal_preview_stale', () => 'stale')
    .with('deletion_too_large', () => 'too_large')
    .with('mailbox_still_sharing', () => 'still_sharing')
    .with(
      'mailbox_unavailable',
      'removal_unavailable',
      'records_unavailable',
      'crm_access_denied',
      () => 'unavailable'
    )
    .with(
      'removal_permission_required',
      'confirmation_required',
      () => 'permission'
    )
    .with('deletion_permission_required', () => 'deletion_permission')
    .with(
      'removal_request_reused',
      'invalid_request',
      'contended',
      'blocks_connected_mailbox',
      'storage_error',
      () => 'failed'
    )
    .exhaustive(() => 'failed');
}

/**
 * A refusal the server answered with committed nothing. Without one the
 * answer was lost: the write may have gone through, and only a retry with
 * its request key can tell. The queue giving up on its retries is such a
 * loss: an earlier attempt may have committed before its answer was dropped.
 */
function writeRefusal(error: unknown): RemovalRefusal {
  const code =
    error instanceof ThrownResultError ? error.errors[0]?.code : undefined;
  if (!isCrmRemovalErrorCode(code)) return 'unconfirmed';
  return refusalOf(code);
}

/**
 * The team's delete role is not what this page read: read it again so Delete
 * and Restore turn off.
 */
function readDeleteRoleAgain(
  deps: RemovalDependencies,
  refusal: RemovalRefusal
) {
  if (refusal !== 'deletion_permission') return;
  fireAndForget(
    deps.client.invalidateQueries({ queryKey: CRM_TEAM_SETTINGS_QUERY_KEY }),
    'crm'
  );
}

function trashRemoval(removal: RecordRemoval): TrashRemoval {
  return {
    id: removal.id,
    kind: removal.kind,
    linkId: removal.linkId ?? null,
    mailbox: removal.mailbox ?? null,
    mailboxUserId: removal.mailboxUserId ?? null,
    removedBy: removal.removedBy,
    removedAt: removal.removedAt,
    purgeAfter: removal.purgeAfter,
    companies: removal.companies,
    contacts: removal.contacts,
  };
}

function trashRemovalDetail(detail: RecordRemovalDetail): TrashRemovalDetail {
  return {
    removal: trashRemoval(detail.removal),
    companies: detail.companies.map((company) => ({
      id: company.id,
      name: company.name ?? null,
      domain: company.domain ?? null,
      contacts: company.contacts,
      hidden: company.hidden,
    })),
    contacts: detail.contacts.map((contact) => ({
      id: contact.id,
      name: contact.name ?? null,
      email: contact.email ?? null,
      hidden: contact.hidden,
    })),
  };
}

function sharedMailboxesOptions(
  deps: RemovalDependencies,
  teamId: string | undefined,
  enabled: boolean
) {
  return queryOptions({
    queryKey: crmKeys.sharedMailboxes(teamId).queryKey,
    enabled: !!teamId && enabled,
    reconcile: 'linkId',
    queryFn: async ({ signal }) =>
      (await throwOnErr(() => deps.removals.sharedMailboxes(signal))).map(
        (mailbox) => ({
          linkId: mailbox.linkId,
          email: mailbox.email,
          userId: mailbox.userId,
          sharing: mailbox.sharing,
          isSharedInbox: mailbox.isSharedInbox ?? false,
        })
      ),
  });
}

function trashOptions(
  deps: RemovalDependencies,
  teamId: string | undefined,
  userId: string | undefined,
  enabled: boolean
) {
  return queryOptions({
    queryKey: crmKeys.trash(teamId, userId).queryKey,
    enabled: !!teamId && !!userId && enabled,
    reconcile: 'id',
    queryFn: async ({ signal }) =>
      (await throwOnErr(() => deps.removals.trash(signal))).map(trashRemoval),
  });
}

function trashRemovalOptions(
  deps: RemovalDependencies,
  teamId: string | undefined,
  userId: string | undefined,
  removalId: string | undefined
) {
  return queryOptions({
    queryKey: crmKeys.trashRemoval(teamId, userId, removalId).queryKey,
    enabled: !!teamId && !!userId && !!removalId,
    reconcile: 'id',
    queryFn: ({ signal }) =>
      readTrashRemoval(deps, removalId as string, signal),
  });
}

/** `null` once the server says the removal is gone; other failures throw. */
async function readTrashRemoval(
  deps: RemovalDependencies,
  removalId: string,
  signal: AbortSignal
): Promise<TrashRemovalDetail | null> {
  const result = await deps.removals.removal(removalId, signal);
  if (result.isOk()) return trashRemovalDetail(result.value);
  if (refusalOf(result.error[0]?.code) === 'unavailable') return null;
  throw new ThrownResultError(result.error);
}

type RemovedRecords = {
  companies: string[];
  contacts: string[];
  removed: boolean;
  /** The removal may have stopped the mailbox's sharing. */
  sharingChanged: boolean;
  /**
   * A domain block may have gone or come back: an archived company's leaves
   * the CRM with it, a deletion can add one, and a restore puts either back
   * or lifts it.
   */
  blocksChanged: boolean;
};

/**
 * Everything a removal or restore changed reads again: the Trash, the shared
 * mailboxes, blocked domains, the records' own reads and lookups by address,
 * pipeline rows and the records' names in pipelines, the sharing a removal
 * may have stopped, Soup lists, and contacts' company summaries. A removed
 * record's unopened reads go. When the answer could not drop the removed
 * records from the cache, they are dropped here.
 */
async function refreshAfterRemoval(
  deps: RemovalDependencies,
  effects: RemovalEffects,
  records: RemovedRecords,
  outcome: {
    effectsResolved: boolean;
    cacheRevalidates: boolean;
    listsReadAgain: boolean;
    listsRead?: Promise<boolean>;
  },
  span: Span
) {
  const recordReads = recordReadsOf(records);
  deps.client.removeQueries({ type: 'inactive', predicate: recordReads });
  if (records.removed && !outcome.effectsResolved) {
    await span.span('crm.mailbox_removal.refresh.forget', () =>
      effects.forgetRemoved({
        companies: records.companies,
        contacts: records.contacts,
      })
    );
  }
  await span.span('crm.mailbox_removal.refresh.contacts', () =>
    effects.invalidateContacts()
  );
  const changed: (readonly unknown[])[] = [
    crmKeys.trash._def,
    crmKeys.trashRemoval._def,
    crmKeys.sharedMailboxes._def,
    crmKeys.contactByEmail._def,
    crmKeys.quickAccessContacts.queryKey,
    ...(records.sharingChanged || records.blocksChanged
      ? [crmKeys.emailPrivacy._def]
      : []),
    ...(records.sharingChanged
      ? [
          crmKeys.emailConsent._def,
          crmKeys.emailPolicy._def,
          crmKeys.emailPolicyHistory._def,
        ]
      : []),
  ];
  await span.span('crm.mailbox_removal.refresh.queries', () =>
    Promise.all([
      deps.client.invalidateQueries({
        predicate: (query) =>
          changed.some((key) => startsWith(query.queryKey, key)) ||
          recordReads(query),
      }),
      deps.client.invalidateQueries({ queryKey: soupKeys._def }),
      invalidatePipelineRecordQueries(
        deps.client,
        [...records.companies, ...records.contacts],
        () => true,
        false
      ),
    ])
  );
  await span.span('crm.mailbox_removal.refresh.soup', async () =>
    effects.refreshLists(deps.hasLiveCache(), 'any', {
      cacheRevalidates: outcome.cacheRevalidates,
      listsReadAgain:
        outcome.listsReadAgain || (await outcome.listsRead) === true,
    })
  );
}

const namedIds = (records: readonly TrashRecord[], type: TrashRecord['type']) =>
  records.filter((record) => record.type === type).map(({ id }) => id);

const graphqlRecord = (record: TrashRecord) => ({
  id: record.id,
  recordType:
    record.type === 'company' ? ('COMPANY' as const) : ('CONTACT' as const),
});

function startsWith(queryKey: readonly unknown[], prefix: readonly unknown[]) {
  return prefix.every((part, index) => queryKey[index] === part);
}

/** Matches the reads of one of the records: a company, its people, a person. */
function recordReadsOf(records: { companies: string[]; contacts: string[] }) {
  const variants = (ids: string[]) =>
    new Set(ids.flatMap((id) => [id, id.toLowerCase()]));
  const companies = variants(records.companies);
  const contacts = variants(records.contacts);
  const scopes: [readonly unknown[], Set<string>][] = [
    [crmKeys.company._def, companies],
    [crmKeys.companyContacts._def, companies],
    [crmKeys.contact._def, contacts],
  ];
  return ({ queryKey }: { queryKey: readonly unknown[] }) =>
    scopes.some(
      ([scope, ids]) =>
        startsWith(queryKey, scope) && ids.has(String(queryKey[scope.length]))
    );
}

export function createMailboxRemovalSource(
  deps: RemovalDependencies,
  teamId: Accessor<string | undefined>,
  userId: Accessor<string | undefined>
): MailboxRemovalSource {
  const effects = deps.effects ?? removalEffects;
  return {
    createSharedMailboxes: (enabled) =>
      useQuery(
        () => sharedMailboxesOptions(deps, teamId(), enabled()),
        () => deps.client
      ),
    createTrash: (enabled) =>
      useQuery(
        () => trashOptions(deps, teamId(), userId(), enabled()),
        () => deps.client
      ),
    createTrashRemoval: (removalId) =>
      useQuery(
        () => trashRemovalOptions(deps, teamId(), userId(), removalId()),
        () => deps.client
      ),
    preview: (linkId) =>
      Telemetry.span('crm.mailbox_removal.preview', async (span) => {
        span.setAttr('crm.mailbox_removal.link_id', linkId);
        const result = await deps.removals.preview(linkId);
        if (result.isErr()) {
          const refusal = refusalOf(result.error[0]?.code);
          span.setAttr('crm.mailbox_removal.refusal', refusal);
          return { ok: false, refusal };
        }
        const preview = result.value;
        span.setAttr('crm.mailbox_removal.companies', preview.companies);
        span.setAttr('crm.mailbox_removal.contacts', preview.contacts);
        span.setAttr(
          'crm.mailbox_removal.archived_companies',
          preview.archivedCompanies
        );
        return {
          ok: true,
          value: {
            mailbox: {
              linkId: preview.mailbox.linkId,
              email: preview.mailbox.email,
              userId: preview.mailbox.userId,
              sharing: preview.mailbox.sharing,
              isSharedInbox: preview.mailbox.isSharedInbox ?? false,
            },
            companies: preview.companies,
            contacts: preview.contacts,
            archivedCompanies: preview.archivedCompanies,
            revision: preview.revision,
          },
        };
      }),
    remove: ({ preview, requestKey }) =>
      Telemetry.span('crm.mailbox_removal.remove', async (span) => {
        span.setAttr('crm.mailbox_removal.link_id', preview.mailbox.linkId);
        span.setAttr('crm.mailbox_removal.sharing', preview.mailbox.sharing);
        const canCache = captureQueryAuthorization();
        const outcome = await span
          .span('crm.mailbox_removal.remove.save', (save) =>
            effects.remove(
              {
                linkId: preview.mailbox.linkId,
                revision: preview.revision,
                requestKey,
              },
              save,
              () => span.setAttr('crm.mailbox_removal.held', true)
            )
          )
          .catch((error: unknown) => ({
            refusal: writeRefusal(error),
          }));
        if ('refusal' in outcome) {
          span.setAttr('crm.mailbox_removal.refusal', outcome.refusal);
          return { ok: false, refusal: outcome.refusal };
        }
        // A queued write commits without its answer: the preview counted
        // what the server removed, as it refuses a removal that differs.
        const companies = outcome.payload?.companyIds ?? [];
        const contacts = outcome.payload?.contactIds ?? [];
        const removalId = outcome.payload?.removalId ?? null;
        if (removalId) span.setAttr('crm.mailbox_removal.id', removalId);
        if (outcome.payload?.stoppedSharing)
          span.setAttr('crm.mailbox_removal.stopped_sharing', true);
        if (canCache()) {
          fireAndForget(
            span.span('crm.mailbox_removal.remove.refresh', (refresh) =>
              refreshAfterRemoval(
                deps,
                effects,
                {
                  companies,
                  contacts,
                  removed: true,
                  sharingChanged:
                    outcome.payload?.stoppedSharing ?? preview.mailbox.sharing,
                  blocksChanged: preview.archivedCompanies > 0,
                },
                outcome,
                refresh
              )
            ),
            'crm'
          );
        }
        return {
          ok: true,
          value: {
            removalId,
            companies: outcome.payload ? companies.length : preview.companies,
            contacts: outcome.payload ? contacts.length : preview.contacts,
          },
        };
      }),
    previewDeletion: (records) =>
      Telemetry.span('crm.record_deletion.preview', async (span) => {
        span.setAttr('crm.record_deletion.named', records.length);
        if (records.length > MAX_DELETE_RECORDS) {
          span.setAttr('crm.record_deletion.refusal', 'too_large');
          return { ok: false, refusal: 'too_large' };
        }
        const result = await deps.removals.previewDeletion(records);
        if (result.isErr()) {
          const refusal = refusalOf(result.error[0]?.code);
          span.setAttr('crm.record_deletion.refusal', refusal);
          readDeleteRoleAgain(deps, refusal);
          return { ok: false, refusal };
        }
        const preview = result.value;
        span.setAttr('crm.record_deletion.companies', preview.companies);
        span.setAttr('crm.record_deletion.contacts', preview.contacts);
        return {
          ok: true,
          value: {
            records,
            companies: preview.companies,
            contacts: preview.contacts,
            pipelines: preview.pipelines,
            discussions: preview.discussions,
            domains: preview.domains,
            syncedCompanies: preview.syncedCompanies,
            revision: preview.revision,
          },
        };
      }),
    deleteRecords: ({ preview, blockDomains, requestKey }) =>
      Telemetry.span('crm.record_deletion.delete', async (span) => {
        span.setAttr('crm.record_deletion.named', preview.records.length);
        span.setAttr('crm.record_deletion.block_domains', blockDomains);
        const canCache = captureQueryAuthorization();
        const outcome = await span
          .span('crm.record_deletion.delete.save', (save) =>
            effects.delete(
              {
                records: preview.records.map(graphqlRecord),
                revision: preview.revision,
                requestKey,
                blockDomains,
              },
              save,
              () => span.setAttr('crm.record_deletion.held', true)
            )
          )
          .catch((error: unknown) => ({
            refusal: writeRefusal(error),
          }));
        if ('refusal' in outcome) {
          span.setAttr('crm.record_deletion.refusal', outcome.refusal);
          readDeleteRoleAgain(deps, outcome.refusal);
          return { ok: false, refusal: outcome.refusal };
        }
        // A queued write commits without its answer: the preview counted
        // what the server deleted, as it refuses a deletion that differs.
        const companies = outcome.payload?.companyIds ?? [];
        const contacts = outcome.payload?.contactIds ?? [];
        const removalId = outcome.payload?.removalId ?? null;
        if (removalId) span.setAttr('crm.mailbox_removal.id', removalId);
        const deleted = outcome.payload
          ? { companies, contacts }
          : {
              companies: namedIds(preview.records, 'company'),
              contacts: namedIds(preview.records, 'contact'),
            };
        const refresh = () => {
          if (!canCache()) return;
          fireAndForget(
            span.span('crm.record_deletion.delete.refresh', (refresh) =>
              refreshAfterRemoval(
                deps,
                effects,
                {
                  ...deleted,
                  removed: true,
                  sharingChanged: false,
                  blocksChanged: true,
                },
                outcome,
                refresh
              )
            ),
            'crm'
          );
        };
        return {
          ok: true,
          value: {
            removalId,
            companies: outcome.payload ? companies.length : preview.companies,
            contacts: outcome.payload ? contacts.length : preview.contacts,
            deleted,
            refresh,
          },
        };
      }),
    refreshAfterDeletion: (deleted) => {
      const canCache = captureQueryAuthorization();
      fireAndForget(
        Telemetry.span('crm.record_deletion.reviewed.refresh', (span) => {
          if (!canCache()) return Promise.resolve();
          return refreshAfterRemoval(
            deps,
            effects,
            {
              companies: [...deleted.companies],
              contacts: [...deleted.contacts],
              removed: true,
              sharingChanged: false,
              blocksChanged: true,
            },
            // Nothing in this tab saw the deletion: drop the records it
            // holds and read its lists again.
            {
              effectsResolved: false,
              cacheRevalidates: false,
              listsReadAgain: false,
            },
            span
          );
        }),
        'crm'
      );
    },
    restore: ({ removalId, records }) =>
      Telemetry.span('crm.trash.restore', async (span) => {
        span.setAttr('crm.mailbox_removal.id', removalId);
        span.setAttr('crm.trash.restore_all', !records);
        if (records) span.setAttr('crm.trash.record_count', records.length);
        const canCache = captureQueryAuthorization();
        const outcome = await span
          .span('crm.trash.restore.save', (save) =>
            effects.restore(
              {
                removalId,
                records: records?.map(graphqlRecord),
              },
              save
            )
          )
          .catch((error: unknown) => ({
            refusal: writeRefusal(error),
          }));
        if ('refusal' in outcome) {
          span.setAttr('crm.trash.refusal', outcome.refusal);
          readDeleteRoleAgain(deps, outcome.refusal);
          return { ok: false, refusal: outcome.refusal };
        }
        const payload = outcome.payload;
        const companies = payload?.restoredCompanyIds ?? [];
        const contacts = payload?.restoredContactIds ?? [];
        span.setAttr('crm.trash.restored', companies.length + contacts.length);
        if (canCache()) {
          fireAndForget(
            span.span('crm.trash.restore.refresh', (refresh) =>
              refreshAfterRemoval(
                deps,
                effects,
                {
                  companies,
                  contacts,
                  removed: false,
                  sharingChanged: false,
                  blocksChanged: true,
                },
                outcome,
                refresh
              )
            ),
            'crm'
          );
        }
        return {
          ok: true,
          value: {
            counted: !!payload,
            restoredCompanies: companies.length,
            restoredContacts: contacts.length,
            skippedCompanies: payload?.skippedCompanies ?? 0,
            skippedContacts: payload?.skippedContacts ?? 0,
            remaining: payload
              ? payload.remainingCompanies + payload.remainingContacts
              : 0,
          },
        };
      }),
  };
}
