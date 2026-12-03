import { ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  createEmailAttachmentOpener,
  downloadEmailAttachment,
} from './attachment-action-adapter';

const mocks = vi.hoisted(() => ({
  openWithSplit: vi.fn(),
  getDocument: vi.fn(),
  getDownloadUrl: vi.fn(),
  downloadFile: vi.fn(),
  preloadFileViewer: vi.fn(),
  prefetchDocumentFile: vi.fn(),
  discardPrefetchedDocumentFile: vi.fn(),
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit: mocks.openWithSplit }),
}));
vi.mock('@queries/email/integration', () => ({
  getEmailAttachmentDocument: mocks.getDocument,
}));
vi.mock('@app/components/entity-detail/preload-file-viewer', () => ({
  preloadFileViewer: mocks.preloadFileViewer,
}));
vi.mock('@queries/storage/binary-document', () => ({
  prefetchDocumentFile: mocks.prefetchDocumentFile,
  discardPrefetchedDocumentFile: mocks.discardPrefetchedDocumentFile,
}));
vi.mock('@queries/email/attachment', () => ({
  getEmailAttachmentDownloadUrl: mocks.getDownloadUrl,
}));
vi.mock('@filesystem/download', () => ({ downloadFile: mocks.downloadFile }));

beforeEach(() => {
  mocks.getDocument.mockResolvedValue(
    ok({ attachment_id: 'pdf', document_id: 'document' })
  );
  mocks.preloadFileViewer.mockResolvedValue(undefined);
  mocks.openWithSplit.mockReturnValue({ status: 'opened' });
  mocks.getDownloadUrl.mockResolvedValue('https://files.example.com/signed');
  mocks.downloadFile.mockResolvedValue({ saved: true });
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response('BEGIN:VCALENDAR', { status: 200 }))
  );
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

const opener = () => createRoot(() => createEmailAttachmentOpener());

it('saves a calendar file without filing it into Drive', async () => {
  await opener()({
    db_id: 'ics',
    filename: 'Planning.ics',
    mime_type: 'text/calendar',
  });

  expect(mocks.getDocument).not.toHaveBeenCalled();
  expect(mocks.openWithSplit).not.toHaveBeenCalled();
  expect(mocks.getDownloadUrl).toHaveBeenCalledWith('ics');
  expect(mocks.downloadFile).toHaveBeenCalledWith(
    expect.any(Blob),
    'Planning.ics'
  );
});

it('opens a previewable file in its viewer', async () => {
  await opener()({
    db_id: 'pdf',
    filename: 'Agenda.pdf',
    mime_type: 'application/pdf',
  });

  expect(mocks.getDocument).toHaveBeenCalledWith('pdf');
  expect(mocks.openWithSplit).toHaveBeenCalledWith(
    { type: 'pdf', id: 'document' },
    { preferNewSplit: true }
  );
  expect(mocks.downloadFile).not.toHaveBeenCalled();
});

it('loads the viewer while the Drive copy is found and the file before the split opens', async () => {
  let copyFound!: (value: unknown) => void;
  mocks.getDocument.mockReturnValueOnce(
    new Promise((resolve) => {
      copyFound = resolve;
    })
  );

  const opening = opener()({
    db_id: 'pdf',
    filename: 'Agenda.pdf',
    mime_type: 'application/pdf',
  });
  expect(mocks.preloadFileViewer).toHaveBeenCalledWith('pdf');
  expect(mocks.openWithSplit).not.toHaveBeenCalled();

  copyFound(ok({ attachment_id: 'pdf', document_id: 'document' }));
  await opening;

  expect(mocks.prefetchDocumentFile).toHaveBeenCalledWith(
    'document',
    expect.anything()
  );
  expect(mocks.prefetchDocumentFile.mock.invocationCallOrder[0]).toBeLessThan(
    mocks.openWithSplit.mock.invocationCallOrder[0]
  );
  expect(mocks.openWithSplit).toHaveBeenCalledWith(
    { type: 'pdf', id: 'document' },
    { preferNewSplit: true }
  );
});

it('drops the prefetched file when its viewer is already open in a split', async () => {
  mocks.openWithSplit.mockReturnValueOnce({ status: 'reused' });

  await opener()({
    db_id: 'pdf',
    filename: 'Agenda.pdf',
    mime_type: 'application/pdf',
  });

  expect(mocks.discardPrefetchedDocumentFile).toHaveBeenCalledWith('document');
});

it('keeps the prefetched file for a viewer that opens', async () => {
  await opener()({
    db_id: 'pdf',
    filename: 'Agenda.pdf',
    mime_type: 'application/pdf',
  });

  expect(mocks.discardPrefetchedDocumentFile).not.toHaveBeenCalled();
});

it('keeps opening other files from their Drive copy, which previews workbooks', async () => {
  await opener()({
    db_id: 'xlsx',
    filename: 'Budget.xlsx',
    mime_type:
      'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  });

  expect(mocks.getDocument).toHaveBeenCalledWith('xlsx');
  expect(mocks.openWithSplit).toHaveBeenCalledWith(
    { type: 'unknown', id: 'document' },
    { preferNewSplit: true }
  );
  expect(mocks.prefetchDocumentFile).not.toHaveBeenCalled();
  expect(mocks.downloadFile).not.toHaveBeenCalled();
});

it('downloads an attachment under its original name and type', async () => {
  await downloadEmailAttachment({
    db_id: 'pdf',
    filename: 'Agenda.pdf',
    mime_type: 'application/pdf',
  });

  expect(mocks.getDownloadUrl).toHaveBeenCalledWith('pdf');
  expect(fetch).toHaveBeenCalledWith(
    'https://files.example.com/signed',
    expect.anything()
  );
  const [file, name] = mocks.downloadFile.mock.calls[0];
  expect(name).toBe('Agenda.pdf');
  expect(file.type).toBe('application/pdf');
  expect(mocks.getDocument).not.toHaveBeenCalled();
});
