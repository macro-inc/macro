import { createFileDownload } from '@core/util/createFileDownload';
import { queryReadyGate } from '@queries/gate';
import { exportedDocxDownloadSource } from '@queries/storage/document-download';
import { useDocumentMetadataQuery } from '@queries/storage/document-metadata';
import type { Accessor } from 'solid-js';

/**
 * Downloads a Word document's original file for a view that can't preview
 * it. `wordDocument` is undefined for any other file, which has nothing to
 * download here.
 */
export function createWordDocumentDownload(documentId: Accessor<string>) {
  const metadata = useDocumentMetadataQuery(documentId);
  const wordDocument = () =>
    queryReadyGate(metadata) && metadata.data.fileType === 'docx'
      ? metadata.data
      : undefined;
  const download = createFileDownload(() => {
    const document = wordDocument();
    return document
      ? exportedDocxDownloadSource(documentId(), document.documentName)
      : undefined;
  });
  return { wordDocument, download };
}
