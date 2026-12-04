import { isPhraseQuote } from '@app/components/view-shell/search-terms';
import {
  isUnfinishedEmailSearchOperator,
  readsAsEmailSearchOperator,
} from '@app/features/email-view/search/email-search-operators';
import {
  isUnfinishedSearchOperator,
  readsAsSearchOperator,
  splitOperatorTerms,
  splitSearchTerms,
} from '@app/features/next-soup/core/search-operators';
import { foldName } from '@core/util/name-match-score';
import { channelNameQuery } from './channel-name-query';

type CommandRow = { kind: string; searchText: string };

/** Whether the text holds a search operator, whole or still being typed: it
 * says how to search, so it asks for the search, not for a row. */
function asksForSearch(query: string) {
  return splitOperatorTerms(query).some(
    (term) =>
      readsAsSearchOperator(term) ||
      isUnfinishedSearchOperator(term) ||
      readsAsEmailSearchOperator(term) ||
      isUnfinishedEmailSearchOperator(term)
  );
}

/** Whether every typed word appears in the names a row is known by. A row the
 * cache matched only letter by letter, scattered through a long title, does
 * not: such a match finds nearly any short query. */
function holdsEveryWord(row: CommandRow, query: string) {
  const text = foldName(row.searchText);
  const words = splitSearchTerms(commasAsSpaces(foldName(query)));
  return words.length > 0 && words.every((word) => text.includes(word));
}

/** Commas separate words, as spaces do, except inside a quoted phrase. */
function commasAsSpaces(query: string) {
  let quoted = false;
  let text = '';
  for (const char of query) {
    if (isPhraseQuote(char)) quoted = !quoted;
    text += char === ',' && !quoted ? ' ' : char;
  }
  return text;
}

/**
 * Prefer the first match when it matches well, leaving full search selected
 * otherwise: when only fallbacks follow, when the first row holds the typed
 * words only letter by letter, and whenever the text uses search operators.
 */
export function defaultCommandResultIndex(items: readonly CommandRow[]) {
  const search = items[0];
  const first = items[1];
  if (search?.kind !== 'search' || !first || first.kind === 'ask-ai') return 0;

  const query = search.searchText;
  if (asksForSearch(query)) return 0;
  if (!holdsEveryWord(first, channelNameQuery(query) ?? query)) return 0;
  return 1;
}
