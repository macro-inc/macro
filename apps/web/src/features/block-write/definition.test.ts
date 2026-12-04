import { queryClient } from '@queries/client';
import { documentMetadataQueryOptions } from '@queries/storage/document-metadata';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  file: vi.fn(),
  markdown: vi.fn(),
  location: vi.fn(),
}));
vi.mock('@core/block', () => ({
  defineBlock: (value: unknown) => value,
  LoadErrors: { INVALID: 'invalid', FAILED: 'failed' },
}));
vi.mock('@queries/storage/documentLoad/sync-document-context', () => ({
  fetchFileDocumentOpenContext: state.file,
  fetchSyncDocumentOpenContext: state.markdown,
}));
vi.mock('@queries/storage/document-location', () => ({
  fetchCurrentDocumentLocation: state.location,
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
    state.location.mockResolvedValue(
      ok({ type: 'presignedUrl', content: { state: 'ready' } })
    );
  });
  afterEach(() => queryClient.clear());

  // An uploaded DOCX is a stored file, never sync-service content, so the
  // Markdown open context rejects it with INVALID ("Unable to load").
  it('opens an uploaded DOCX through the file open context, not the Markdown one', async () => {
    state.file.mockResolvedValue(ok(context));
    const { definition } = await import('./definition');
    const loaded = await definition.load(
      { type: 'sync-service', id: 'doc' },
      'navigate'
    );
    expect(loaded.isOk() && loaded.value).toEqual(context);
    expect(state.file).toHaveBeenCalledWith('doc');
    expect(state.markdown).not.toHaveBeenCalled();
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
    expect(
      queryClient.getQueryData(documentMetadataQueryOptions('doc').queryKey)
    ).toEqual(context.documentMetadata);
  });

  it('still opens a file whose preview is pending or whose location is unavailable', async () => {
    state.file.mockResolvedValue(ok(context));
    const { definition } = await import('./definition');
    for (const location of [
      ok({ type: 'presignedUrl', content: { state: 'pending' } }),
      ok({ type: 'presignedUrl', content: { state: 'failed' } }),
      err([{ code: 'SERVER_ERROR' }]),
    ]) {
      state.location.mockResolvedValue(location);
      const loaded = await definition.load(
        { type: 'sync-service', id: 'doc' },
        'navigate'
      );
      expect(loaded.isOk() && loaded.value).toEqual(context);
    }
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
