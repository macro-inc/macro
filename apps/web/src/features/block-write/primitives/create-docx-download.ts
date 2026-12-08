import { thrownResultErrorHasCode } from '@core/util/result';
import { downloadFile } from '@filesystem/download';
import { Telemetry } from '@macro-inc/observability';
import { downloadExportedDocument } from '@service-storage/util/downloadExportedDocument';
import { createSignal } from 'solid-js';
import type { DocxEditor } from './create-docx-editor';

const DOCX_MIME =
  'application/vnd.openxmlformats-officedocument.wordprocessingml.document';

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
 * Saving a Word document as a `.docx` from the file menu. The mounted editor
 * saves its live state, unsynced edits included; before it mounts, the server's
 * export is the latest copy.
 */
export function createDocxDownload(options: {
  documentId: string;
  fileName: () => string;
  onFailure: (failure: DocxDownloadFailure) => void;
}) {
  const [editor, setEditor] = createSignal<DocxEditor>();

  const save = (bytes: Uint8Array) =>
    downloadFile(
      new Blob([bytes.slice().buffer], { type: DOCX_MIME }),
      options.fileName()
    );

  const download = async () => {
    const current = editor();
    try {
      if (current) {
        await current.idle();
        await save(await current.save());
      } else {
        await save(
          await downloadExportedDocument({ documentId: options.documentId })
        );
      }
    } catch (error) {
      options.onFailure(downloadFailure(error));
    }
  };

  return { setEditor, save, download };
}
