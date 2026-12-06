import type { DocumentMetadata } from '@service-storage/generated/schemas';
import { ok } from 'neverthrow';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { queryClient } from '../client';
import {
  documentMetadataQueryOptions,
  recordDocumentFolderMove,
} from './document-metadata';

const mocks = vi.hoisted(() => ({ getDocumentMetadata: vi.fn() }));
vi.mock('@service-storage/client', () => ({
  storageServiceClient: { getDocumentMetadata: mocks.getDocumentMetadata },
}));
vi.mock('../client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false } },
    }),
  };
});

const metadata = (projectId: string | null): DocumentMetadata => ({
  documentId: 'doc-1',
  documentName: 'Plan',
  documentVersionId: 1,
  owner: 'macro|me',
  projectId,
  projectName: projectId && 'Old folder',
});
const { queryKey } = documentMetadataQueryOptions('doc-1');
const cached = () => queryClient.getQueryData(queryKey);

afterEach(() => {
  queryClient.clear();
  mocks.getDocumentMetadata.mockReset();
});

describe('recordDocumentFolderMove', () => {
  it('keeps the move when a read started before it commits answers later', async () => {
    queryClient.setQueryData(queryKey, metadata('old'));
    let answer!: () => void;
    mocks.getDocumentMetadata.mockReturnValue(
      new Promise((resolve) => {
        answer = () => resolve(ok({ documentMetadata: metadata('old') }));
      })
    );
    // As the move's invalidation reads it again.
    const read = queryClient.prefetchQuery({
      ...documentMetadataQueryOptions('doc-1'),
      staleTime: 0,
    });

    await recordDocumentFolderMove(['doc-1'], { id: 'new', name: 'New' });
    answer();
    await read;

    expect(mocks.getDocumentMetadata).toHaveBeenCalledOnce();
    expect(cached()).toMatchObject({ projectId: 'new', projectName: 'New' });
  });

  it('records a move to My Drive as no folder', async () => {
    queryClient.setQueryData(queryKey, metadata('old'));

    await recordDocumentFolderMove(['doc-1'], { id: null, name: 'My Drive' });

    expect(cached()).toMatchObject({ projectId: null, projectName: null });
  });

  it('leaves a first read running when nothing is cached yet', async () => {
    let answer!: () => void;
    mocks.getDocumentMetadata.mockReturnValue(
      new Promise((resolve) => {
        answer = () => resolve(ok({ documentMetadata: metadata('new') }));
      })
    );
    const read = queryClient.prefetchQuery(
      documentMetadataQueryOptions('doc-1')
    );

    await recordDocumentFolderMove(['doc-1'], { id: 'new', name: 'New' });
    answer();
    await read;

    expect(cached()).toMatchObject({ projectId: 'new' });
  });
});
