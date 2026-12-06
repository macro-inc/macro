import type { ResultError } from '@core/util/result';
import { storageServiceClient } from '@service-storage/client';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import type { Result } from 'neverthrow';
import type { Accessor } from 'solid-js';
import { wordDownloadKeys } from './keys';

/**
 * How long after its upload a Word document's parts or kept original can
 * still arrive. Storage keeps the upload for a day.
 */
export const WORD_UPLOAD_RETENTION_MS = 24 * 60 * 60 * 1000;

type ExportDocument = (args: {
  documentId: string;
}) => Promise<Result<unknown, ResultError<string>[]>>;

/**
 * Whether document storage answers that a Word document has nothing to
 * download: no stored parts and no kept original, past the time either could
 * still arrive. A served export means it has something. Any other failure,
 * still processing included, is no answer either way: it throws, so it is
 * never kept as one and the next viewer asks again.
 */
export async function isWordDownloadUnavailable(
  documentId: string,
  exportDocument: ExportDocument
): Promise<boolean> {
  const exported = await exportDocument({ documentId });
  if (exported.isOk()) return false;
  if (exported.error.some((error) => error.code === 'NOT_FOUND')) return true;
  throw exported.error;
}

/**
 * Whether a Word document uploaded more than a day ago has nothing left to
 * download. A newer one is never asked about: asking builds the export of a
 * document that has its parts.
 */
export function wordDownloadUnavailableQueryOptions(
  documentId: string,
  uploadedAt: string | null | undefined
) {
  const uploaded = uploadedAt ? Date.parse(uploadedAt) : Number.NaN;
  return queryOptions({
    queryKey: wordDownloadKeys.unavailable(documentId).queryKey,
    queryFn: () =>
      isWordDownloadUnavailable(documentId, (args) =>
        storageServiceClient.exportDocument(args)
      ),
    enabled: !!documentId && Date.now() - uploaded > WORD_UPLOAD_RETENTION_MS,
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
}

export function useWordDownloadUnavailableQuery(
  documentId: Accessor<string>,
  uploadedAt: Accessor<string | null | undefined>
) {
  return useQuery(() =>
    wordDownloadUnavailableQueryOptions(documentId(), uploadedAt())
  );
}
