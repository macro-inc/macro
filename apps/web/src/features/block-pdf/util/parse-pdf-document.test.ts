import type { Span } from '@macro-inc/observability';
import type { PDFDocumentProxy } from 'pdfjs-dist/types/src/display/api';
import { describe, expect, it, vi } from 'vitest';
import { parsePdfDocument } from './parse-pdf-document';

function recordingSpan() {
  const attrs = new Map<string, unknown>();
  const span = {
    setAttr: (key: string, value: unknown) => attrs.set(key, value),
  } as unknown as Span;
  return { span, attrs };
}

describe('parsePdfDocument', () => {
  it('answers UNREADABLE instead of throwing when pdf.js rejects the bytes', async () => {
    class InvalidPDFException extends Error {
      override name = 'InvalidPDFException';
    }
    const { span, attrs } = recordingSpan();
    const destroy = vi.fn(() => Promise.resolve());

    const result = await parsePdfDocument(
      () => ({
        promise: Promise.reject(
          new InvalidPDFException('Invalid PDF structure.')
        ),
        destroy,
      }),
      span
    );

    expect(result.isErr() && result.error.map((error) => error.code)).toEqual([
      'UNREADABLE',
    ]);
    expect(attrs.get('pdf.parse_error')).toBe('InvalidPDFException');
    expect(destroy).toHaveBeenCalledOnce();
  });

  it('returns the document pdf.js opened', async () => {
    const document = { numPages: 1 } as PDFDocumentProxy;

    const destroy = vi.fn(() => Promise.resolve());

    const result = await parsePdfDocument(() => ({
      promise: Promise.resolve(document),
      destroy,
    }));

    expect(result.isOk() && result.value).toBe(document);
    expect(destroy).not.toHaveBeenCalled();
  });
});
