import { LoadErrors } from '@core/block';
import type { Span } from '@macro-inc/observability';
import { ok } from 'neverthrow';
import type { PDFDocumentProxy } from 'pdfjs-dist/types/src/display/api';

/**
 * Opens a PDF's bytes. pdf.js rejects bytes it can't read as a PDF (a damaged
 * file, or another format named .pdf): that is an answer for the view to show,
 * not an exception for the app.
 */
export async function parsePdfDocument(
  open: () => { promise: Promise<PDFDocumentProxy> },
  span?: Span
) {
  try {
    return ok(await open().promise);
  } catch (error) {
    span?.setAttr(
      'pdf.parse_error',
      error instanceof Error ? error.name : 'unknown'
    );
    return LoadErrors.UNREADABLE;
  }
}
