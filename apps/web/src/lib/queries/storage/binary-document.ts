import type { FetchError } from '@core/service';
import {
  failedContentReason,
  PREVIEW_FAILED,
  PREVIEW_PENDING,
} from '@core/util/preview-pending';
import { catchToResult, type ResultError, throwOnErr } from '@core/util/result';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { Span } from '@macro-inc/observability';
import { storageServiceClient } from '@service-storage/client';
import type { GetDocumentResponseData } from '@service-storage/generated/schemas';
import { fetchBinary } from '@service-storage/util/fetchBinary';
import { useQuery } from '@tanstack/solid-query';
import { err, ok, type Result } from 'neverthrow';
import type { Accessor } from 'solid-js';
import { queryClient } from '../client';
import { waitForDocumentPresignedUrlReady } from './document-location';
import { binaryDocumentKeys } from './keys';

const BINARY_DOCUMENT_STALE_TIME = 5 * 60 * 1000; // 5 minutes
const BINARY_DOCUMENT_GC_TIME = 10 * 60 * 1000; // 10 minutes

type BinaryDocumentData = GetDocumentResponseData & { blobUrl: string };

export type BinaryDocumentError =
  | FetchError
  | 'INVALID_DOCUMENT'
  | typeof PREVIEW_PENDING
  | typeof PREVIEW_FAILED;

/**
 * Runs one phase of a load as a child of the caller's span. Without one it
 * runs untraced: most callers load a file inside a span of their own or not
 * at all, and a root span per call would trace every embedded image.
 */
function loadPhase<T>(
  span: Span | undefined,
  name: string,
  run: (phase: Span | undefined) => Promise<T>
): Promise<T> {
  return span ? span.span(name, run) : run(undefined);
}

export async function fetchBinaryDocumentData(
  documentId: string,
  span?: Span,
  signal?: AbortSignal
): Promise<Result<BinaryDocumentData, ResultError<BinaryDocumentError>[]>> {
  const maybeDocument = await loadPhase(
    span,
    'file.metadata',
    async (phase) => {
      phase?.setAttr('document.id', documentId);
      const result = await storageServiceClient.getDocumentMetadata({
        documentId,
        init: { signal },
      });
      if (result.isErr()) phase?.error('Document metadata unavailable');
      return result;
    }
  );
  if (maybeDocument.isErr()) return err(maybeDocument.error);

  const documentData = maybeDocument.value;
  const versionId = documentData.documentMetadata.documentVersionId;

  // A file just stored (an email attachment's first open) stays pending until
  // its upload is finalized; each attempt is one more location request. A load
  // that joins another's wait for the same version counts none.
  const location = await loadPhase(span, 'file.location', async (phase) => {
    let attempts = 0;
    const location = await waitForDocumentPresignedUrlReady({
      documentId,
      versionId,
      onAttempt: () => {
        attempts += 1;
      },
    }).catch((error) => {
      console.error('error waiting for binary document location', error);
      return undefined;
    });
    phase?.setAttr('file.location.attempts', attempts);
    phase?.setAttr(
      'file.location.state',
      location?.content.state ?? 'unavailable'
    );
    const failure = location && failedContentReason(location.content);
    if (failure) phase?.setAttr('file.content.failure', failure);
    return location;
  });

  if (location && failedContentReason(location.content)) {
    return err([
      { code: PREVIEW_FAILED, message: 'The document can’t be previewed' },
    ]);
  }

  if (
    location?.content.state === 'pending' ||
    location?.content.state === 'failed'
  ) {
    return err([
      { code: PREVIEW_PENDING, message: 'The document is not ready to view' },
    ]);
  }

  if (
    !location ||
    location.content.state !== 'ready' ||
    location.type !== 'presignedUrl' ||
    !location.presignedUrl
  ) {
    return err([
      {
        code: 'INVALID_DOCUMENT',
        message: 'Document location is not ready as a presigned URL',
      },
    ]);
  }

  return ok({
    ...documentData,
    blobUrl: location.presignedUrl,
  });
}

/** A stored file's bytes with the metadata they were loaded with. */
export type DocumentFile = Omit<BinaryDocumentData, 'blobUrl'> & {
  blob: Blob;
};

async function fetchDocumentFile(
  documentId: string,
  span?: Span,
  signal?: AbortSignal
): Promise<DocumentFile> {
  const { blobUrl, ...data } = await throwOnErr(() =>
    fetchBinaryDocumentData(documentId, span, signal)
  );
  // A discarded prefetch stops here at the latest, before the download.
  signal?.throwIfAborted();
  const blob = await throwOnErr(() =>
    loadPhase(span, 'file.transfer', async (phase) => {
      phase?.setAttr('document.id', documentId);
      const result = await fetchBinary(blobUrl, 'blob', { signal });
      if (result.isErr()) phase?.error('File transfer failed');
      else phase?.setAttr('file.size', result.value.size);
      return result;
    })
  );
  return { ...data, blob };
}

// Long enough to cover a split opening, short enough that an unused file
// leaves memory soon and a viewer never shows bytes fetched long before.
const PREFETCHED_FILE_TTL = 30 * 1000;

type PrefetchedDocumentFile = {
  file: DocumentFile;
  generation: ReturnType<typeof cacheSessionGeneration.capture>;
};

function prefetchedFileQueryOptions(documentId: string, span?: Span) {
  return {
    queryKey: binaryDocumentKeys.prefetchedFile(documentId).queryKey,
    queryFn: async ({
      signal,
    }: {
      signal: AbortSignal;
    }): Promise<PrefetchedDocumentFile> => {
      const generation = cacheSessionGeneration.capture();
      return {
        generation,
        file: await fetchDocumentFile(documentId, span, signal),
      };
    },
    staleTime: PREFETCHED_FILE_TTL,
    gcTime: PREFETCHED_FILE_TTL,
    retry: false,
  };
}

/**
 * Starts loading a file a viewer is about to open, such as an email
 * attachment whose split opens next, so the download overlaps the split
 * opening. `span` is the action it is loaded for.
 */
export function prefetchDocumentFile(documentId: string, span?: Span) {
  queryClient.prefetchQuery(prefetchedFileQueryOptions(documentId, span));
}

/**
 * Drops a prefetched file that no viewer will take, such as one whose viewer
 * was already open in a split, so a later load can't pick up its metadata.
 * A prefetch still running is cancelled before it downloads the file.
 */
export function discardPrefetchedDocumentFile(documentId: string) {
  queryClient.removeQueries({
    queryKey: binaryDocumentKeys.prefetchedFile(documentId).queryKey,
    exact: true,
  });
}

/**
 * The prefetched load of a file, taken once: a viewer that opens it again, or
 * retries after a failed load, fetches fresh metadata and a fresh signed URL.
 * A load still running is joined; an expired, failed, or pre-session-change
 * one is dropped.
 */
async function takePrefetchedDocumentFile(
  documentId: string
): Promise<DocumentFile | undefined> {
  const options = prefetchedFileQueryOptions(documentId);
  const state = queryClient.getQueryState(options.queryKey);
  const usable =
    state?.fetchStatus === 'fetching' ||
    (state?.status === 'success' &&
      Date.now() - state.dataUpdatedAt < PREFETCHED_FILE_TTL);
  const prefetched = usable
    ? await catchToResult(() => queryClient.fetchQuery(options))
    : undefined;
  queryClient.removeQueries({ queryKey: options.queryKey, exact: true });
  if (!prefetched?.isOk()) return undefined;
  if (!cacheSessionGeneration.isCurrent(prefetched.value.generation))
    return undefined;
  return prefetched.value.file;
}

/**
 * Loads a file for a viewer, phase by phase under `span`: metadata, location,
 * then the bytes. A file `prefetchDocumentFile` started is used instead.
 */
export async function loadDocumentFile(
  documentId: string,
  span?: Span
): Promise<DocumentFile> {
  const prefetched = await takePrefetchedDocumentFile(documentId);
  span?.setAttr('file.prefetched', prefetched !== undefined);
  return prefetched ?? fetchDocumentFile(documentId, span);
}

/**
 * A document's bytes through a freshly signed URL, for copy and download of
 * an image shown from a presigned URL that may have expired since it loaded.
 */
export async function fetchBinaryDocumentBlob(
  documentId: string
): Promise<Blob | undefined> {
  const data = await fetchBinaryDocumentData(documentId);
  if (data.isErr()) return undefined;

  const blob = await fetchBinary(data.value.blobUrl, 'blob');
  return blob.isOk() ? blob.value : undefined;
}

async function fetchBinaryDocument(documentId: string): Promise<string> {
  const data = await throwOnErr(() => fetchBinaryDocumentData(documentId));
  return data.blobUrl;
}

function binaryDocumentQueryOptions(documentId: string) {
  return {
    queryKey: binaryDocumentKeys.document(documentId).queryKey,
    queryFn: () => fetchBinaryDocument(documentId),
    staleTime: BINARY_DOCUMENT_STALE_TIME,
    gcTime: BINARY_DOCUMENT_GC_TIME,
    enabled: !!documentId,
  };
}

export function useBinaryDocumentQuery(documentId: Accessor<string>) {
  return useQuery(() => binaryDocumentQueryOptions(documentId()));
}

function _invalidateBinaryDocument(documentId: string) {
  return queryClient.invalidateQueries({
    queryKey: binaryDocumentKeys.document(documentId).queryKey,
  });
}
