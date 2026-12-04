import { isPhraseQuote } from '@app/components/view-shell/search-terms';
import {
  isUnfinishedEmailSearchOperator,
  readsAsEmailSearchOperator,
} from '@app/features/email-view/search/email-search-operators';
import {
  isUnfinishedSearchOperator,
  readsAsSearchOperator,
  type SearchOperatorBinding,
  searchOperatorSpans,
  splitOperatorTerms,
} from '@app/features/next-soup/core/search-operators';

const UNIVERSAL_INPUT_CHARACTERS = 34;

/** Keep a promoted draft in composer mode until it is cleared. */
export function shouldUseUniversalInput(text: string, active = false): boolean {
  const query = text.trim();
  if (!query) return false;
  return active || query.length >= UNIVERSAL_INPUT_CHARACTERS;
}

/**
 * Command K's and phone Search's rule, whose fields read search operators:
 * they say how to search, not what, so neither whole ones nor ones still being
 * typed count toward the length that promotes a search, and a search narrowed
 * by several of them stays a search. That holds for an operator the rest of
 * the search leaves as words too (`from:` beside `type:doc`).
 */
export function shouldUseUniversalInputForSearch(
  text: string,
  active = false,
  bindings: readonly SearchOperatorBinding[] = []
): boolean {
  if (!text.trim()) return false;
  if (active) return true;
  let rest = '';
  let at = 0;
  for (const { start, end } of searchOperatorSpans(text, bindings)) {
    rest += text.slice(at, start);
    at = end;
  }
  rest += text.slice(at);
  // Whitespace stays as typed, so text without operators counts as before.
  const words = tokensAndSpaces(rest)
    .filter((part) => {
      if (/^\s*$/.test(part)) return true;
      const term = splitOperatorTerms(part)[0] ?? part;
      return (
        !isUnfinishedSearchOperator(term) &&
        !readsAsSearchOperator(part) &&
        !isUnfinishedEmailSearchOperator(part) &&
        !readsAsEmailSearchOperator(part)
      );
    })
    .join('');
  return shouldUseUniversalInput(words);
}

/**
 * `text` as its tokens and the whitespace between them, as typed: a quoted
 * phrase stays in its token (`subject:"launch plan"`), as the search reads it.
 */
function tokensAndSpaces(text: string): string[] {
  const parts: string[] = [];
  let current = '';
  let inQuotes = false;
  let spacing = false;
  for (const char of text) {
    const space = !inQuotes && /\s/.test(char);
    if (current && space !== spacing) {
      parts.push(current);
      current = '';
    }
    if (isPhraseQuote(char)) inQuotes = !inQuotes;
    spacing = space;
    current += char;
  }
  if (current) parts.push(current);
  return parts;
}
