import type { DownloadSource } from '@core/util/createFileDownload';
import { catchToResult, thrownResultErrorHasCode } from '@core/util/result';
import { sleep } from '@core/util/sleep';
import { downloadExportedDocument } from '@service-storage/util/downloadExportedDocument';
import { formatDocumentName } from '@service-storage/util/filename';
import { ResultAsync } from 'neverthrow';
import { getFileDocumentBlob, loadFileDocumentData } from './file-document';

const DOCX_MIME =
  'application/vnd.openxmlformats-officedocument.wordprocessingml.document';
const PPTX_MIME =
  'application/vnd.openxmlformats-officedocument.presentationml.presentation';
const XLSX_MIME =
  'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
const XLSM_MIME = 'application/vnd.ms-excel.sheet.macroEnabled.12';

// Storage answers 409 while a newly uploaded Office document's parts are still
// being extracted; the editor waits as long for its first open.
const EXPORT_PROCESSING_WAIT_MS = 30_000;
const EXPORT_PROCESSING_RETRY_MS = 1_000;

async function downloadExportedOfficeDocument(
  documentId: string,
  signal: AbortSignal
) {
  const deadline = Date.now() + EXPORT_PROCESSING_WAIT_MS;
  for (;;) {
    const bytes = await ResultAsync.fromPromise(
      downloadExportedDocument({ documentId }),
      (error) => error
    );
    if (bytes.isOk()) return bytes.value;
    const processing = thrownResultErrorHasCode(bytes.error, 'CONFLICT');
    if (!processing || Date.now() >= deadline) throw bytes.error;
    await sleep(EXPORT_PROCESSING_RETRY_MS);
    signal.throwIfAborted();
  }
}

/**
 * An uploaded document's latest stored file under its own name and
 * extension, fetched without opening its viewer.
 */
export function storedDocumentDownloadSource(
  documentId: string
): DownloadSource {
  return {
    id: documentId,
    name: 'download',
    load: (options) =>
      catchToResult(async () => {
        const { documentMetadata } = await loadFileDocumentData(
          documentId,
          options
        );
        options.signal.throwIfAborted();
        return {
          blob: await getFileDocumentBlob(
            {
              documentId,
              documentVersionId: documentMetadata.documentVersionId,
            },
            options
          ),
          name: formatDocumentName(
            documentMetadata.documentName || 'download',
            documentMetadata.fileType,
            { caseInsensitiveSuffix: true }
          ),
        };
      }),
  };
}

/**
 * A Word document as document storage rebuilds it from its stored parts,
 * named like the Word editor's own download.
 */
export function exportedDocxDownloadSource(
  documentId: string,
  documentName: string
): DownloadSource {
  return {
    id: documentId,
    name: formatDocumentName(documentName || 'Document', 'docx', {
      caseInsensitiveSuffix: true,
    }),
    load: ({ signal }) =>
      catchToResult(async () => {
        const bytes = await downloadExportedOfficeDocument(documentId, signal);
        return { blob: new Blob([bytes.slice().buffer], { type: DOCX_MIME }) };
      }),
  };
}

/**
 * A PowerPoint presentation (`.pptx`) as document storage exports it from the
 * live sync room (or original upload), named like the Slides editor's download.
 */
export function exportedPptxDownloadSource(
  documentId: string,
  documentName: string
): DownloadSource {
  return {
    id: documentId,
    name: formatDocumentName(documentName || 'Presentation', 'pptx', {
      caseInsensitiveSuffix: true,
    }),
    load: ({ signal }) =>
      catchToResult(async () => {
        const bytes = await downloadExportedOfficeDocument(documentId, signal);
        return { blob: new Blob([bytes.slice().buffer], { type: PPTX_MIME }) };
      }),
  };
}

/**
 * An Excel workbook (`.xlsx` or `.xlsm`) as document storage exports it from
 * the live sync room (or original upload), named under its own extension.
 */
export function exportedSpreadsheetDownloadSource(
  documentId: string,
  documentName: string,
  fileType: 'xlsx' | 'xlsm'
): DownloadSource {
  const mime = fileType === 'xlsm' ? XLSM_MIME : XLSX_MIME;
  return {
    id: documentId,
    name: formatDocumentName(documentName || 'Spreadsheet', fileType, {
      caseInsensitiveSuffix: true,
    }),
    load: ({ signal }) =>
      catchToResult(async () => {
        const bytes = await downloadExportedOfficeDocument(documentId, signal);
        return { blob: new Blob([bytes.slice().buffer], { type: mime }) };
      }),
  };
}
