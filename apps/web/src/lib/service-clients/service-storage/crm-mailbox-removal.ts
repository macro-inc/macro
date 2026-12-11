import { SERVER_HOSTS } from '@core/constant/servers';
import {
  type FetchWithTokenErrorCode,
  fetchWithToken,
} from '@core/util/fetchWithToken';
import type { ResultError } from '@core/util/result';
import { statusError } from '@core/util/safeFetch';
import type { DeletionPreview } from './generated/schemas/deletionPreview';
import type { RecordRemoval } from './generated/schemas/recordRemoval';
import type { RecordRemovalDetail } from './generated/schemas/recordRemovalDetail';
import type { RemovalErrorResponse } from './generated/schemas/removalErrorResponse';
import type { RemovalPreview } from './generated/schemas/removalPreview';
import type { RemovedRecord } from './generated/schemas/removedRecord';
import type { SharedMailbox } from './generated/schemas/sharedMailbox';

export type {
  DeletionPreview,
  RecordRemoval,
  RecordRemovalDetail,
  RemovalPreview,
  SharedMailbox,
};

/** Why the storage service refused a removal, a Trash read or a restore. */
export const CRM_REMOVAL_ERROR_CODES = [
  'removal_permission_required',
  'deletion_permission_required',
  'mailbox_unavailable',
  'mailbox_still_sharing',
  'records_unavailable',
  'deletion_too_large',
  'confirmation_required',
  'removal_preview_stale',
  'removal_request_reused',
  'removal_unavailable',
  'invalid_request',
  'crm_access_denied',
  'contended',
  'blocks_connected_mailbox',
  'storage_error',
] as const;

const ROOT = `${SERVER_HOSTS['document-storage-service']}/crm`;

export type CrmRemovalErrorCode = (typeof CRM_REMOVAL_ERROR_CODES)[number];

export function isCrmRemovalErrorCode(
  code: string | undefined
): code is CrmRemovalErrorCode {
  return (CRM_REMOVAL_ERROR_CODES as readonly string[]).includes(code ?? '');
}

async function removalErrorHandler(
  response: Response
): Promise<ResultError<CrmRemovalErrorCode | FetchWithTokenErrorCode>> {
  const body = (await response
    .json()
    .catch(() => null)) as RemovalErrorResponse | null;
  if (isCrmRemovalErrorCode(body?.code))
    return { code: body.code, message: body.message };
  return statusError(response.status);
}

export const crmMailboxRemovalClient = {
  /** Every mailbox that shares or has shared with the team; admins only. */
  sharedMailboxes: (signal?: AbortSignal) =>
    fetchWithToken<SharedMailbox[], CrmRemovalErrorCode>(
      `${ROOT}/shared-mailboxes`,
      {
        signal,
        errorResponseHandler: removalErrorHandler,
      }
    ),
  /** What removing a mailbox's records would take; changes nothing. */
  preview: (linkId: string) =>
    fetchWithToken<RemovalPreview, CrmRemovalErrorCode>(
      `${ROOT}/mailbox-removals/preview`,
      {
        method: 'POST',
        body: JSON.stringify({ linkId }),
        errorResponseHandler: removalErrorHandler,
      }
    ),
  /** What deleting the records would take; changes nothing. */
  previewDeletion: (records: RemovedRecord[]) =>
    fetchWithToken<DeletionPreview, CrmRemovalErrorCode>(
      `${ROOT}/record-deletions/preview`,
      {
        method: 'POST',
        body: JSON.stringify({ records }),
        errorResponseHandler: removalErrorHandler,
      }
    ),
  /** The removals the caller may see: every one for an admin, their own otherwise. */
  trash: (signal?: AbortSignal) =>
    fetchWithToken<RecordRemoval[], CrmRemovalErrorCode>(`${ROOT}/trash`, {
      signal,
      errorResponseHandler: removalErrorHandler,
    }),
  removal: (removalId: string, signal?: AbortSignal) =>
    fetchWithToken<RecordRemovalDetail, CrmRemovalErrorCode>(
      `${ROOT}/trash/${encodeURIComponent(removalId)}`,
      { signal, errorResponseHandler: removalErrorHandler }
    ),
};
