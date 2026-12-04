import { isPhraseQuote } from '@app/components/view-shell/search-terms';
import {
  isUnfinishedEmailSearchOperator,
  readsAsEmailSearchOperator,
} from '@app/features/email-view/search/email-search-operators';
import {
  isUnfinishedSearchOperator,
  readSearchOperators,
  readsAsSearchOperator,
  type SearchOperatorBinding,
  type SearchOperatorType,
  searchBindingsIn,
  searchOperatorIndexes,
  searchOperatorSpans,
  searchOperatorTypeNamed,
  splitOperatorTerms,
  splitSearchTerms,
} from '@app/features/next-soup/core/search-operators';
import { formatLocale, type TranslationKey, t } from '@app/lib/i18n';

/**
 * The phone Search's starters: each writes its operator into the field and
 * opens its suggestions, and shows the operator's value once the text sets
 * one. The field stays the only source of the search.
 */
export const SEARCH_STARTERS = [
  'from',
  'type',
  'tag',
  'date',
  'unread',
] as const;

export type SearchStarter = (typeof SEARCH_STARTERS)[number];

/** Mail's date operators, which the Date starter reads and writes. */
const DATE_NAMES = ['newer_than', 'older_than', 'after', 'before'];

/** The spans the Date starter offers, as `newer_than:` values. */
export const SEARCH_DATE_SPANS = [
  { value: '7d', label: 'searchOperators.lastWeek' },
  { value: '30d', label: 'searchOperators.lastMonth' },
  { value: '3m', label: 'searchOperators.lastQuarter' },
  { value: '1y', label: 'searchOperators.lastYear' },
] as const satisfies readonly { value: string; label: TranslationKey }[];

type StarterToken = { starter: SearchStarter; name: string; value: string };

/**
 * A value the text sets, as typed, and whether an `OR` joins it to the one
 * before it as an alternative.
 */
type StarterValue = StarterToken & { token: string; joined: boolean };

/** The starter a whole token belongs to, with its name and value. */
function starterOf(token: string): StarterToken | undefined {
  // Quotes anywhere in a token are the search's phrase marks, not its name.
  const unquoted = [...token].filter((char) => !isPhraseQuote(char)).join('');
  const parsed = /^([A-Za-z_]+):(.*)$/s.exec(unquoted);
  if (!parsed) return undefined;
  const name = (parsed[1] ?? '').toLowerCase();
  const value = parsed[2] ?? '';
  if (name === 'from' || name === 'type' || name === 'tag')
    return { starter: name, name, value };
  if (DATE_NAMES.includes(name)) return { starter: 'date', name, value };
  if (name === 'is' && value.toLowerCase() === 'unread')
    return { starter: 'unread', name, value };
  return undefined;
}

/** Whether the search reads `token` as an operator, or one still being typed. */
function isOperatorToken(
  token: string,
  bindings: readonly SearchOperatorBinding[]
): boolean {
  const term = splitSearchTerms(token)[0] ?? token;
  return (
    searchBindingsIn(token, bindings).length > 0 ||
    readsAsSearchOperator(token) ||
    readsAsEmailSearchOperator(token) ||
    isUnfinishedSearchOperator(term) ||
    isUnfinishedEmailSearchOperator(token)
  );
}

/** The text's tokens, split by whitespace outside quotes, as typed. */
function tokensOf(text: string): string[] {
  const tokens: string[] = [];
  let token = '';
  let inQuotes = false;
  for (const char of text) {
    if (isPhraseQuote(char)) inQuotes = !inQuotes;
    if (/\s/.test(char) && !inQuotes) {
      if (token) tokens.push(token);
      token = '';
    } else {
      token += char;
    }
  }
  if (token) tokens.push(token);
  return tokens;
}

/** The tokens the search reads as whole operators in `text`. */
function readOperatorTokens(
  text: string,
  bindings: readonly SearchOperatorBinding[]
): Set<string> {
  // As the search reads it: beside `type:task`, `is:unread` is a word.
  return new Set(
    searchOperatorSpans(text, bindings).map(({ start, end }) =>
      text.slice(start, end)
    )
  );
}

/**
 * Every operator `starter` sets in `text` with a value, in order. An `OR`
 * between two of them joins them as alternatives, as the search reads it.
 */
export function searchStarterValues(
  text: string,
  starter: SearchStarter,
  bindings: readonly SearchOperatorBinding[] = []
): StarterValue[] {
  const read = readOperatorTokens(text, bindings);
  const values: StarterValue[] = [];
  let before: 'value' | 'or' | undefined;
  for (const token of tokensOf(text)) {
    const set = read.has(token) ? starterOf(token) : undefined;
    if (set?.starter === starter && set.value !== '') {
      values.push({ ...set, token, joined: before === 'or' });
      before = 'value';
    } else {
      before =
        before === 'value' && token.toUpperCase() === 'OR' ? 'or' : undefined;
    }
  }
  return values;
}

/** What a From or Tag pill names a value. */
function valueLabel({ starter, value }: StarterToken): string {
  return starter === 'from' && value.toLowerCase() === 'me'
    ? t('searchOperators.you')
    : value;
}

/**
 * The values as the search reads them, each once: those an `OR` joins as
 * alternatives, and those it doesn't as all holding.
 */
function valuesLabel(values: readonly StarterValue[]): string {
  const groups: string[][] = [];
  for (const value of values) {
    const label = valueLabel(value);
    const group = value.joined ? groups.at(-1) : undefined;
    if (group) {
      if (!group.includes(label)) group.push(label);
    } else groups.push([label]);
  }
  const or = new Intl.ListFormat(formatLocale(), { type: 'disjunction' });
  return new Intl.ListFormat(formatLocale(), { type: 'conjunction' }).format(
    groups.map((group) => or.format(group))
  );
}

/** Each kind the `type:` operators in `set` name, once, in the order typed. */
function typeLabels(set: readonly StarterToken[]): string[] {
  return [
    ...new Set(
      set.map(({ value }) => {
        const type = searchOperatorTypeNamed(value);
        return type ? t(TYPE_KEYS[type]) : value;
      })
    ),
  ];
}

/**
 * The text with `starter` started: its operators taken out and its name
 * written at the end, so the suggestions open for it; Unread is toggled. An
 * `OR` left without an operator on one side goes with them. Several values
 * stay, as the field keeps each one typed: the next `type:` adds another
 * type, and the next sender or tag joins the last ones with an `OR`, after
 * them at the end.
 */
export function startSearchOperator(
  text: string,
  starter: SearchStarter,
  bindings: readonly SearchOperatorBinding[] = []
): string {
  const tokens = tokensOf(text);
  const values = searchStarterValues(text, starter, bindings);
  const keeps =
    starter === 'type' && typeLabels(values).length > 1
      ? readOperatorTokens(text, bindings)
      : undefined;
  // Several senders or tags move to the end, as they were joined, so the new
  // one joins them where its suggestions open.
  const moved =
    (starter === 'from' || starter === 'tag') &&
    new Set(values.map(valueLabel)).size > 1
      ? values.flatMap(({ token, joined }, index) =>
          index > 0 && joined ? ['OR', token] : [token]
        )
      : [];
  // Only what the search reads as the starter's operator, or one still being
  // typed: `type:banana` is a word and stays.
  const removed = tokens.map(
    (token) =>
      starterOf(token)?.starter === starter &&
      isOperatorToken(token, bindings) &&
      !keeps?.has(token)
  );
  // An `OR` that joined a removed operator goes with it.
  const joined = tokens.filter(
    (token, index) =>
      !removed[index] &&
      (token !== 'OR' || (!removed[index - 1] && !removed[index + 1]))
  );
  // What is left keeps a space after it for the next word, as typing does.
  if (starter === 'unread') {
    const rest = removed.some(Boolean) ? joined : [...joined, 'is:unread'];
    return rest.length ? `${rest.join(' ')} ` : '';
  }
  const name = starter === 'date' ? 'newer_than' : starter;
  const next = moved.length > 0 ? [...moved, 'OR', `${name}:`] : [`${name}:`];
  return [...joined, ...next].join(' ');
}

/**
 * Whether the kinds the text leaves to search can meet `starter`'s
 * operator: Date and Unread are Mail's, and From names a sender of mail,
 * messages or calls.
 */
export function searchStarterApplies(
  text: string,
  starter: SearchStarter,
  bindings: readonly SearchOperatorBinding[] = []
): boolean {
  if (starter === 'type' || starter === 'tag') return true;
  const indexes = searchOperatorIndexes(
    readSearchOperators(splitOperatorTerms(text), true, bindings)
  );
  if (indexes.includes('email')) return true;
  return (
    starter === 'from' &&
    (indexes.includes('channels') || indexes.includes('calls'))
  );
}

/**
 * What a starter's pill reads: its name, or the value the text sets; for
 * Type, every kind the search reads as an alternative, and for From and Tag,
 * every value, as alternatives where an `OR` joins them.
 */
export function searchStarterLabel(
  starter: SearchStarter,
  values: readonly StarterValue[]
): string {
  const set = values.at(-1);
  if (!set || starter === 'unread') return t(STARTER_KEYS[starter]);
  if (starter === 'from' || starter === 'tag') return valuesLabel(values);
  if (starter === 'type')
    return new Intl.ListFormat(formatLocale(), {
      type: 'disjunction',
    }).format(typeLabels(values));
  if (set.name === 'newer_than') {
    const span = SEARCH_DATE_SPANS.find(
      (candidate) => candidate.value === set.value.toLowerCase()
    );
    if (span) return t(span.label);
  }
  if (set.name === 'after')
    return t('searchOperators.after', { date: set.value });
  if (set.name === 'before')
    return t('searchOperators.before', { date: set.value });
  return `${set.name}:${set.value}`;
}

const STARTER_KEYS: Record<SearchStarter, TranslationKey> = {
  from: 'searchOperators.starterFrom',
  type: 'searchOperators.starterType',
  tag: 'searchOperators.starterTag',
  date: 'searchOperators.starterDate',
  unread: 'searchOperators.starterUnread',
};

const TYPE_KEYS: Record<SearchOperatorType, TranslationKey> = {
  doc: 'searchOperators.typeDoc',
  task: 'searchOperators.typeTask',
  email: 'searchOperators.typeEmail',
  channel: 'searchOperators.typeChannel',
  call: 'searchOperators.typeCall',
  folder: 'searchOperators.typeFolder',
  agent: 'searchOperators.typeAgent',
  calendar: 'searchOperators.typeCalendar',
};
