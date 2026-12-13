import { failedContentReason } from '@core/util/preview-pending';
import {
  catchToResult,
  type ResultError,
  type ResultType,
  ThrownResultError,
  throwOnErr,
} from '@core/util/result';
import { storageServiceClient } from '@service-storage/client';
import { DocumentContentState } from '@service-storage/generated/schemas/documentContentState';
import { useQuery } from '@tanstack/solid-query';
import { ok, type Result } from 'neverthrow';
import type { Accessor } from 'solid-js';
import { queryClient } from '../client';
import { documentLocationKeys } from './keys';

type DocumentLocationArgs = {
  documentId: string;
  versionId?: number;
};

type GetDocumentLocationResult = Awaited<
  ReturnType<typeof storageServiceClient.getDocumentLocation>
>;

type DocumentLocation = ResultType<GetDocumentLocationResult>['data'];

type WaitForDocumentLocationOptions = {
  target: string;
  fallbackOnRequestError: boolean;
  timeoutMs?: number;
  initialDelayMs?: number;
  maxDelayMs?: number;
  isReady: (location: DocumentLocation) => boolean;
  /** Called before each location request, the first and every retry. */
  onAttempt?: () => void;
};

const DEFAULT_TIMEOUT_MS = 15_000;
const DEFAULT_INITIAL_DELAY_MS = 250;
const DEFAULT_MAX_DELAY_MS = 1_000;

class DocumentLocationNotReadyError extends Error {
  constructor(public readonly location: DocumentLocation) {
    super('Document location is not ready');
    this.name = 'DocumentLocationNotReadyError';
  }
}

/**
 * Whether a document's content can't be prepared from its stored file, such
 * as a password-protected Word document: waiting for it won't change that.
 */
function isDocumentContentFailed(location: DocumentLocation) {
  return failedContentReason(location.content) !== undefined;
}

function retryDelay(
  attempt: number,
  initialDelayMs: number,
  maxDelayMs: number
) {
  return Math.min(initialDelayMs * 2 ** attempt, maxDelayMs);
}

function documentLocationQueryOptions(args: DocumentLocationArgs) {
  return {
    queryKey: documentLocationKeys.location(args.documentId, args.versionId)
      .queryKey,
    queryFn: () => requestDocumentLocation(args),
    staleTime: 5 * 60 * 1000,
    gcTime: 10 * 60 * 1000,
  };
}

async function requestDocumentLocation(
  args: DocumentLocationArgs
): Promise<DocumentLocation> {
  return throwOnErr(async () =>
    storageServiceClient.getDocumentLocation(args)
  ).then((result) => result.data);
}

/** The document's current location, as its last request answered. */
export function useDocumentLocationQuery(documentId: Accessor<string>) {
  return useQuery(() =>
    documentLocationQueryOptions({ documentId: documentId() })
  );
}

/**
 * Keeps a location that won't change for the document's location readers, so
 * a view that shows it reads it without asking again.
 */
function seedSettledLocation(
  args: DocumentLocationArgs,
  location: DocumentLocation
) {
  for (const versionId of new Set([args.versionId, undefined])) {
    queryClient.setQueryData(
      documentLocationKeys.location(args.documentId, versionId).queryKey,
      location
    );
  }
}

/**
 * Fetches the current document location through TanStack Query, deduping with
 * the readiness-wait helpers that share the same cache key.
 */
export async function fetchDocumentLocation(
  args: DocumentLocationArgs
): Promise<Result<DocumentLocation, ResultError<string>[]>> {
  return catchToResult(() =>
    queryClient.fetchQuery(documentLocationQueryOptions(args))
  );
}

/**
 * The document's location as the server answers it now, in one request: a
 * load that decides what to show from it reads past the cached answers, as
 * the readiness waits do, so a pending answer kept from an earlier open never
 * hides content that has failed since.
 */
export async function fetchCurrentDocumentLocation(
  args: DocumentLocationArgs
): Promise<Result<DocumentLocation, ResultError<string>[]>> {
  forgetClientLocation(args);
  return catchToResult(() =>
    queryClient.fetchQuery({
      ...documentLocationQueryOptions(args),
      staleTime: 0,
      retry: false,
    })
  );
}

function forgetClientLocation(args: DocumentLocationArgs) {
  storageServiceClient.getDocumentLocation.invalidate({
    documentId: args.documentId,
  });
  if (args.versionId != null) {
    storageServiceClient.getDocumentLocation.invalidate(args);
  }
}

export function invalidateDocumentLocation(args: DocumentLocationArgs) {
  forgetClientLocation(args);

  return queryClient.invalidateQueries({
    queryKey: documentLocationKeys.location(args.documentId, args.versionId)
      .queryKey,
  });
}

async function waitForDocumentLocation(
  args: DocumentLocationArgs,
  options: WaitForDocumentLocationOptions
): Promise<DocumentLocation> {
  const timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;
  const initialDelayMs = options.initialDelayMs ?? DEFAULT_INITIAL_DELAY_MS;
  const maxDelayMs = options.maxDelayMs ?? DEFAULT_MAX_DELAY_MS;
  const deadline = Date.now() + timeoutMs;
  let lastLocation: DocumentLocation | undefined;

  try {
    return await queryClient.fetchQuery({
      queryKey: documentLocationKeys.wait(
        args.documentId,
        args.versionId,
        options.target,
        timeoutMs
      ).queryKey,
      queryFn: async () => {
        options.onAttempt?.();
        await invalidateDocumentLocation(args);
        const location = await requestDocumentLocation(args);
        lastLocation = location;
        if (isDocumentContentFailed(location)) {
          seedSettledLocation(args, location);
        }

        if (!options.isReady(location)) {
          throw new DocumentLocationNotReadyError(location);
        }

        queryClient.setQueryData(
          documentLocationKeys.location(args.documentId, args.versionId)
            .queryKey,
          location
        );

        return location;
      },
      retry: (_failureCount, error) =>
        error instanceof DocumentLocationNotReadyError &&
        !isDocumentContentFailed(error.location) &&
        Date.now() < deadline,
      retryDelay: (attempt) => retryDelay(attempt, initialDelayMs, maxDelayMs),
      staleTime: 0,
      gcTime: 0,
    });
  } catch (error) {
    if (error instanceof DocumentLocationNotReadyError) {
      return error.location;
    }
    if (options.fallbackOnRequestError && lastLocation) return lastLocation;
    throw error;
  }
}

export function waitForDocumentContentReady(
  args: DocumentLocationArgs & {
    timeoutMs?: number;
    initialDelayMs?: number;
    maxDelayMs?: number;
  }
): Promise<DocumentLocation> {
  const { timeoutMs, initialDelayMs, maxDelayMs, ...locationArgs } = args;
  return waitForDocumentLocation(locationArgs, {
    target: 'content-ready',
    fallbackOnRequestError: true,
    timeoutMs,
    initialDelayMs,
    maxDelayMs,
    isReady: (location) =>
      location.content.state === DocumentContentState.ready,
  });
}

export async function waitForDocumentSyncServiceReady(
  args: DocumentLocationArgs & {
    timeoutMs?: number;
    initialDelayMs?: number;
    maxDelayMs?: number;
  }
): Promise<DocumentLocation> {
  const { timeoutMs, initialDelayMs, maxDelayMs, ...locationArgs } = args;
  const location = await waitForDocumentLocation(locationArgs, {
    target: 'sync-service-ready',
    // This result gates authorization. Do not hide a denial or network
    // failure behind an earlier pending location.
    fallbackOnRequestError: false,
    timeoutMs,
    initialDelayMs,
    maxDelayMs,
    isReady: (location) =>
      location.content.state === DocumentContentState.ready &&
      location.type === 'syncServiceContent',
  });
  if (location.content.state !== DocumentContentState.ready) {
    throw new ThrownResultError([
      {
        code: 'TIMEOUT',
        message: 'Timed out waiting for sync-service document content',
      },
    ]);
  }
  return location;
}

export function waitForDocumentPresignedUrlReady(
  args: DocumentLocationArgs & {
    timeoutMs?: number;
    initialDelayMs?: number;
    maxDelayMs?: number;
    onAttempt?: () => void;
  }
): Promise<DocumentLocation> {
  const { timeoutMs, initialDelayMs, maxDelayMs, onAttempt, ...locationArgs } =
    args;
  return waitForDocumentLocation(locationArgs, {
    target: 'presigned-url-ready',
    fallbackOnRequestError: true,
    timeoutMs,
    initialDelayMs,
    maxDelayMs,
    onAttempt,
    isReady: (location) =>
      location.content.state === DocumentContentState.ready &&
      location.type === 'presignedUrl',
  });
}

function _locationToAppResult(
  location: DocumentLocation
): Result<{ data: DocumentLocation }, ResultError<string>[]> {
  return ok({ data: location });
}

function isDocumentLocationReady(location: DocumentLocation) {
  return location.content.state === DocumentContentState.ready;
}

function _isDocumentLocationResultReady(
  result: Result<{ data: DocumentLocation }, ResultError<string>[]>
) {
  return !result.isErr() && isDocumentLocationReady(result.value.data);
}
