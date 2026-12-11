import { anyAbortSignal, untilAborted } from '@core/util/abort-signal';
import type { DownloadSource } from '@core/util/createFileDownload';
import { catchToResult } from '@core/util/result';
import { storedDocumentDownloadSource } from '@queries/storage/document-download';
import { formatDocumentName } from '@service-storage/util/filename';
import { exportPdf } from '../websocket/export';

// The export job never answers when its websocket job is lost.
const EXPORT_TIMEOUT_MS = 60_000;

/**
 * A PDF as its viewer's Download saves it, fetched without opening the viewer:
 * document processing bakes in the saved markup and comments. Falls back to
 * the stored file, as the viewer does, when that export fails.
 */
export function exportedPdfDownloadSource(
  documentId: string,
  documentName: string
): DownloadSource {
  const name = formatDocumentName(documentName || 'Document', 'pdf', {
    caseInsensitiveSuffix: true,
  });
  const stored = storedDocumentDownloadSource(documentId);
  return {
    id: documentId,
    name,
    load: async (options) => {
      const exported = await catchToResult(() =>
        untilAborted(
          exportPdf({ documentId, fileName: name }),
          anyAbortSignal([
            options.signal,
            AbortSignal.timeout(EXPORT_TIMEOUT_MS),
          ])
        )
      );
      if (exported.isOk() || options.signal.aborted)
        return exported.map((blob) => ({ blob }));
      console.error('Unable to export PDF modifications', exported.error);
      return (await stored.load(options)).map(({ blob }) => ({ blob, name }));
    },
  };
}
