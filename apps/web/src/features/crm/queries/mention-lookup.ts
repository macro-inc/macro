import type { FetchWithTokenErrorCode } from '@core/util/fetchWithToken';
import type { ResultError } from '@core/util/result';
import { ResultAsync } from 'neverthrow';
import type { CrmMentionLookup } from '../mention-record';
import type { CrmRecordDependencies } from './dependencies';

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
