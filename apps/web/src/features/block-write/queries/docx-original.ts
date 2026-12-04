import { isResponseFreeNetworkError } from '@core/util/request-error';
import { thrownResultErrorHasCode } from '@core/util/result';
import { queryOptions } from '@tanstack/solid-query';
import { docxKeys } from './keys';

/** Retries for a request that got no response (a dropped connection). */
export const DOCX_NETWORK_RETRIES = 2;
export const DOCX_RETRY_DELAY_MS = 1_000;

/** Share the original download and wait briefly for a newly uploaded DOCX. */
export function docxOriginalQueryOptions(
  documentId: string,
  download: () => Promise<Uint8Array>
) {
  const deadline = Date.now() + 30_000;
  let networkRetries = 0;
  return queryOptions({
    queryKey: docxKeys.original(documentId).queryKey,
    queryFn: download,
    // Only a confirmed processing response is retryable until the deadline,
    // and a request that got no response at all a few times of its own.
    retry: (_failureCount: number, error: Error) => {
      if (Date.now() >= deadline) return false;
      if (thrownResultErrorHasCode(error, 'CONFLICT')) return true;
      if (
        !isResponseFreeNetworkError(error) ||
        networkRetries >= DOCX_NETWORK_RETRIES
      )
        return false;
      networkRetries++;
      return true;
    },
    retryDelay: DOCX_RETRY_DELAY_MS,
  });
}
