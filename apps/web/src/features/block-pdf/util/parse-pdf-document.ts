import { LoadErrors } from '@core/block';
import { fireAndForget } from '@core/util/fireAndForget';
import type { Span } from '@macro-inc/observability';
import { ok } from 'neverthrow';
import type { PDFDocumentProxy } from 'pdfjs-dist/types/src/display/api';

/**
 * Opens a PDF's bytes. pdf.js rejects bytes it can't read as a PDF (a damaged
 * file, or another format named .pdf): that is an answer for the view to show,
 * not an exception for the app.
 */
export async function parsePdfDocument(
  open: () => {
    promise: Promise<PDFDocumentProxy>;
    destroy: () => Promise<void>;
  },
  span?: Span
) {
  const task = open();
  try {
    const documentProxy = await task.promise;
    span?.setAttr('pdf.pages', documentProxy.numPages);
    return ok(documentProxy);
  } catch (error) {
    span?.setAttr(
      'pdf.parse_error',
      error instanceof Error ? error.name : 'unknown'
    );
    // The shared worker keeps a failed document's bytes until its task ends.
    fireAndForget(task.destroy(), 'pdf-parse');
    return LoadErrors.UNREADABLE;
  }
}
