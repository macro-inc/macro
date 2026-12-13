import { ThrownResultError } from '@core/util/result';
import { queryClient } from '@queries/client';
import { documentMetadataQueryOptions } from '@queries/storage/document-metadata';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  file: vi.fn(),
  markdown: vi.fn(),
  location: vi.fn(),
  invalidateLocation: vi.fn(),
  openOffice: vi.fn(),
}));
vi.mock('@core/block', () => ({
  defineBlock: (value: unknown) => value,
  LoadErrors: {
    INVALID: 'invalid',
    FAILED: 'failed',
    UNAUTHORIZED: 'unauthorized',
    MISSING: 'missing',
    PENDING: 'pending',
  },
}));
vi.mock('@queries/storage/documentLoad/sync-document-context', () => ({
  fetchFileDocumentOpenContext: state.file,
  fetchSyncDocumentOpenContext: state.markdown,
}));
vi.mock('@queries/storage/document-location', () => ({
  fetchCurrentDocumentLocation: state.location,
  invalidateDocumentLocation: state.invalidateLocation,
}));
vi.mock('@queries/storage/office-runtime', () => ({
  openOfficeDocument: state.openOffice,
}));
vi.mock('./DocxBlock', () => ({ default: () => null }));

const context = {
  syncService: true,
  documentMetadata: { documentId: 'doc', fileType: 'docx' },
  userAccessLevel: 'edit',
  fromCache: false,
  token: 'token',
};

describe('write block loading', () => {
  beforeEach(() => {
    state.file.mockReset();
    state.markdown.mockReset();
    state.location.mockReset();
    state.invalidateLocation.mockReset();
    state.openOffice.mockReset();
    state.location.mockResolvedValue(
      ok({ type: 'presignedUrl', content: { state: 'ready' } })
    );
    state.invalidateLocation.mockResolvedValue(undefined);
    state.openOffice.mockResolvedValue({
      outcome: 'upgraded',
      format: 'word',
      extension: 'docx',
      contentLocation: 'sync_service',
    });
  });
  afterEach(() => queryClient.clear());

  it('opens an uploaded DOCX through the file open context and lazily upgrades via office_runtime', async () => {
    state.file.mockResolvedValue(ok(context));
    const { definition } = await import('./definition');
    const loaded = await definition.load(
      { type: 'sync-service', id: 'doc' },
      'navigate'
    );
    expect(loaded.isOk() && loaded.value).toEqual(context);
    expect(state.file).toHaveBeenCalledWith('doc');
    expect(state.markdown).not.toHaveBeenCalled();
    expect(state.openOffice).toHaveBeenCalledWith('doc');
    expect(state.invalidateLocation).toHaveBeenCalledWith({
      documentId: 'doc',
    });
  });

  it('skips office open when location is already syncServiceContent/ready', async () => {
    state.file.mockResolvedValue(ok(context));
    state.location.mockResolvedValue(
      ok({ type: 'syncServiceContent', content: { state: 'ready' } })
    );
    const { definition } = await import('./definition');
    const loaded = await definition.load(
      { type: 'sync-service', id: 'doc' },
      'navigate'
    );
    expect(loaded.isOk() && loaded.value).toEqual(context);
    expect(state.openOffice).not.toHaveBeenCalled();
  });

  it('passes load errors through', async () => {
    state.file.mockResolvedValue(err([{ code: 'UNAUTHORIZED' }]));
    const { definition } = await import('./definition');
    const loaded = await definition.load(
      { type: 'sync-service', id: 'doc' },
      'navigate'
    );
    expect(loaded.isErr() && loaded.error).toEqual([{ code: 'UNAUTHORIZED' }]);
  });

  it('shows a file nothing can read as failed instead of opening the editor', async () => {
    state.file.mockResolvedValue(ok(context));
    state.location.mockResolvedValue(
      ok({
        type: 'presignedUrl',
        content: { state: 'failed', failure: 'password_protected' },
      })
    );
    const { definition } = await import('./definition');
    const loaded = await definition.load(
      { type: 'sync-service', id: 'doc' },
      'navigate'
    );
    expect(loaded).toBe('failed');
    expect(state.openOffice).not.toHaveBeenCalled();
    expect(
      queryClient.getQueryData(documentMetadataQueryOptions('doc').queryKey)
    ).toEqual(context.documentMetadata);
  });

  it('maps office_runtime open failures to load errors', async () => {
    state.file.mockResolvedValue(ok(context));
    const { definition } = await import('./definition');
    for (const [error, expected] of [
      [[{ code: 'CONFLICT', message: 'processing' }], 'pending'],
      [[{ code: 'NOT_FOUND', message: 'missing' }], 'missing'],
      [[{ code: 'FORBIDDEN', message: 'denied' }], 'unauthorized'],
      [[{ code: 'HTTP_ERROR', message: 'HTTP 422 failed' }], 'failed'],
    ] as const) {
      state.openOffice.mockRejectedValueOnce(new ThrownResultError([...error]));
      const loaded = await definition.load(
        { type: 'sync-service', id: 'doc' },
        'navigate'
      );
      expect(loaded).toBe(expected);
    }
  });

  it('still opens a file whose location is unavailable', async () => {
    state.file.mockResolvedValue(ok(context));
    state.location.mockResolvedValue(err([{ code: 'SERVER_ERROR' }]));
    const { definition } = await import('./definition');
    const loaded = await definition.load(
      { type: 'sync-service', id: 'doc' },
      'navigate'
    );
    expect(loaded.isOk() && loaded.value).toEqual(context);
    expect(state.openOffice).not.toHaveBeenCalled();
  });

  it('reports access errors before a failed file', async () => {
    state.file.mockResolvedValue(err([{ code: 'UNAUTHORIZED' }]));
    state.location.mockResolvedValue(
      ok({
        type: 'presignedUrl',
        content: { state: 'failed', failure: 'damaged' },
      })
    );
    const { definition } = await import('./definition');
    const loaded = await definition.load(
      { type: 'sync-service', id: 'doc' },
      'navigate'
    );
    expect(loaded.isErr() && loaded.error).toEqual([{ code: 'UNAUTHORIZED' }]);
  });
});
