import { storageServiceClient } from '@service-storage/client';
import type { DocumentMetadata } from '@service-storage/generated/schemas';
import type { AccessLevel } from '@service-storage/generated/schemas/accessLevel';
import { queryOptions, useQueries, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { unwrap } from 'solid-js/store';
import { queryClient } from '../client';
import { entityKeys } from './keys';

const STALE_TIME = 60 * 1000;
const GC_TIME = 10 * 60 * 1000;

export async function fetchDocumentMetadata(
  documentId: string
): Promise<DocumentMetadata> {
  const result = await storageServiceClient.getDocumentMetadata({ documentId });
  if (result.isErr()) {
    throw new Error('Failed to fetch document metadata');
  }
  return result.value.documentMetadata;
}

async function fetchDocumentAccessLevel(
  documentId: string
): Promise<AccessLevel> {
  const result = await storageServiceClient.getDocumentMetadata({ documentId });
  if (result.isErr()) {
    throw new Error('Failed to fetch document access level');
  }
  return result.value.userAccessLevel;
}

export function documentMetadataQueryOptions(documentId: string) {
  return queryOptions({
    queryKey: entityKeys.documentMetadata(documentId).queryKey,
    queryFn: () => fetchDocumentMetadata(documentId),
    staleTime: STALE_TIME,
    gcTime: GC_TIME,
    enabled: !!documentId,
  });
}

export function useDocumentMetadataQuery(documentId: Accessor<string>) {
  return useQuery(() => documentMetadataQueryOptions(documentId()));
}

/**
 * Keeps metadata a load already read, so the view it mounts next shows it
 * without asking again.
 */
export function seedDocumentMetadata(metadata: DocumentMetadata) {
  queryClient.setQueryData(
    documentMetadataQueryOptions(metadata.documentId).queryKey,
    metadata
  );
}

function loadedDocumentMetadataQueryOptions(loaded: DocumentMetadata) {
  return queryOptions({
    ...documentMetadataQueryOptions(loaded.documentId),
    initialData: loaded,
  });
}

/**
 * Metadata a load already read, kept current: while no fresher copy is
 * cached it is shown without asking again, and it is read again when a write
 * marks it stale. A folder move this client makes is written in directly.
 */
export function useLiveDocumentMetadata(
  loaded: Accessor<DocumentMetadata>
): Accessor<DocumentMetadata> {
  const query = useQuery(() =>
    loadedDocumentMetadataQueryOptions(unwrap(loaded()))
  );
  return () => query.data ?? loaded();
}

/**
 * Writes a folder move this client made into the moved documents' cached
 * metadata. A read the move's invalidation started is dropped: a queued move
 * settles before it commits, so that read can still see the old folder. A
 * first read, with nothing cached to write into, keeps running.
 */
export async function recordDocumentFolderMove(
  documentIds: readonly string[],
  folder: { id: string | null; name: string }
) {
  await Promise.all(
    documentIds.map(async (documentId) => {
      const { queryKey } = documentMetadataQueryOptions(documentId);
      if (queryClient.getQueryData(queryKey) === undefined) return;
      await queryClient.cancelQueries({ queryKey, exact: true });
      queryClient.setQueryData(
        queryKey,
        (cached) =>
          cached && {
            ...cached,
            projectId: folder.id,
            projectName: folder.id === null ? null : folder.name,
          }
      );
    })
  );
}

/** Shared options keep single-document and collection access checks on the same cache key. */
export function documentAccessLevelQueryOptions(documentId: string) {
  return {
    queryKey: entityKeys.documentAccessLevel(documentId).queryKey,
    queryFn: () => fetchDocumentAccessLevel(documentId),
    staleTime: STALE_TIME,
    gcTime: GC_TIME,
    enabled: !!documentId,
  };
}

function documentAccessLevelEntryQueryOptions(documentId: string) {
  return {
    ...documentAccessLevelQueryOptions(documentId),
    select: (accessLevel: AccessLevel) => ({ documentId, accessLevel }),
  };
}

/** Loads the current user's access level for a document. */
export function useDocumentAccessLevelQuery(documentId: Accessor<string>) {
  return useQuery(() => documentAccessLevelQueryOptions(documentId()));
}

/** One shared query per unique document, even when a board renders several occurrences. */
export function useDocumentAccessLevelsQuery(
  documentIds: Accessor<readonly string[]>
) {
  return useQueries(() => {
    const uniqueDocumentIds = [...new Set(documentIds())];

    return {
      queries: uniqueDocumentIds.map((documentId) =>
        documentAccessLevelEntryQueryOptions(documentId)
      ),
    };
  });
}
