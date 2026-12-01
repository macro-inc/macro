import { fireAndForget } from '@core/util/fireAndForget';
import type { ResultError } from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { soupKeys } from '@queries/soup/keys';
import {
  CRM_MERGE_ERROR_CODES,
  type CrmMergeError,
} from '@service-storage/client';
import { invalidateCachedCrmContacts } from '@service-storage/crm-contacts';
import {
  forgetMergedCrmRecords,
  type MergedCrmRecords,
} from '@service-storage/crm-record-merge';
import type { MergeBlock as WireMergeBlock } from '@service-storage/generated/schemas/mergeBlock';
import type { QueryClient } from '@tanstack/solid-query';
import { match } from 'ts-pattern';
import type {
  MergeBlock,
  MergeCommands,
  MergeRecordType,
  MergeRefusal,
} from '../core/merge';
import type { CrmRecordDependencies } from './dependencies';
import { crmKeys } from './keys';

/**
 * The review's block as the dialog reads it, with the people it names. A
 * kind this build doesn't know reads as `unknown`, a generic refusal.
 */
function mergeBlock(
  block: WireMergeBlock | null | undefined
): MergeBlock | null {
  if (!block) return null;
  return match(block)
    .with({ kind: 'same_address_people' }, (known) => known)
    .with({ kind: 'different_companies' }, (known) => known)
    .exhaustive((): MergeBlock => ({ kind: 'unknown' }));
}

function refusalOf(errors: ResultError<string>[]): MergeRefusal {
  const first = errors[0] as Partial<CrmMergeError> | undefined;
  return {
    // Without a merge code the server's answer was lost or never came: a
    // commit may have gone through, and only its request key can tell; a
    // review changed nothing and is asked for again.
    code:
      first?.code && CRM_MERGE_ERROR_CODES.includes(first.code)
        ? first.code
        : 'merge_unconfirmed',
    blocked: mergeBlock(first?.blocked),
    currentId: first?.currentId ?? null,
  };
}

/**
 * Everything a merge moved is read again: CRM lists, records and pipelines,
 * Soup lists, and contacts' company summaries. The merged records' cached
 * copies go, so their chips read the record that stays, and so do their
 * unopened reads: kept, the next open would show a merged record as it was,
 * under its old id, until the read went stale. An open read refetches and
 * moves to the record that stays. Each step is a child of `span` when given.
 */
export async function refreshAfterMerge(
  client: QueryClient,
  merged: MergedCrmRecords,
  span?: Span
) {
  const step = (name: string, operation: () => Promise<unknown>) =>
    span ? span.span(name, operation) : operation();
  const ids = (list: readonly string[]) => [
    ...new Set(list.flatMap((id) => [id, id.toLowerCase()])),
  ];
  const companies = ids(merged.companies);
  const contacts = ids(merged.contacts);
  for (const id of companies) {
    client.removeQueries({
      queryKey: crmKeys.company(id).queryKey,
      type: 'inactive',
    });
    client.removeQueries({
      queryKey: crmKeys.companyContacts(id).queryKey,
      type: 'inactive',
    });
  }
  for (const id of contacts) {
    client.removeQueries({
      queryKey: crmKeys.contact(id).queryKey,
      type: 'inactive',
    });
  }
  await step('crm.merge.refresh.forget', () =>
    forgetMergedCrmRecords({
      companies: merged.companies.map((id) => id.toLowerCase()),
      contacts: merged.contacts.map((id) => id.toLowerCase()),
    })
  );
  await step('crm.merge.refresh.contacts', () => invalidateCachedCrmContacts());
  await step('crm.merge.refresh.queries', () =>
    Promise.all([
      client.invalidateQueries({ queryKey: crmKeys._def }),
      client.invalidateQueries({ queryKey: soupKeys._def }),
    ])
  );
  await step('crm.merge.refresh.soup', () => refreshActiveGraphqlSoupQueries());
}

/** Review and commit merges of `recordType` through `POST /crm/merges`. */
export function createMergeCommands(
  deps: CrmRecordDependencies,
  recordType: MergeRecordType
): MergeCommands {
  return {
    review({ survivorId, sourceIds }) {
      return Telemetry.span('crm.merge.review', async (span) => {
        span.setAttr('crm.merge.record_type', recordType);
        span.setAttr('crm.record_id', survivorId);
        span.setAttr('crm.merge.source_count', sourceIds.length);
        const result = await deps.storage.previewCrmMerge({
          recordType,
          survivorId,
          sourceIds,
        });
        if (result.isErr()) {
          const refusal = refusalOf(result.error);
          span.setAttr('crm.merge.refusal', refusal.code);
          return { ok: false, refusal };
        }
        span.setAttr('crm.merge.blocked', result.value.blocked?.kind ?? 'none');
        span.setAttr('crm.merge.conflict_count', result.value.conflicts.length);
        return {
          ok: true,
          value: { ...result.value, blocked: mergeBlock(result.value.blocked) },
        };
      });
    },
    commit(input) {
      return Telemetry.span('crm.merge.commit', async (span) => {
        span.setAttr('crm.merge.record_type', recordType);
        span.setAttr('crm.record_id', input.survivorId);
        span.setAttr('crm.merge.source_count', input.sourceIds.length);
        span.setAttr('crm.merge.sharing_rules', input.sharingRules);
        const result = await span.span('crm.merge.commit.save', async () =>
          deps.storage.commitCrmMerge({ recordType, ...input })
        );
        if (result.isErr()) {
          const refusal = refusalOf(result.error);
          span.setAttr('crm.merge.refusal', refusal.code);
          return { ok: false, refusal };
        }
        span.setAttr('crm.merge.id', result.value.mergeId);
        // The merge is done: the dialog closes now, and what it moved reads
        // again behind it. Refetching open lists can take seconds.
        fireAndForget(
          span.span('crm.merge.commit.refresh', (refresh) =>
            refreshAfterMerge(
              deps.client,
              {
                companies:
                  recordType === 'company' ? result.value.mergedIds : [],
                contacts:
                  recordType === 'contact' ? result.value.mergedIds : [],
              },
              refresh
            )
          ),
          'crm'
        );
        return {
          ok: true,
          value: {
            survivorId: result.value.survivorId,
            mergedIds: result.value.mergedIds,
          },
        };
      });
    },
  };
}
