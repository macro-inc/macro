import { Blob } from 'node:buffer';
import { platformFetch } from '@core/util/platformFetch';
import { getPresignedUrl } from '@service-storage/util/presignedUrl';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { uploadedWorkbookQuery } from './uploaded-workbook';

vi.mock('@core/util/platformFetch', () => ({ platformFetch: vi.fn() }));
vi.mock('@service-storage/util/presignedUrl', () => ({
  getPresignedUrl: vi.fn(async () => 'https://storage.example/workbook'),
}));
const query = (fileType = 'csv', version = 1) =>
  uploadedWorkbookQuery({ id: 'document', version, fileType });
beforeEach(() => {
  vi.clearAllMocks();
  vi.stubGlobal('Blob', Blob);
});
afterEach(() => vi.unstubAllGlobals());

describe('uploaded CSV retrieval', () => {
  it('uses immutable document versions and opens CSV text as safe typed cells', async () => {
    const signal = new AbortController().signal;
    vi.mocked(platformFetch).mockResolvedValueOnce(
      new Response('ID,Amount\r\n00123,12.5')
    );
    const result = await query('CSV').queryFn({ signal });
    expect(getPresignedUrl).toHaveBeenCalledWith({
      documentId: 'document',
      versionId: 1,
    });
    expect(result.sheets[0].cells.A2.value).toBe("'00123");
    expect(result.sheets[0].cells.B2.value).toBe('12.5');
    expect(query('csv', 1).queryKey).not.toEqual(query('csv', 2).queryKey);
  });

  it.each(['xlsx', 'xlsm', 'XLSX', 'XLSM'])(
    'rejects non-CSV %s uploads (Excel opens live in block-spreadsheet)',
    async (fileType) => {
      await expect(
        query(fileType).queryFn({ signal: new AbortController().signal })
      ).rejects.toThrow(/only csv/i);
      expect(getPresignedUrl).not.toHaveBeenCalled();
      expect(platformFetch).not.toHaveBeenCalled();
    }
  );

  it('rejects declared oversize csv before buffering the response', async () => {
    const cancel = vi.fn();
    const stream = new ReadableStream({ cancel });
    vi.mocked(platformFetch).mockResolvedValueOnce(
      new Response(stream, {
        headers: { 'Content-Length': String(20 * 1024 * 1024 + 1) },
      })
    );
    await expect(
      query('csv').queryFn({ signal: new AbortController().signal })
    ).rejects.toThrow(/limit/);
    expect(cancel).toHaveBeenCalledOnce();
  });

  it('cancels a chunked oversized response, even when Content-Length is absent', async () => {
    const cancel = vi.fn();
    const stream = new ReadableStream({
      start(controller) {
        controller.enqueue(new Uint8Array(15_000_000));
        controller.enqueue(new Uint8Array(15_000_000));
      },
      cancel,
    });
    vi.mocked(platformFetch).mockResolvedValueOnce(new Response(stream));
    await expect(
      query('csv').queryFn({ signal: new AbortController().signal })
    ).rejects.toThrow(/limit/);
    expect(cancel).toHaveBeenCalledOnce();
  });

  it('does not download an already cancelled request', async () => {
    const controller = new AbortController();
    controller.abort();
    await expect(
      query('csv').queryFn({ signal: controller.signal })
    ).rejects.toThrow();
    expect(platformFetch).not.toHaveBeenCalled();
  });

  it('reports missing files without creating a document', async () => {
    vi.mocked(platformFetch).mockResolvedValueOnce(
      new Response('', { status: 404 })
    );
    await expect(
      query('csv').queryFn({ signal: new AbortController().signal })
    ).rejects.toThrow(/not found/i);
  });
});
