import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  ThrownResultError,
  thrownResultErrorHasCode,
  throwOnErr,
} from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmRecordVisibilityResponse } from '@service-storage/generated/schemas/crmRecordVisibilityResponse';
import {
  type Query,
  type QueryClient,
  queryOptions,
  useMutation,
  useQuery,
} from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import type {
  RecordPrivacyCommands,
  RecordPrivacySource,
} from '../context/crm-sources';
import type { CrmContact } from '../core/contact';
import {
  privacyAnswer,
  privacyChangeFailure,
  type RecordPrivacy,
  type RecordPrivacyKind,
} from '../core/record-privacy';
import type { CrmRecordDependencies } from './dependencies';
import { crmKeys } from './keys';

/** A record whose visibility the control reads or changes. */
export type PrivacyRecord = { kind: RecordPrivacyKind; id: string };

/**
 * Who sees a record and whether the viewer could change it. Only the open
 * control reads it: eligibility rests on mail that keeps arriving, so every
 * open reads it again.
 */
export function recordPrivacyQueryOptions(
  deps: CrmRecordDependencies,
  record: PrivacyRecord
) {
  return queryOptions({
    queryKey: crmKeys.recordPrivacy(record.kind, record.id).queryKey,
    queryFn: ({ signal }) =>
      throwOnErr(() =>
        deps.storage.getCrmRecordVisibility({ ...record, signal })
      ),
    staleTime: 0,
    retry: false,
  });
}

function isContactOfCompany(query: Query, companyId: string) {
  const [scope, kind] = query.queryKey;
  if (scope !== 'crm' || kind !== 'contact') return false;
  const data = query.state.data;
  return (
    !data ||
    typeof data !== 'object' ||
    ('companyId' in data && data.companyId === companyId)
  );
}

function isContactPrivacy(query: Query) {
  const [scope, kind, recordKind] = query.queryKey;
  return (
    scope === 'crm' && kind === 'recordPrivacy' && recordKind === 'contact'
  );
}

/**
 * Shows a confirmed change on the record's own reads. Lists take the change
 * from the Soup patch the server sends its viewers. A company's people follow
 * it, so their open records read again.
 */
export async function showPrivacyChange(
  client: QueryClient,
  record: PrivacyRecord,
  answer: CrmRecordVisibilityResponse
) {
  client.setQueryData(
    crmKeys.recordPrivacy(record.kind, record.id).queryKey,
    answer
  );
  const isPrivate = answer.visibility === 'private';
  if (record.kind === 'contact') {
    client.setQueryData<CrmContact>(
      crmKeys.contact(record.id).queryKey,
      (contact) => contact && { ...contact, private: isPrivate }
    );
    return;
  }
  client.setQueryData<CrmCompanyResponse>(
    crmKeys.company(record.id).queryKey,
    (company) => company && { ...company, private: isPrivate }
  );
  await Promise.all([
    client.invalidateQueries({
      predicate: (query) => isContactOfCompany(query, record.id),
    }),
    client.invalidateQueries({ predicate: isContactPrivacy }),
  ]);
}

/** Makes a record private, or shares it with the team again. */
export function useSetRecordPrivacyMutation(deps: CrmRecordDependencies) {
  return useMutation(
    () => ({
      mutationFn: (input: PrivacyRecord & { visibility: RecordPrivacy }) =>
        Telemetry.span('crm.privacy_change', async (span) => {
          span.setAttr('crm.record_type', input.kind);
          span.setAttr('crm.record_id', input.id);
          span.setAttr('crm.visibility', input.visibility);
          const canCache = captureQueryAuthorization();
          try {
            const answer = await span.run(() =>
              throwOnErr(() => deps.storage.setCrmRecordVisibility(input))
            );
            if (canCache())
              await span.run(() =>
                showPrivacyChange(deps.client, input, answer)
              );
            span.setAttr('crm.privacy.outcome', 'success');
            return answer;
          } catch (error) {
            span.setAttr('crm.privacy.outcome', 'error');
            span.error('CRM record privacy change failed');
            if (!canCache()) throw error;
            await deps.client.invalidateQueries({
              queryKey: crmKeys.recordPrivacy(input.kind, input.id).queryKey,
              refetchType: 'none',
            });
            // The record's view shows that it is gone once it reads again.
            if (thrownResultErrorHasCode(error, 'NOT_FOUND'))
              await deps.client.invalidateQueries({
                queryKey: (input.kind === 'company'
                  ? crmKeys.company(input.id)
                  : crmKeys.contact(input.id)
                ).queryKey,
              });
            throw error;
          }
        }),
    }),
    () => deps.client
  );
}

/** A fresh read of who sees `record`. */
export async function readRecordPrivacy(
  deps: CrmRecordDependencies,
  record: PrivacyRecord
) {
  return privacyAnswer(
    await deps.client.fetchQuery(recordPrivacyQueryOptions(deps, record))
  );
}

/** The open control's read of who sees `record`. */
export function createRecordPrivacySource(
  deps: CrmRecordDependencies,
  record: Accessor<PrivacyRecord>,
  enabled: Accessor<boolean>
): RecordPrivacySource {
  const query = useQuery(
    () => ({
      ...recordPrivacyQueryOptions(deps, record()),
      enabled: enabled(),
    }),
    () => deps.client
  );
  // Only an answer read since the control opened counts: an older one may
  // refuse a choice that is open now, and stays up when this open's read fails.
  const openedAt = createMemo<number>(
    (last) => (enabled() ? Date.now() : last),
    0
  );
  const current = () => query.dataUpdatedAt >= openedAt();
  // A read in flight (a reopen's, or Try again's) shows as loading even while
  // an older failure is still on the query.
  const failed = () =>
    query.isError &&
    !query.isFetching &&
    query.errorUpdatedAt >= openedAt() &&
    !current();
  return {
    failed,
    // A pending query's data would suspend the header around the control.
    answer: () =>
      !query.isPending && current() && query.data
        ? privacyAnswer(query.data)
        : undefined,
    retry: () => {
      fireAndForget(query.refetch(), 'crm');
    },
  };
}

/** Changes who sees a record, reporting a refusal by its cause. */
export function createRecordPrivacyCommands(
  deps: CrmRecordDependencies
): RecordPrivacyCommands {
  const mutation = useSetRecordPrivacyMutation(deps);
  return {
    pending: () => mutation.isPending,
    async change(record, visibility) {
      try {
        const answer = await mutation.mutateAsync({ ...record, visibility });
        return { ok: true, answer: privacyAnswer(answer) };
      } catch (error) {
        return {
          ok: false,
          failure: privacyChangeFailure(
            error instanceof ThrownResultError
              ? error.errors.map((e) => e.code)
              : []
          ),
        };
      }
    },
  };
}
