import { cleanup, fireEvent, render } from '@solidjs/testing-library';
import type { Accessor } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  metadata: { fileType: 'docx', documentName: 'Signed agreement' },
  waitForReady: vi.fn(),
  start: vi.fn(),
  source: undefined as Accessor<unknown> | undefined,
}));
vi.mock('@queries/storage/document-metadata', () => ({
  useDocumentMetadataQuery: () => ({
    isPending: false,
    data: mocks.metadata,
  }),
}));
vi.mock('@queries/storage/document-location', () => ({
  waitForDocumentPresignedUrlReady: mocks.waitForReady,
}));
vi.mock('@queries/storage/document-download', () => ({
  exportedDocxDownloadSource: (id: string, name: string) => ({
    kind: 'exported-docx',
    id,
    name,
  }),
}));
vi.mock('@core/util/createFileDownload', () => ({
  createFileDownload: (source: Accessor<unknown>) => {
    mocks.source = source;
    return {
      start: mocks.start,
      busy: () => false,
      phase: () => 'idle',
    };
  },
}));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: {
    span: (_name: string, run: (span: { setAttr: () => void }) => unknown) =>
      run({ setAttr: () => {} }),
    error: vi.fn(),
  },
}));

import { PreviewPendingPanel } from './PreviewPendingPanel';

const pending = { type: 'presignedUrl', content: { state: 'pending' } };
const ready = { type: 'presignedUrl', content: { state: 'ready' } };

beforeEach(() => {
  mocks.metadata = { fileType: 'docx', documentName: 'Signed agreement' };
  mocks.waitForReady.mockReturnValue(new Promise(() => {}));
  mocks.start.mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

it('offers a Word document’s original file while its preview is pending, and retries the preview', () => {
  const retry = vi.fn();
  const view = render(() => (
    <PreviewPendingPanel documentId="doc-1" onRetry={retry} />
  ));

  expect(view.getByText('The preview isn’t ready yet')).toBeTruthy();
  fireEvent.click(view.getByRole('button', { name: 'Download' }));
  expect(mocks.start).toHaveBeenCalledOnce();
  expect(mocks.source?.()).toEqual({
    kind: 'exported-docx',
    id: 'doc-1',
    name: 'Signed agreement',
  });

  fireEvent.click(view.getByRole('button', { name: 'Try again' }));
  expect(retry).toHaveBeenCalledOnce();
});

it('offers only Try again for a file without a stored original', () => {
  mocks.metadata = { fileType: 'pdf', documentName: 'Scan' };
  const retry = vi.fn();
  const view = render(() => (
    <PreviewPendingPanel documentId="doc-1" onRetry={retry} />
  ));

  expect(view.queryByRole('button', { name: 'Download' })).toBeNull();
  fireEvent.click(view.getByRole('button', { name: 'Try again' }));
  expect(retry).toHaveBeenCalledOnce();
});

it('shows the preview as soon as it becomes ready while the panel is open', async () => {
  mocks.waitForReady.mockResolvedValue(ready);
  const retry = vi.fn();
  render(() => <PreviewPendingPanel documentId="doc-1" onRetry={retry} />);

  await vi.waitFor(() => expect(retry).toHaveBeenCalledOnce());
  expect(mocks.waitForReady).toHaveBeenCalledWith(
    expect.objectContaining({ documentId: 'doc-1' })
  );
});

it('leaves a preview that is still pending, or a closed panel, alone', async () => {
  mocks.waitForReady.mockResolvedValueOnce(pending);
  const stillPending = vi.fn();
  render(() => (
    <PreviewPendingPanel documentId="doc-1" onRetry={stillPending} />
  ));
  await vi.waitFor(() => expect(mocks.waitForReady).toHaveBeenCalledOnce());
  cleanup();

  const becameReady = Promise.withResolvers<typeof ready>();
  mocks.waitForReady.mockReturnValueOnce(becameReady.promise);
  const closed = vi.fn();
  render(() => <PreviewPendingPanel documentId="doc-2" onRetry={closed} />);
  cleanup();
  becameReady.resolve(ready);
  await becameReady.promise;
  await Promise.resolve();

  expect(stillPending).not.toHaveBeenCalled();
  expect(closed).not.toHaveBeenCalled();
});
