import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import type { FetchWithTokenErrorCode } from '@core/util/fetchWithToken';
import type { ResultError } from '@core/util/result';
import { queryOptions } from '@tanstack/solid-query';
import { ResultAsync } from 'neverthrow';
import type { CrmRecordTarget } from '../core/record';
import type {
  CrmContactMention,
  CrmMentionLookup,
  CrmMentionLookupError,
} from '../mention-record';
import type { CrmRecordDependencies } from './dependencies';
import { crmKeys } from './keys';

/** The team's CRM records by address, for chips written without a CRM id. */
export function crmMentionLookup(
  deps: Pick<CrmRecordDependencies, 'storage'>
): CrmMentionLookup<ResultError<FetchWithTokenErrorCode>[]> {
  return {
    contactByEmail: (email, signal) =>
      new ResultAsync(deps.storage.getContactByEmail({ email, signal })).map(
        ({ contact }) => contact?.id
      ),
    companyByDomain: (domain, signal) =>
      new ResultAsync(deps.storage.getCompanyByDomain({ domain, signal })).map(
        ({ company }) => company?.id
      ),
  };
}

/** Query policy for resolving a legacy @domain company mention to its CRM id. */
export function companyMentionQueryOptions(params: {
  account: string | undefined;
  domain: string;
  enabled: boolean;
  isAllowed: () => boolean;
  lookup: (
    mention: CrmContactMention,
    signal: AbortSignal | undefined
  ) => ResultAsync<CrmRecordTarget | undefined, CrmMentionLookupError>;
}) {
  return queryOptions({
    queryKey: crmKeys.companyByDomain(params.account, params.domain).queryKey,
    enabled: params.enabled,
    staleTime: 60_000,
    retry: false,
    queryFn: async ({ signal }) => {
      const authorized = captureQueryAuthorization();
      const result = await params.lookup(
        { contactId: '', emailOrDomain: params.domain, isCompany: true },
        signal
      );
      if (
        !authorized() ||
        !params.isAllowed() ||
        signal.aborted ||
        result.isErr()
      ) {
        return null;
      }
      return result.value?.id ?? null;
    },
  });
}
