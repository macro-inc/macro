import { PREVIEW_FAILED, PREVIEW_PENDING } from '@core/util/preview-pending';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { queryClient } from '../client';
import {
  discardPrefetchedDocumentFile,
  fetchBinaryDocumentData,
  loadDocumentFile,
  prefetchDocumentFile,
} from './binary-document';

const mocks = vi.hoisted(() => ({
  generation: 'session-1',
  getDocumentMetadata: vi.fn(),
  waitForLocation: vi.fn(),
  fetchBinary: vi.fn(),
}));
vi.mock('@service-storage/client', () => ({
  storageServiceClient: { getDocumentMetadata: mocks.getDocumentMetadata },
}));
vi.mock('./document-location', () => ({
  waitForDocumentPresignedUrlReady: mocks.waitForLocation,
}));
vi.mock('@service-storage/util/fetchBinary', () => ({
  fetchBinary: mocks.fetchBinary,
}));
vi.mock('@graphql-cache/session-generation', () => ({
  cacheSessionGeneration: {
    capture: () => mocks.generation,
    isCurrent: (captured: string) => captured === mocks.generation,
  },
}));
vi.mock('../client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

const bytes = new Blob(['%PDF-1.4']);

beforeEach(() => {
  mocks.generation = 'session-1';
  mocks.getDocumentMetadata.mockResolvedValue(
    ok({
      documentMetadata: { documentId: 'doc', documentVersionId: 7 },
      userAccessLevel: 'view',
    })
  );
  mocks.waitForLocation.mockResolvedValue({
    type: 'presignedUrl',
    content: { state: 'ready' },
    presignedUrl: 'https://files.example.com/doc',
  });
  mocks.fetchBinary.mockResolvedValue(ok(bytes));
});
afterEach(() => {
  queryClient.clear();
  vi.clearAllMocks();
});

it('gives the viewer the prefetched file once, and loads it again for a later open', async () => {
  prefetchDocumentFile('doc');

  const first = await loadDocumentFile('doc');
  expect(first.blob).toBe(bytes);
  expect(first.userAccessLevel).toBe('view');
  expect(mocks.fetchBinary).toHaveBeenCalledOnce();

  await loadDocumentFile('doc');
  expect(mocks.getDocumentMetadata).toHaveBeenCalledTimes(2);
  expect(mocks.fetchBinary).toHaveBeenCalledTimes(2);
});

it('joins a prefetch that is still downloading instead of downloading twice', async () => {
  let finish!: (value: unknown) => void;
  const downloading = new Promise<void>((started) => {
    mocks.fetchBinary.mockImplementationOnce(() => {
      started();
      return new Promise((resolve) => {
        finish = resolve;
      });
    });
  });
  prefetchDocumentFile('doc');
  await downloading;

  const load = loadDocumentFile('doc');
  finish(ok(bytes));

  expect((await load).blob).toBe(bytes);
  expect(mocks.fetchBinary).toHaveBeenCalledOnce();
});

it('loads the file again when the prefetch ran before the session changed', async () => {
  const downloading = new Promise<void>((started) => {
    mocks.fetchBinary.mockImplementationOnce(async () => {
      started();
      return ok(bytes);
    });
  });
  prefetchDocumentFile('doc');
  await downloading;
  mocks.generation = 'session-2';

  await loadDocumentFile('doc');

  expect(mocks.getDocumentMetadata).toHaveBeenCalledTimes(2);
  expect(mocks.fetchBinary).toHaveBeenCalledTimes(2);
});

it('loads the file itself when the prefetch failed', async () => {
  mocks.fetchBinary.mockResolvedValueOnce(
    err([{ code: 'NETWORK_ERROR', message: 'Network error occurred' }])
  );
  prefetchDocumentFile('doc');

  const file = await loadDocumentFile('doc');

  expect(file.blob).toBe(bytes);
  expect(mocks.fetchBinary).toHaveBeenCalledTimes(2);
});

it('loads the file again after a prefetch no viewer took was discarded', async () => {
  prefetchDocumentFile('doc');
  discardPrefetchedDocumentFile('doc');

  await loadDocumentFile('doc');

  expect(mocks.getDocumentMetadata).toHaveBeenCalledTimes(2);
});

it('stops a discarded prefetch before it downloads the file', async () => {
  let locationReady!: () => void;
  const waiting = new Promise<void>((started) => {
    mocks.waitForLocation.mockImplementationOnce(() => {
      started();
      return new Promise((resolve) => {
        locationReady = () =>
          resolve({
            type: 'presignedUrl',
            content: { state: 'ready' },
            presignedUrl: 'https://files.example.com/doc',
          });
      });
    });
  });
  prefetchDocumentFile('doc');
  await waiting;

  discardPrefetchedDocumentFile('doc');
  locationReady();
  await loadDocumentFile('doc');

  expect(mocks.fetchBinary).toHaveBeenCalledOnce();
});

it('reports a file whose content is still pending after the wait as not ready yet', async () => {
  mocks.waitForLocation.mockResolvedValue({
    type: 'presignedUrl',
    content: { state: 'pending' },
    presignedUrl: 'https://files.example.com/doc',
  });

  const result = await fetchBinaryDocumentData('doc');

  expect(result.isErr() && result.error.map(({ code }) => code)).toEqual([
    PREVIEW_PENDING,
  ]);
  expect(mocks.fetchBinary).not.toHaveBeenCalled();
});

it('reports a file whose content can’t be prepared as failed, without fetching it', async () => {
  mocks.waitForLocation.mockResolvedValue({
    type: 'presignedUrl',
    content: { state: 'failed', failure: 'password_protected' },
    presignedUrl: 'https://files.example.com/doc',
  });

  const result = await fetchBinaryDocumentData('doc');

  expect(result.isErr() && result.error.map(({ code }) => code)).toEqual([
    PREVIEW_FAILED,
  ]);
  expect(mocks.fetchBinary).not.toHaveBeenCalled();
});

it('waits on a failed file whose service names no reason, as on a pending one', async () => {
  mocks.waitForLocation.mockResolvedValue({
    type: 'presignedUrl',
    content: { state: 'failed' },
    presignedUrl: 'https://files.example.com/doc',
  });

  const result = await fetchBinaryDocumentData('doc');

  expect(result.isErr() && result.error.map(({ code }) => code)).toEqual([
    PREVIEW_PENDING,
  ]);
});
