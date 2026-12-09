import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import { fireAndForget } from '@core/util/fireAndForget';
import { type ResultError, ThrownResultError } from '@core/util/result';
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
import type { PeopleGroupBlock as WirePeopleGroupBlock } from '@service-storage/generated/schemas/peopleGroupBlock';
import type { PeopleMerges as WirePeopleMerges } from '@service-storage/generated/schemas/peopleMerges';
import {
  CrmGraphqlWriteError,
  commitGraphqlCrmMerge,
} from '@service-storage/graphql-crm-edits';
import type { QueryClient } from '@tanstack/solid-query';
import { match } from 'ts-pattern';
import { z } from 'zod';
import type {
  MergeBlock,
  MergeCommands,
  MergePeopleGroupBlock,
  MergePeopleMerges,
  MergeRecordType,
  MergeRefusal,
  MergeSharingChoice,
} from '../core/merge';
import {
  refreshCrmCompanyEditLists,
  refreshCrmCreateLists,
} from './create-refresh';
import type { CrmCreateDependencies } from './dependencies';
import { crmKeys } from './keys';
import { isPipelineRowsQueryKey } from './pipeline-record-previews';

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

/** A group's block as the dialog reads it; an unknown kind still blocks. */
function peopleGroupBlock(
  block: WirePeopleGroupBlock | null | undefined
): MergePeopleGroupBlock | null {
  if (!block) return null;
  return match(block)
    .with({ kind: 'archived_people' }, (known) => known)
    .with({ kind: 'too_many_people' }, (known) => known)
    .exhaustive((): MergePeopleGroupBlock => ({ kind: 'unknown' }));
}

function peopleMerges(
  merges: WirePeopleMerges | null | undefined
): MergePeopleMerges | null {
  if (!merges) return null;
  return {
    ...merges,
    groups: merges.groups.map((group) => ({
      ...group,
      blocked: peopleGroupBlock(group.blocked),
    })),
  };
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

const blockedMerge = z.discriminatedUnion('kind', [
  z.object({
    kind: z.literal('same_address_people'),
    people: z.array(
      z.object({
        address: z.string(),
        contactId: z.string(),
        name: z.string().nullish(),
        recordId: z.string(),
        archived: z.boolean(),
      })
    ),
  }),
  z.object({
    kind: z.literal('different_companies'),
    people: z.array(
      z.object({
        contactId: z.string(),
        name: z.string().nullish(),
        companyId: z.string(),
        companyName: z.string(),
      })
    ),
  }),
]);

function commitRefusal(error: unknown): MergeRefusal {
  const code =
    error instanceof ThrownResultError ? error.errors[0]?.code : undefined;
  const extensions =
    error instanceof CrmGraphqlWriteError ? error.extensions : undefined;
  const blocked = blockedMerge.safeParse(extensions?.blocked);
  return {
    code:
      code && CRM_MERGE_ERROR_CODES.includes(code) ? code : 'merge_unconfirmed',
    blocked: blocked.success
      ? blocked.data
      : extensions?.blocked
        ? { kind: 'unknown' }
        : null,
    currentId:
      typeof extensions?.currentId === 'string' ? extensions.currentId : null,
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
  graphql?: {
    hasLiveCache: boolean;
    effectsResolved: boolean;
    cacheRevalidates: boolean;
    listsReadAgain: boolean;
    listsRead?: Promise<boolean>;
    contactsOnly: boolean;
  },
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
  if (!graphql?.effectsResolved) {
    await step('crm.merge.refresh.forget', () =>
      forgetMergedCrmRecords({
        companies: merged.companies.map((id) => id.toLowerCase()),
        contacts: merged.contacts.map((id) => id.toLowerCase()),
      })
    );
  }
  await step('crm.merge.refresh.contacts', () => invalidateCachedCrmContacts());
  await step('crm.merge.refresh.queries', async () => {
    await client.cancelQueries({
      predicate: (query) =>
        isPipelineRowsQueryKey(query.queryKey) ||
        (query.queryKey[0] === 'crm' &&
          query.queryKey[1] === 'pipelineRecordPreview'),
    });
    await Promise.all([
      client.invalidateQueries({ queryKey: crmKeys._def }),
      client.invalidateQueries({ queryKey: soupKeys._def }),
    ]);
  });
  await step('crm.merge.refresh.soup', async () => {
    if (!graphql) return refreshActiveGraphqlSoupQueries();
    // The exchange may still be reading the lists behind the answer: read
    // them here only if it could not.
    const lists = {
      ...graphql,
      listsReadAgain:
        graphql.listsReadAgain || (await graphql.listsRead) === true,
    };
    return lists.contactsOnly
      ? refreshCrmCreateLists(lists.hasLiveCache, 'contact', lists)
      : refreshCrmCompanyEditLists(lists.hasLiveCache, lists);
  });
}

/** Review and commit merges of one CRM record type. */
export function createMergeCommands(
  deps: CrmCreateDependencies,
  recordType: MergeRecordType
): MergeCommands {
  return {
    review({ survivorId, sourceIds, keepPeople = [] }) {
      return Telemetry.span('crm.merge.review', async (span) => {
        span.setAttr('crm.merge.record_type', recordType);
        span.setAttr('crm.record_id', survivorId);
        span.setAttr('crm.merge.source_count', sourceIds.length);
        const result = await deps.storage.previewCrmMerge({
          recordType,
          survivorId,
          sourceIds,
          // Only a review that listed people's groups leads here, so only a
          // server that reads the field gets it; older ones refuse it.
          ...(keepPeople.length > 0 ? { keepPeople } : {}),
        });
        if (result.isErr()) {
          const refusal = refusalOf(result.error);
          span.setAttr('crm.merge.refusal', refusal.code);
          return { ok: false, refusal };
        }
        span.setAttr('crm.merge.blocked', result.value.blocked?.kind ?? 'none');
        span.setAttr('crm.merge.conflict_count', result.value.conflicts.length);
        span.setAttr(
          'crm.merge.people_groups',
          result.value.peopleMerges?.groups.length ?? 0
        );
        const people = peopleMerges(result.value.peopleMerges);
        return {
          ok: true,
          value: {
            ...result.value,
            blocked: mergeBlock(result.value.blocked),
            ...(people ? { peopleMerges: people } : {}),
          },
        };
      });
    },
    commit({ people = [], ...input }, onHeld) {
      return Telemetry.span('crm.merge.commit', async (span) => {
        span.setAttr('crm.merge.record_type', recordType);
        span.setAttr('crm.record_id', input.survivorId);
        span.setAttr('crm.merge.source_count', input.sourceIds.length);
        span.setAttr('crm.merge.sharing_rules', input.sharingRules);
        span.setAttr('crm.merge.people_groups', people.length);
        const canCache = captureQueryAuthorization();
        const sharing = (choice: MergeSharingChoice) =>
          choice === 'keep' ? ('KEEP' as const) : ('STOP' as const);
        const outcome = await span
          .span('crm.merge.commit.save', (save) =>
            commitGraphqlCrmMerge(
              {
                ...input,
                recordType: recordType === 'company' ? 'COMPANY' : 'CONTACT',
                sharingRules: sharing(input.sharingRules),
                // Sent only when the review listed groups, which only a
                // server that takes the field does.
                ...(people.length > 0
                  ? {
                      people: people.map((merge) => ({
                        ...merge,
                        sharingRules: sharing(merge.sharingRules),
                      })),
                    }
                  : {}),
              },
              save,
              () => {
                span.setAttr('crm.merge.held', true);
                onHeld?.();
              }
            )
          )
          .catch((error: unknown) => ({ refusal: commitRefusal(error) }));
        if ('refusal' in outcome) {
          const { refusal } = outcome;
          span.setAttr('crm.merge.refusal', refusal.code);
          return { ok: false, refusal };
        }
        if (outcome.payload)
          span.setAttr('crm.merge.id', outcome.payload.mergeId);
        const survivorId = outcome.payload?.survivorId ?? input.survivorId;
        const mergedIds = outcome.payload?.mergedIds ?? input.sourceIds;
        if (canCache()) {
          // The merge is done: the dialog closes now, and what it moved reads
          // again behind it. Refetching open lists can take seconds.
          fireAndForget(
            span.span('crm.merge.commit.refresh', (refresh) =>
              refreshAfterMerge(
                deps.client,
                {
                  companies: recordType === 'company' ? mergedIds : [],
                  contacts:
                    recordType === 'contact'
                      ? mergedIds
                      : people.flatMap((merge) => merge.sourceIds),
                },
                {
                  ...outcome,
                  hasLiveCache: deps.hasLiveCache(),
                  contactsOnly: recordType === 'contact',
                },
                refresh
              )
            ),
            'crm'
          );
        }
        return {
          ok: true,
          value: { survivorId, mergedIds },
        };
      });
    },
  };
}
