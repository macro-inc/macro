import { describe, expect, it } from 'vitest';
import { looksLikePdf } from './pdf-bytes';

const bytes = (text: string) => new TextEncoder().encode(text).buffer;

describe('looksLikePdf', () => {
  it('takes a header at the start, and one a few bytes in', () => {
    expect(looksLikePdf(bytes('%PDF-1.7\n'))).toBe(true);
    expect(looksLikePdf(bytes(`ï»¿\n%PDF-1.4`))).toBe(true);
    expect(looksLikePdf(bytes(`${' '.repeat(1000)}%PDF-1.4`))).toBe(true);
  });

  it('refuses a header past the first kilobyte, and a file without one', () => {
    expect(looksLikePdf(bytes(`${' '.repeat(1024)}%PDF-1.4`))).toBe(false);
    expect(looksLikePdf(bytes('PK\u0003\u0004 word/document.xml'))).toBe(false);
    expect(looksLikePdf(bytes(''))).toBe(false);
  });
});
