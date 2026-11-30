import { ResultAsync } from 'neverthrow';
import type {
  DocumentError,
  ExecutedPdfRequest,
  PdfDocument,
} from '../context/contracts-context';
import type { ExecutedPdfInput } from './executed-pdf';

/**
 * A packet as one PDF: every document is opened, then the pages and the
 * certificate are drawn in this browser, wherever the packet is stored.
 */
export function drawPacketPdf(
  openDocument: (documentId: string) => ResultAsync<PdfDocument, DocumentError>,
  buildExecutedPdf: (input: ExecutedPdfInput) => Promise<Blob>,
  { packet, sheet, formatDate }: ExecutedPdfRequest
): ResultAsync<Blob, DocumentError> {
  return ResultAsync.combine(
    packet.documents.map((document) =>
      openDocument(document.id).map((pdf) => ({ document, pdf }))
    )
  ).andThen((documents) =>
    ResultAsync.fromPromise(
      buildExecutedPdf({ packet, documents, sheet, formatDate }),
      (): DocumentError => ({ kind: 'unreadable' })
    )
  );
}
