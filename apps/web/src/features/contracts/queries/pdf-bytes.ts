const PDF_MAGIC = '%PDF-';
/** How far into a file its PDF header may sit, as the server allows. */
const HEADER_WINDOW_BYTES = 1024;

/**
 * Whether bytes are a PDF: the `%PDF-` header within the first kilobyte.
 * Some writers put a few bytes in front of it.
 */
export function looksLikePdf(bytes: ArrayBuffer): boolean {
  const start = new TextDecoder('latin1').decode(
    bytes.slice(0, HEADER_WINDOW_BYTES)
  );
  return start.includes(PDF_MAGIC);
}
