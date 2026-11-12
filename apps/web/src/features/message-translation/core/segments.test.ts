import { describe, expect, it } from 'vitest';
import { replaceTextSegments, segmentBatches, textSegments } from './segments';

describe('translation slices', () => {
  it('keeps whitespace, numbers, addresses, URLs, and emoji out of replacements', () => {
    const original =
      '  Bonjour 👨‍👩‍👧‍👦 42\nVisitez https://example.com ou user@example.com  ';
    const slices = textSegments(original);
    expect(slices.map((slice) => slice.text)).toEqual([
      'Bonjour',
      'Visitez',
      'ou',
    ]);
    expect(
      replaceTextSegments(original, slices, ['Hello', 'Visit', 'or'])
    ).toBe(
      '  Hello 👨‍👩‍👧‍👦 42\nVisit https://example.com or user@example.com  '
    );
    expect(replaceTextSegments(original, slices, [])).toBe(original);
  });

  it('keeps unresolved batches in their original language', () => {
    const original = 'Bonjour\nAu revoir';
    expect(
      replaceTextSegments(original, textSegments(original), ['Hello'])
    ).toBe('Hello\nAu revoir');
  });

  it('splits long runs without losing spaces or breaking surrogate pairs', () => {
    const original = `${'é '.repeat(1100)}𐐀${'あ'.repeat(2100)}`;
    const slices = textSegments(original);
    expect(slices.every((slice) => slice.text.length <= 2000)).toBe(true);
    expect(
      replaceTextSegments(
        original,
        slices,
        slices.map((slice) => slice.text)
      )
    ).toBe(original);
    expect(
      slices.every(
        (slice) => !/^[\uDC00-\uDFFF]|[\uD800-\uDBFF]$/.test(slice.text)
      )
    ).toBe(true);
  });

  it('bounds both segment count and characters per batch', () => {
    const batches = segmentBatches(
      Array.from({ length: 70 }, () => 'a'.repeat(1900))
    );
    expect(batches.flat()).toHaveLength(70);
    expect(batches.every((batch) => batch.length <= 64)).toBe(true);
    expect(batches.every((batch) => batch.join('').length <= 12000)).toBe(true);
    expect(
      segmentBatches(Array.from({ length: 65 }, () => 'bonjour')).map(
        (b) => b.length
      )
    ).toEqual([64, 1]);
  });
});
