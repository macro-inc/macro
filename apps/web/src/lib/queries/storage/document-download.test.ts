import { ThrownResultError } from '@core/util/result';
import { NOOP_SPAN } from '@macro-inc/observability';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({ downloadExportedDocument: vi.fn() }));
vi.mock('@service-storage/util/downloadExportedDocument', () => ({
  downloadExportedDocument: mocks.downloadExportedDocument,
}));
vi.mock('./file-document', () => ({}));
vi.mock('@service-storage/util/filename', () => ({
  formatDocumentName: (name: string, extension: string) =>
    `${name}.${extension}`,
}));

import { exportedDocxDownloadSource } from './document-download';

const processing = new ThrownResultError([
  { code: 'CONFLICT', message: 'Resource conflict' },
]);
const bytes = new Uint8Array([80, 75, 3, 4]);

function load(signal = new AbortController().signal) {
  return exportedDocxDownloadSource('doc-1', 'Agreement').load({
    signal,
    span: NOOP_SPAN,
    onProgress: () => {},
  });
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.clearAllMocks();
  vi.useRealTimers();
});

it('waits for a Word document whose parts are still being extracted', async () => {
  mocks.downloadExportedDocument
    .mockRejectedValueOnce(processing)
    .mockResolvedValueOnce(bytes);

  const loading = load();
  await vi.advanceTimersByTimeAsync(1_000);
  const result = await loading;

  expect(mocks.downloadExportedDocument).toHaveBeenCalledTimes(2);
  expect(result.isOk() && result.value.blob.size).toBe(bytes.length);
});

it('fails at once for anything but a processing export', async () => {
  mocks.downloadExportedDocument.mockRejectedValue(
    new ThrownResultError([{ code: 'NOT_FOUND', message: 'Not found' }])
  );

  const result = await load();

  expect(result.isErr()).toBe(true);
  expect(mocks.downloadExportedDocument).toHaveBeenCalledOnce();
});

it('stops waiting when the download is cancelled or the wait runs out', async () => {
  mocks.downloadExportedDocument.mockRejectedValue(processing);
  const controller = new AbortController();
  const cancelled = load(controller.signal);
  controller.abort();
  await vi.advanceTimersByTimeAsync(1_000);
  expect((await cancelled).isErr()).toBe(true);
  expect(mocks.downloadExportedDocument).toHaveBeenCalledOnce();

  mocks.downloadExportedDocument.mockClear();
  const outOfTime = load();
  await vi.advanceTimersByTimeAsync(31_000);
  expect((await outOfTime).isErr()).toBe(true);
  expect(mocks.downloadExportedDocument.mock.calls.length).toBeLessThan(33);
});
