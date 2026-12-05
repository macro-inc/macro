import { cleanup, fireEvent, render } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { type Accessor, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

type DownloadPhase = 'idle' | 'loading' | 'ready' | 'saving' | 'error';

const mocks = vi.hoisted(() => ({
  metadata: {
    fileType: 'docx',
    documentName: 'Signed agreement',
    createdAt: undefined as string | undefined,
  },
  waitForReady: vi.fn(),
  start: vi.fn(),
  source: undefined as Accessor<unknown> | undefined,
  phase: undefined as Accessor<DownloadPhase> | undefined,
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
      phase: () => mocks.phase?.() ?? 'idle',
    };
  },
}));
vi.mock('./FileDownload', () => ({
  FileDownloadButton: (props: { download: { start: () => void } }) => (
    <button onClick={() => props.download.start()}>Download</button>
  ),
}));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: {
    span: (_name: string, run: (span: { setAttr: () => void }) => unknown) =>
      run({ setAttr: () => {} }),
    error: vi.fn(),
  },
}));

import { wordDownloadKeys } from '@queries/storage/keys';
import { PreviewPendingPanel } from './PreviewPendingPanel';

// The panel asks whether a Word document has anything left to download; these
// documents carry no upload time, so it never asks.
function renderPanel(onRetry: () => void) {
  const client = new QueryClient();
  return render(() => (
    <QueryClientProvider client={client}>
      <PreviewPendingPanel documentId="doc-1" onRetry={onRetry} />
    </QueryClientProvider>
  ));
}

const pending = { type: 'presignedUrl', content: { state: 'pending' } };
const ready = { type: 'presignedUrl', content: { state: 'ready' } };

function renderPanel(onRetry: () => void, client = new QueryClient()) {
  return render(() => (
    <QueryClientProvider client={client}>
      <PreviewPendingPanel documentId="doc-1" onRetry={onRetry} />
    </QueryClientProvider>
  ));
}

beforeEach(() => {
  vi.useFakeTimers();
  mocks.metadata = {
    fileType: 'docx',
    documentName: 'Signed agreement',
    createdAt: undefined,
  };
  mocks.phase = undefined;
  mocks.waitForReady.mockResolvedValue(pending);
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  vi.useRealTimers();
});

it('offers a Word document’s original file while its preview is pending, and retries the preview', () => {
  const retry = vi.fn();
  const view = renderPanel(retry);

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
  mocks.metadata = {
    fileType: 'pdf',
    documentName: 'Scan',
    createdAt: undefined,
  };
  const retry = vi.fn();
  const view = renderPanel(retry);

  expect(view.queryByRole('button', { name: 'Download' })).toBeNull();
  fireEvent.click(view.getByRole('button', { name: 'Try again' }));
  expect(retry).toHaveBeenCalledOnce();
});

it('offers no download or retry for an older Word document storage has nothing left for', () => {
  mocks.metadata.createdAt = new Date(
    Date.now() - 2 * 24 * 60 * 60 * 1000
  ).toISOString();
  const client = new QueryClient();
  client.setQueryData(wordDownloadKeys.unavailable('doc-1').queryKey, true);
  const view = renderPanel(vi.fn(), client);

  expect(view.queryAllByRole('button')).toHaveLength(0);
});

it('shows the preview once a later check finds it ready', async () => {
  mocks.waitForReady
    .mockResolvedValueOnce(pending)
    .mockResolvedValueOnce(ready);
  const retry = vi.fn();
  renderPanel(retry);

  await vi.advanceTimersByTimeAsync(2_000);
  expect(mocks.waitForReady).toHaveBeenCalledOnce();
  expect(retry).not.toHaveBeenCalled();

  await vi.advanceTimersByTimeAsync(4_000);
  expect(mocks.waitForReady).toHaveBeenCalledTimes(2);
  expect(mocks.waitForReady).toHaveBeenLastCalledWith({
    documentId: 'doc-1',
    timeoutMs: 0,
  });
  expect(retry).toHaveBeenCalledOnce();

  // The reload checks the file itself; the rounds wait for it.
  await vi.advanceTimersByTimeAsync(14_000);
  expect(mocks.waitForReady).toHaveBeenCalledTimes(2);
});

it('does not take a location that is ready but not a stored file as ready', async () => {
  mocks.waitForReady.mockResolvedValue({
    type: 'syncServiceContent',
    content: { state: 'ready' },
  });
  const retry = vi.fn();
  renderPanel(retry);

  await vi.advanceTimersByTimeAsync(2_000);
  expect(mocks.waitForReady).toHaveBeenCalledOnce();
  expect(retry).not.toHaveBeenCalled();
});

it('stops checking once the panel closes', async () => {
  mocks.waitForReady.mockResolvedValue(ready);
  const closed = vi.fn();
  renderPanel(closed);
  cleanup();

  await vi.advanceTimersByTimeAsync(130_000);
  expect(mocks.waitForReady).not.toHaveBeenCalled();
  expect(closed).not.toHaveBeenCalled();
});

it('leaves a retry’s own load to check, then checks again if the file is still pending', async () => {
  const retry = vi.fn();
  const view = renderPanel(retry);
  fireEvent.click(view.getByRole('button', { name: 'Try again' }));
  expect(retry).toHaveBeenCalledOnce();

  await vi.advanceTimersByTimeAsync(14_000);
  expect(mocks.waitForReady).not.toHaveBeenCalled();

  mocks.waitForReady.mockResolvedValue(ready);
  await vi.advanceTimersByTimeAsync(10_000);
  expect(mocks.waitForReady).toHaveBeenCalled();
  expect(retry).toHaveBeenCalledTimes(2);
});

it('waits for a download in progress before showing the preview', async () => {
  const [phase, setPhase] = createSignal<DownloadPhase>('loading');
  mocks.phase = phase;
  mocks.waitForReady.mockResolvedValue(ready);
  const retry = vi.fn();
  renderPanel(retry);

  await vi.advanceTimersByTimeAsync(2_000);
  expect(mocks.waitForReady).toHaveBeenCalledOnce();
  expect(retry).not.toHaveBeenCalled();

  setPhase('idle');
  await vi.advanceTimersByTimeAsync(4_000);
  expect(retry).toHaveBeenCalledOnce();
});

it('stops checking after two minutes', async () => {
  const retry = vi.fn();
  renderPanel(retry);

  await vi.advanceTimersByTimeAsync(130_000);
  const checks = mocks.waitForReady.mock.calls.length;
  expect(checks).toBeGreaterThan(5);
  expect(checks).toBeLessThan(20);

  await vi.advanceTimersByTimeAsync(120_000);
  expect(mocks.waitForReady).toHaveBeenCalledTimes(checks);
  expect(retry).not.toHaveBeenCalled();
});
