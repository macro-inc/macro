import { ThrownResultError } from '@core/util/result';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  downloadFile: vi.fn(async (_blob: Blob, _name: string) => ({ saved: true })),
  downloadOfficeExport: vi.fn(async () => ({
    bytes: new Uint8Array([9, 8]),
    filename: 'Plan.docx',
    mimeType:
      'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  })),
}));
vi.mock('@filesystem/download', () => ({ downloadFile: mocks.downloadFile }));
vi.mock('@queries/storage/office-runtime', () => ({
  DOCX_MIME:
    'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  downloadOfficeExport: mocks.downloadOfficeExport,
}));

import { createDocxDownload } from './create-docx-download';
import type { DocxEditor } from './create-docx-editor';

const savedBlob = () =>
  mocks.downloadFile.mock.calls.at(-1)?.[0] as unknown as Blob;

const setup = () =>
  createRoot(() =>
    createDocxDownload({
      documentId: 'doc-1',
      fileName: () => 'Plan.docx',
      onFailure: vi.fn(),
    })
  );

afterEach(() => {
  vi.clearAllMocks();
});

describe('createDocxDownload', () => {
  it('waits for queued editor edits before downloading via office_runtime export', async () => {
    const order: string[] = [];
    mocks.downloadOfficeExport.mockImplementationOnce(async () => {
      order.push('export');
      return {
        bytes: new Uint8Array([1, 2]),
        filename: 'Plan.docx',
        mimeType:
          'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
      };
    });
    const editor = {
      idle: async () => {
        order.push('idle');
      },
    } as unknown as DocxEditor;
    const download = setup();
    download.setEditor(editor);

    await download.download();

    expect(order).toEqual(['idle', 'export']);
    expect(mocks.downloadOfficeExport).toHaveBeenCalledWith(
      'doc-1',
      'Plan.docx',
      { fileType: 'docx' }
    );
    expect(savedBlob().size).toBe(2);
    expect(savedBlob().type).toBe(
      'application/vnd.openxmlformats-officedocument.wordprocessingml.document'
    );
    expect(mocks.downloadFile.mock.calls.at(-1)?.[1]).toBe('Plan.docx');
  });

  it('downloads via office_runtime export even before the editor mounts', async () => {
    const download = setup();

    await download.download();

    expect(mocks.downloadOfficeExport).toHaveBeenCalledWith(
      'doc-1',
      'Plan.docx',
      { fileType: 'docx' }
    );
    expect(savedBlob().size).toBe(2);
  });

  it('reports a failed export as a failed download instead of rejecting', async () => {
    const onFailure = vi.fn();
    mocks.downloadOfficeExport.mockRejectedValueOnce(
      new Error('export failed')
    );
    const download = createRoot(() =>
      createDocxDownload({
        documentId: 'doc-1',
        fileName: () => 'Plan.docx',
        onFailure,
      })
    );

    await download.download();

    expect(onFailure).toHaveBeenCalledWith('failed');
  });

  it.each([
    ['NOT_FOUND', 'unavailable'],
    ['CONFLICT', 'processing'],
  ])('reports an export answering %s as %s', async (code, failure) => {
    const onFailure = vi.fn();
    mocks.downloadOfficeExport.mockRejectedValueOnce(
      new ThrownResultError([{ code, message: code }])
    );
    const download = createRoot(() =>
      createDocxDownload({
        documentId: 'doc-1',
        fileName: () => 'Plan.docx',
        onFailure,
      })
    );

    await download.download();

    expect(onFailure).toHaveBeenCalledWith(failure);
  });
});
