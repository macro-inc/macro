import { fireAndForget } from '@core/util/fireAndForget';
import type { ContractsFetchError } from '@service-storage/contracts';
import { err, ok, okAsync, type Result, ResultAsync } from 'neverthrow';
import { match } from 'ts-pattern';
import type { z } from 'zod';
import type {
  ContractsError,
  DocumentError,
  PdfDocument,
} from '../context/contracts-context';
import type { ExecutedPdfInput } from './executed-pdf';
import type { OpenedPdf } from './pdf-document';

/**
 * What the two adapters over the contracts service share: reading its
 * answers and refusals, and the opened-PDF cache. `server-contracts.ts` is
 * the sender's workspace, `server-signing.ts` a signing link.
 */

/** What an adapter needs to open and draw PDFs. */
export type PdfTools = {
  openPdf(bytes: ArrayBuffer): Promise<OpenedPdf>;
  /** Draw a packet's pages and certificate into one PDF. */
  buildExecutedPdf(input: ExecutedPdfInput): Promise<Blob>;
};

/** What a request to the contracts service came to. */
export type Fetched<T> = Result<T, ContractsFetchError[]>;

/** The service's refusal, when it explained the failure. */
export function refusalOf(errors: ContractsFetchError[]) {
  return errors.find((error) => error.refusal)?.refusal ?? undefined;
}

/**
 * A failed request in the feature's words. A network failure, a server
 * fault, and a code this version does not know are all `storage_failed`.
 */
export function toContractsError(
  errors: ContractsFetchError[]
): ContractsError {
  const refusal = refusalOf(errors);
  if (!refusal) return { kind: 'storage_failed' };

  return (
    match(refusal.code)
      .returnType<ContractsError>()
      .with(
        'not_draft',
        'not_in_flight',
        'cannot_send',
        'cannot_merge',
        'no_database',
        'not_your_turn',
        'disclosure_required',
        'signature_field_lost',
        'signature_missing',
        'signature_too_large',
        'fields_misplaced',
        'unknown_recipient',
        'not_found',
        'rate_limited',
        'invalid',
        (kind) => ({ kind })
      )
      .with('fields_incomplete', () => ({
        kind: 'fields_incomplete',
        fieldIds: refusal.fieldIds ?? [],
      }))
      // A link that opens nothing is, to its holder, a packet that is not there.
      .with('link_unavailable', () => ({ kind: 'not_found' }))
      // These two are about a file, which no packet change sends.
      .with('not_pdf', 'too_large', 'internal', () => ({
        kind: 'storage_failed',
      }))
      .exhaustive(() => ({ kind: 'storage_failed' }))
  );
}

/** A failed document request in the feature's words. */
export function toDocumentError(errors: ContractsFetchError[]): DocumentError {
  const refusal = refusalOf(errors);
  if (!refusal) return { kind: 'storage_failed' };

  return match(refusal.code)
    .returnType<DocumentError>()
    .with('not_pdf', 'too_large', (kind) => ({ kind }))
    .with('not_found', 'link_unavailable', () => ({ kind: 'missing' }))
    .with(
      'not_draft',
      'not_in_flight',
      'cannot_send',
      'cannot_merge',
      'no_database',
      'not_your_turn',
      'disclosure_required',
      'signature_field_lost',
      'signature_missing',
      'signature_too_large',
      'fields_misplaced',
      'fields_incomplete',
      'unknown_recipient',
      'rate_limited',
      'invalid',
      'internal',
      () => ({ kind: 'storage_failed' })
    )
    .exhaustive(() => ({ kind: 'storage_failed' }));
}

/** Read a response body as the shape it should have. */
export function readAs<T>(schema: z.ZodType<T>, body: unknown): Fetched<T> {
  const read = schema.safeParse(body);
  if (read.success) return ok(read.data);
  return err([
    {
      code: 'INVALID_JSON',
      message:
        'The contracts service answered in a shape this version cannot read',
      refusal: null,
    },
  ]);
}

/** Opened PDFs an adapter keeps at once; each holds its pages in memory. */
const MAX_OPEN_PDFS = 8;

/** A document that could not be opened again when a view next used it. */
class DocumentGone extends Error {
  constructor(readonly reason: DocumentError) {
    super(reason.kind);
  }
}

/**
 * Opened PDFs by document id. A document's bytes never change, so each is
 * fetched and opened once and then shared. At most `MAX_OPEN_PDFS` stay
 * open: opening one more closes the one used longest ago, which frees its
 * pages. A view keeps its handle through that; its next use opens the
 * document again. A failed open is forgotten so it can be retried.
 */
export function createPdfCache(
  fetchPdf: (documentId: string) => ResultAsync<Blob, ContractsFetchError[]>,
  openPdf: PdfTools['openPdf']
) {
  /** Open documents, the one used longest ago first. */
  const open = new Map<string, ResultAsync<OpenedPdf, DocumentError>>();
  const unreadable = (): DocumentError => ({ kind: 'unreadable' });

  const load = (documentId: string) =>
    fetchPdf(documentId)
      .mapErr(toDocumentError)
      .andThen((pdf) => ResultAsync.fromPromise(pdf.arrayBuffer(), unreadable))
      .andThen((bytes) => ResultAsync.fromPromise(openPdf(bytes), unreadable));

  /** Close a document once it has finished opening. */
  const close = (opening: ResultAsync<OpenedPdf, DocumentError>) =>
    fireAndForget(
      opening.map((pdf) => pdf.release()),
      'contracts.pdf-close'
    );

  /** Keep a document as the one used last, closing what no longer fits. */
  function remember(
    documentId: string,
    opening: ResultAsync<OpenedPdf, DocumentError>
  ) {
    open.delete(documentId);
    open.set(documentId, opening);
    for (const [oldestId, oldest] of open) {
      if (open.size <= MAX_OPEN_PDFS) break;
      open.delete(oldestId);
      close(oldest);
    }
  }

  /** The open document, opened now if it is not. */
  function use(documentId: string): ResultAsync<OpenedPdf, DocumentError> {
    const opening = open.get(documentId) ?? load(documentId);
    remember(documentId, opening);
    return opening.mapErr((error) => {
      if (open.get(documentId) === opening) open.delete(documentId);
      return error;
    });
  }

  /**
   * The document as a view holds it. Each use goes through the cache, so
   * the handle works whether or not the document is open right now.
   */
  function handle(documentId: string, pageCount: number): PdfDocument {
    async function opened(): Promise<OpenedPdf> {
      const pdf = await use(documentId);
      if (pdf.isErr()) throw new DocumentGone(pdf.error);
      return pdf.value;
    }
    return {
      pageCount,
      pageAspectRatio: async (page) => (await opened()).pageAspectRatio(page),
      renderPage: async (page, canvas, cssWidth, wanted) =>
        (await opened()).renderPage(page, canvas, cssWidth, wanted),
      pageText: async (page) => (await opened()).pageText(page),
      pageSize: async (page) => (await opened()).pageSize(page),
      paintPage: async (page, canvas, pixelWidth) =>
        (await opened()).paintPage(page, canvas, pixelWidth),
    };
  }

  return {
    open: (documentId: string): ResultAsync<PdfDocument, DocumentError> =>
      use(documentId).map((pdf) => handle(documentId, pdf.pageCount)),
    /** Keep a PDF that is already open, such as one just uploaded. */
    keep(documentId: string, pdf: OpenedPdf) {
      remember(documentId, okAsync(pdf));
    },
    /** Close a document nothing will show again. */
    forget(documentId: string) {
      const held = open.get(documentId);
      if (!held) return;
      open.delete(documentId);
      close(held);
    },
    /** Close every open document. */
    clear() {
      for (const opening of open.values()) close(opening);
      open.clear();
    },
  };
}
