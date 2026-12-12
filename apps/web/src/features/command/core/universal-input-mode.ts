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
import { UNSPACED_SCRIPT } from './unspaced-script';

const UNIVERSAL_INPUT_CHARACTERS = 34;
const JOINING_OR = /^\s+or\s+$/i;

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
 * the search leaves as words too (`from:` beside `type:doc`). One word, such
 * as an address, a link or an id, names what to find however long it is;
 * text in a script written without spaces is still read by its length.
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
    const between = text.slice(at, start);
    // An `OR` joining two operators says how to search, as they do.
    rest += at > 0 && JOINING_OR.test(between) ? ' ' : between;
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
  const query = words.trim();
  if (!/\s/.test(query) && !UNSPACED_SCRIPT.test(query)) return false;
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
