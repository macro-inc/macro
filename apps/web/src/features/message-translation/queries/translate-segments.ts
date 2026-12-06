import { translateSegments as requestTranslation } from '@service-cognition/translation';
import { err, ok } from 'neverthrow';
import { z } from 'zod';
import type { TranslateSegments } from '../core/translation';
import type { TranslationBlock } from '../core/translation-html';

export const MAX_BATCH_CHARACTERS = 12_000;

/** Budget the serialized blocks, including markup, escaping and punctuation. */
export function blockBatches(blocks: readonly string[]): string[][] {
  const batches: string[][] = [];
  let batch: string[] = [];
  for (const block of blocks) {
    if (
      batch.length &&
      JSON.stringify([...batch, block]).length > MAX_BATCH_CHARACTERS
    ) {
      batches.push(batch);
      batch = [];
    }
    batch.push(block);
  }
  if (batch.length) batches.push(batch);
  return batches;
}

/** Native ranges keep tags balanced while a long paragraph is split at spaces. */
export function translationBlocks(
  content: HTMLElement,
  prefix: string
): TranslationBlock[] {
  const units: { node: Node; text: string }[] = [];
  const walker = content.ownerDocument.createTreeWalker(
    content,
    NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT
  );
  while (walker.nextNode()) {
    const node = walker.currentNode;
    if (node instanceof Text && node.length)
      units.push({ node, text: node.data });
    else if (
      node instanceof Element &&
      node.hasAttribute('k') &&
      !node.hasChildNodes()
    )
      units.push({ node, text: '\uFFFC' });
  }
  const plain = units.map((unit) => unit.text).join('');
  const length = plain.length;
  const boundary = (range: Range, offset: number, start: boolean) => {
    let remaining = offset;
    for (const { node, text } of units) {
      if (remaining <= text.length) {
        if (node instanceof Text) {
          if (start) range.setStart(node, remaining);
          else range.setEnd(node, remaining);
        } else if (start) {
          if (remaining) range.setStartAfter(node);
          else range.setStartBefore(node);
        } else if (remaining) range.setEndAfter(node);
        else range.setEndBefore(node);
        return;
      }
      remaining -= text.length;
    }
  };
  const blocks: TranslationBlock[] = [];
  let start = 0;
  do {
    const key = `${prefix}${String(blocks.length).padStart(6, '0')}`;
    const slice = (end: number) => {
      const range = content.ownerDocument.createRange();
      range.selectNodeContents(content);
      if (start > 0) boundary(range, start, true);
      if (end < length) boundary(range, end, false);
      const paragraph = content.ownerDocument.createElement('p');
      paragraph.setAttribute('k', key);
      paragraph.append(range.cloneContents());
      // A link split across blocks needs a separate wire key for each copy.
      for (const element of paragraph.querySelectorAll('[k]')) {
        element.setAttribute(
          'k',
          `${element.getAttribute('k')}${String(blocks.length).padStart(6, '0')}`
        );
      }
      return paragraph.outerHTML;
    };
    let end = length;
    if (JSON.stringify([slice(end)]).length > MAX_BATCH_CHARACTERS) {
      let low = start;
      let high = length;
      while (low < high) {
        const middle = Math.ceil((low + high) / 2);
        if (JSON.stringify([slice(middle)]).length <= MAX_BATCH_CHARACTERS)
          low = middle;
        else high = middle - 1;
      }
      end = low;
      const space = plain.lastIndexOf(' ', end - 1);
      if (space >= start) end = space + 1;
      if (/[\uD800-\uDBFF]/u.test(plain[end - 1])) end -= 1;
      if (end <= start)
        throw new Error('Translation block exceeds character budget');
    }
    blocks.push({ key, html: slice(end) });
    start = end;
  } while (start < length);
  return blocks;
}

const TranslationResponse = z.array(z.string().nullable());
export const translateSegments: TranslateSegments = async (
  message,
  blocks,
  language,
  signal
) => {
  const result = await requestTranslation(
    { message, blocks, targetLanguage: language },
    { signal }
  );
  if (result.isErr()) return err({ kind: 'request' });
  const parsed = TranslationResponse.safeParse(result.value);
  if (!parsed.success || parsed.data.length !== blocks.length)
    return err({ kind: 'invalid-response' });
  return ok(parsed.data);
};
