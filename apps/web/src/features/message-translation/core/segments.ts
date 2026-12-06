import type { TranslationPiece } from './translation';

// Keep aligned with the server budget documented in this feature's AGENTS.md.
export const MAX_BATCH_CHARACTERS = 12_000;

/** Adjacent runs in a paragraph share context without sharing their DOM ownership. */
export type SegmentRun = {
  text: string;
  block: number;
  protected?: boolean;
};

type Placeholder = {
  value: string;
  boundary?: { run: number | undefined };
};

type PlannedPiece = {
  piece: TranslationPiece;
  tokens: Placeholder[];
  requestIndex?: number;
};

const TOKEN = /⟦(0|[1-9]\d*)⟧/gu;
const PROTECTED_TEXT =
  /⟦[^⟦⟧]*⟧|[⟦⟧]|https?:\/\/[^\s]+|www\.[^\s]+|[\p{L}\p{M}\p{N}_.+-]+@[\p{L}\p{M}\p{N}.-]+\.[\p{L}\p{M}]{2,}|\p{N}+(?:[.,:/-]\p{N}+)*|(?:\p{Extended_Pictographic}|\p{Emoji_Presentation}|\uFE0E|\uFE0F|\u200D|\u20E3)+|[\r\n]+/giu;

const token = (index: number) => `⟦${index}⟧`;

export function pieceCharacters(piece: TranslationPiece): number {
  return piece.text.length;
}

/** Reject invented, missing, repeated, or malformed placeholders before applying text. */
export function validTranslation(
  piece: TranslationPiece,
  translated: string
): boolean {
  if (
    piece.placeholders.length > 0 &&
    (!translated.startsWith(token(0)) ||
      !translated.endsWith(token(piece.placeholders.length - 1)))
  ) {
    return false;
  }
  const originalSlots = piece.text.split(/⟦(?:0|[1-9]\d*)⟧/u);
  const translatedSlots = translated.split(/⟦(?:0|[1-9]\d*)⟧/u);
  if (
    originalSlots.some(
      (slot, index) => !slot.trim() && translatedSlots[index]?.trim()
    )
  ) {
    return false;
  }
  let expected = 0;
  for (const match of translated.matchAll(TOKEN)) {
    // Keeping token order preserves inline element ownership, not just values.
    if (Number(match[1]) !== expected) return false;
    expected += 1;
  }
  const translatedText = translated.replace(TOKEN, '');
  return (
    expected === piece.placeholders.length &&
    !/[⟦⟧]/u.test(translatedText) &&
    (!/\p{L}/u.test(piece.text.replace(TOKEN, '')) ||
      /\p{L}/u.test(translatedText))
  );
}

/** Cut long paragraphs at the last space, without splitting tokens or surrogate pairs. */
function paragraphChunks(text: string): string[] {
  const chunks: string[] = [];
  while (text.length > 1500) {
    let cut = text.lastIndexOf(' ', 1500);
    if (cut < 1) cut = 1500;
    const open = text.lastIndexOf('⟦', cut - 1);
    const close = text.lastIndexOf('⟧', cut - 1);
    if (open > close) cut = open;
    if (cut < 1) break;
    const last = text.charCodeAt(cut - 1);
    if (last >= 0xd800 && last <= 0xdbff) cut -= 1;
    chunks.push(text.slice(0, cut));
    text = text.slice(cut);
  }
  if (text) chunks.push(text);
  return chunks;
}

/**
 * Tokens retain both protected originals and text-node boundaries. The model can
 * translate whole paragraphs, while each returned span still belongs to its
 * original text node. Model text is never parsed as markup.
 */
export function planTranslation(runs: readonly SegmentRun[]) {
  const plans: PlannedPiece[] = [];
  const pieces: TranslationPiece[] = [];
  let first = 0;
  while (first < runs.length) {
    let end = first + 1;
    while (end < runs.length && runs[end].block === runs[first].block) end += 1;
    const globalTokens: Placeholder[] = [];
    const protect = (value: Placeholder) => {
      const index = globalTokens.push(value) - 1;
      return token(index);
    };
    let paragraph = '';
    for (let index = first; index < end; index += 1) {
      const run = runs[index];
      paragraph += protect({
        value: '',
        boundary: { run: run.protected ? undefined : index },
      });
      paragraph += run.protected
        ? protect({ value: run.text })
        : run.text.replace(PROTECTED_TEXT, (value) => protect({ value }));
    }

    let activeRun: number | undefined;
    for (const chunk of paragraphChunks(paragraph)) {
      const tokens: Placeholder[] = [
        { value: '', boundary: { run: activeRun } },
      ];
      const start =
        token(0) +
        chunk.replace(TOKEN, (_whole, index: string) => {
          const value = globalTokens[Number(index)];
          if (value.boundary) activeRun = value.boundary.run;
          return token(tokens.push(value) - 1);
        });
      const closing = token(
        tokens.push({ value: '', boundary: { run: undefined } }) - 1
      );
      const text = start + closing;
      const piece = { text, placeholders: tokens.map(({ value }) => value) };
      const hasProse = /\p{L}/u.test(text.replace(TOKEN, ''));
      const requestIndex =
        hasProse && JSON.stringify([piece]).length <= MAX_BATCH_CHARACTERS
          ? pieces.push(piece) - 1
          : undefined;
      plans.push({ piece, tokens, requestIndex });
    }
    first = end;
  }

  return {
    pieces,
    render(translations: readonly (string | undefined)[]): string[] {
      const rendered = runs.map(() => '');
      for (const plan of plans) {
        const translated =
          plan.requestIndex === undefined
            ? undefined
            : translations[plan.requestIndex];
        const text =
          translated !== undefined && validTranslation(plan.piece, translated)
            ? translated
            : plan.piece.text;
        let run: number | undefined;
        let offset = 0;
        for (const match of text.matchAll(TOKEN)) {
          if (run !== undefined)
            rendered[run] += text.slice(offset, match.index);
          const placeholder = plan.tokens[Number(match[1])];
          if (placeholder.boundary) run = placeholder.boundary.run;
          else if (run !== undefined) rendered[run] += placeholder.value;
          offset = match.index + match[0].length;
        }
        if (run !== undefined) rendered[run] += text.slice(offset);
      }
      return rendered;
    },
  };
}

/** Sequential requests let a long email paint as each bounded batch completes. */
export function segmentBatches(
  pieces: readonly TranslationPiece[]
): TranslationPiece[][] {
  const batches: TranslationPiece[][] = [];
  let batch: TranslationPiece[] = [];
  let characters = 2; // Array brackets.
  for (const piece of pieces) {
    const size = JSON.stringify(piece).length;
    if (batch.length && characters + size + 1 > MAX_BATCH_CHARACTERS) {
      batches.push(batch);
      batch = [];
      characters = 2;
    }
    characters += size + (batch.length ? 1 : 0);
    batch.push(piece);
  }
  if (batch.length) batches.push(batch);
  return batches;
}
