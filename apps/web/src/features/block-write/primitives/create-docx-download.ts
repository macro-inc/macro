import { thrownResultErrorHasCode } from '@core/util/result';
import { downloadFile } from '@filesystem/download';
import { Telemetry } from '@macro-inc/observability';
import {
  DOCX_MIME,
  downloadOfficeExport,
} from '@queries/storage/office-runtime';
import { createSignal } from 'solid-js';
import type { DocxEditor } from './create-docx-editor';

/**
 * Why a download failed, as the person is told: the export answered that the
 * document has neither its parts nor its original, that it is still
 * processing, or something else went wrong.
 */
export type DocxDownloadFailure = 'unavailable' | 'processing' | 'failed';

function downloadFailure(error: unknown): DocxDownloadFailure {
  if (thrownResultErrorHasCode(error, 'NOT_FOUND')) return 'unavailable';
  if (thrownResultErrorHasCode(error, 'CONFLICT')) return 'processing';
  Telemetry.error(error, { surface: 'docx-download' });
  return 'failed';
}

/**
 * Saving a Word document as a `.docx` from the file menu or toolbar.
 * Waits for any queued local edits to finish flushing, then downloads the
 * server's full-parity `.docx` export through `GET /documents/{id}/export`.
 */
export function createDocxDownload(options: {
  documentId: string;
  fileName: () => string;
  onFailure: (failure: DocxDownloadFailure) => void;
}) {
  const [editor, setEditor] = createSignal<DocxEditor>();

  const save = (
    bytes: Uint8Array,
    fileName: string = options.fileName(),
    mimeType: string = DOCX_MIME
  ) =>
    downloadFile(
      new Blob([bytes.slice().buffer], { type: mimeType }),
      fileName
    );

  const download = async () => {
    const current = editor();
    try {
      if (current) await current.idle();
      const exported = await downloadOfficeExport(
        options.documentId,
        options.fileName(),
        { fileType: 'docx' }
      );
      await save(exported.bytes, exported.filename, exported.mimeType);
    } catch (error) {
      options.onFailure(downloadFailure(error));
    }
  };

  return { setEditor, save, download };
}
