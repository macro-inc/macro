import type { BlockAlias, BlockName } from '@core/block';
import { ResultAsync } from 'neverthrow';

async function loadPdfViewer() {
  const [{ preparePdfJs }] = await Promise.all([
    import('@app/features/drive-view/queries/pdf-document'),
    import('@app/features/drive-view/views/PdfDetail'),
  ]);
  await preparePdfJs();
}

/**
 * Loads a file viewer's code before its split opens, for an open that first
 * waits on the network: the PDF viewer's chunk, pdf.js and its worker, which
 * otherwise load only once the split has mounted. The image viewer ships with
 * the detail view itself. Never rejects: the viewer's own load reports a chunk
 * that fails to load.
 */
export async function preloadFileViewer(
  blockName: BlockName | BlockAlias
): Promise<void> {
  if (blockName !== 'pdf') return;
  await ResultAsync.fromPromise(loadPdfViewer(), (error) => error);
}
