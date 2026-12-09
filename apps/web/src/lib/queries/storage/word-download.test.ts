import { err, ok } from 'neverthrow';
import { describe, expect, it, vi } from 'vitest';
import {
  isWordDownloadUnavailable,
  WORD_UPLOAD_RETENTION_MS,
  wordDownloadUnavailableQueryOptions,
} from './word-download';

describe('isWordDownloadUnavailable', () => {
  it('is unavailable when storage has neither parts nor the original', async () => {
    const exportDocument = vi.fn(async () =>
      err([{ code: 'NOT_FOUND', message: 'Resource not found' }])
    );

    expect(await isWordDownloadUnavailable('doc', exportDocument)).toBe(true);
    expect(exportDocument).toHaveBeenCalledWith({ documentId: 'doc' });
  });

  it('has something to download when the export is served', async () => {
    const exportDocument = vi.fn(async () =>
      ok({ presigned_url: 'https://bucket/export.docx' })
    );

    expect(await isWordDownloadUnavailable('doc', exportDocument)).toBe(false);
  });

  it('gives no answer while processing or when the request fails', async () => {
    const processing = [{ code: 'CONFLICT', message: 'Resource conflict' }];
    const failed = [{ code: 'SERVER_ERROR', message: 'Internal server error' }];

    await expect(
      isWordDownloadUnavailable('doc', async () => err(processing))
    ).rejects.toBe(processing);
    await expect(
      isWordDownloadUnavailable('doc', async () => err(failed))
    ).rejects.toBe(failed);
  });
});

describe('wordDownloadUnavailableQueryOptions', () => {
  const uploadedAgo = (ms: number) => new Date(Date.now() - ms).toISOString();

  it('asks about a Word document uploaded more than a day ago', () => {
    const options = wordDownloadUnavailableQueryOptions(
      'doc',
      uploadedAgo(WORD_UPLOAD_RETENTION_MS + 60_000)
    );
    expect(options.enabled).toBe(true);
  });

  it('never asks about a newer upload, whose export it would build', () => {
    const options = wordDownloadUnavailableQueryOptions(
      'doc',
      uploadedAgo(WORD_UPLOAD_RETENTION_MS - 60_000)
    );
    expect(options.enabled).toBe(false);
  });

  it('never asks without a document or an upload time', () => {
    expect(
      wordDownloadUnavailableQueryOptions(
        '',
        uploadedAgo(2 * WORD_UPLOAD_RETENTION_MS)
      ).enabled
    ).toBe(false);
    expect(wordDownloadUnavailableQueryOptions('doc', null).enabled).toBe(
      false
    );
  });
});
