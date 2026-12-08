import PdfJsWorker from '@block-pdf/PdfViewer/pdfjs-worker?worker';
import type { Span } from '@macro-inc/observability';
import { loadDocumentFile } from '@queries/storage/binary-document';
import type { AccessLevel } from '@service-storage/generated/schemas/accessLevel';
import type { DocumentMetadata } from '@service-storage/generated/schemas/documentMetadata';
import type { GetDocumentResponseDataViewLocation } from '@service-storage/generated/schemas/getDocumentResponseDataViewLocation';
import type { PDFDocumentProxy } from 'pdfjs-dist/types/src/display/api';

export type PdfDocumentData = {
  documentMetadata: DocumentMetadata;
  userAccessLevel: AccessLevel;
  documentProxy: PDFDocumentProxy;
  viewLocation?: GetDocumentResponseDataViewLocation;
};

/** Loads pdf.js and starts its worker, once for the page. */
export async function preparePdfJs() {
  const pdfjs = await import('pdfjs-dist');
  if (!pdfjs.GlobalWorkerOptions.workerPort) {
    pdfjs.GlobalWorkerOptions.workerPort = new PdfJsWorker();
  }
  return pdfjs;
}

export async function loadPdfDocument(
  documentId: string,
  span?: Span
): Promise<PdfDocumentData> {
  const [{ getDocument }, file] = await Promise.all([
    preparePdfJs(),
    loadDocumentFile(documentId, span),
  ]);
  const parse = async (phase?: Span) => {
    phase?.setAttr('file.size', file.blob.size);
    const task = getDocument({
      data: new Uint8Array(await file.blob.arrayBuffer()),
      isEvalSupported: false,
    });
    const documentProxy = await task.promise;
    phase?.setAttr('pdf.pages', documentProxy.numPages);
    return documentProxy;
  };

  return {
    documentMetadata: file.documentMetadata,
    userAccessLevel: file.userAccessLevel,
    documentProxy: await (span ? span.span('pdf.parse', parse) : parse()),
    viewLocation: file.viewLocation,
  };
}
