/** A replaceable slice; everything between slices stays byte-for-byte intact. */
export type TextSegment = { start: number; end: number; text: string };

export const MAX_SEGMENT_CHARACTERS = 2000;
export const MAX_BATCH_CHARACTERS = 12000;
export const MAX_BATCH_SEGMENTS = 64;

// Never send URLs, addresses, numbers, emoji sequences, or line breaks to the model.
// Keeping their offsets also lets replacements remain plain text, not parsed markup.
const PROTECTED_TEXT =
  /https?:\/\/[^\s]+|www\.[^\s]+|[\w.+-]+@[\w.-]+\.[a-z]{2,}|\p{N}+(?:[.,:/-]\p{N}+)*|(?:\p{Extended_Pictographic}|\p{Emoji_Presentation}|\uFE0E|\uFE0F|\u200D|\u20E3)+|[\r\n]+/giu;

export function textSegments(text: string): TextSegment[] {
  const segments: TextSegment[] = [];
  const append = (start: number, end: number) => {
    const value = text.slice(start, end);
    const leading = value.length - value.trimStart().length;
    const trimmed = value.trim();
    if (!/\p{L}/u.test(trimmed)) return;
    let offset = start + leading;
    let remaining = trimmed;
    while (remaining.length > 0) {
      let length = Math.min(remaining.length, MAX_SEGMENT_CHARACTERS);
      if (length < remaining.length) {
        const space = remaining.lastIndexOf(' ', length);
        if (space > 0) length = space;
        // Do not split a UTF-16 surrogate pair at the request boundary.
        const last = remaining.charCodeAt(length - 1);
        if (last >= 0xd800 && last <= 0xdbff) length -= 1;
      }
      const chunk = remaining.slice(0, length).trimEnd();
      if (chunk.length > 0) {
        segments.push({
          start: offset,
          end: offset + chunk.length,
          text: chunk,
        });
      }
      offset += length;
      remaining = remaining.slice(length);
      const whitespace = remaining.length - remaining.trimStart().length;
      offset += whitespace;
      remaining = remaining.trimStart();
    }
  };
  let start = 0;
  for (const match of text.matchAll(PROTECTED_TEXT)) {
    append(start, match.index);
    start = match.index + match[0].length;
  }
  append(start, text.length);
  return segments;
}

export function replaceTextSegments(
  original: string,
  segments: readonly TextSegment[],
  translations: readonly (string | undefined)[]
): string {
  let result = '';
  let offset = 0;
  for (const [index, segment] of segments.entries()) {
    result += original.slice(offset, segment.start);
    result += translations[index] ?? segment.text;
    offset = segment.end;
  }
  return result + original.slice(offset);
}

/** Sequential batches allow a long email to paint as each request completes. */
export function segmentBatches(segments: readonly string[]): string[][] {
  const batches: string[][] = [];
  let batch: string[] = [];
  let characters = 0;
  for (const segment of segments) {
    if (
      batch.length >= MAX_BATCH_SEGMENTS ||
      characters + segment.length > MAX_BATCH_CHARACTERS
    ) {
      batches.push(batch);
      batch = [];
      characters = 0;
    }
    batch.push(segment);
    characters += segment.length;
  }
  if (batch.length > 0) batches.push(batch);
  return batches;
}
