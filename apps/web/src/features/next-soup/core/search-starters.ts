import { isPhraseQuote } from '@app/components/view-shell/search-terms';
import {
  isUnfinishedEmailSearchOperator,
  readsAsEmailSearchOperator,
} from '@app/features/email-view/search/email-search-operators';
import { formatLocale, type TranslationKey, t } from '@app/lib/i18n';
import type { SearchIndexId } from './search-filters';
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
  splitSearchTerms,
} from './search-operators';

/** The operators named by their own name, which a starter writes as typed. */
const NAMED_STARTERS = [
  'from',
  'type',
  'tag',
  'author',
  'assignee',
  'status',
  'priority',
  'inbox',
  'in',
] as const;

type NamedStarter = (typeof NAMED_STARTERS)[number];

/**
 * What a starter writes: an operator named by its own name, one of Mail's
 * date operators, or `is:unread`.
 */
export type SearchStarter = NamedStarter | 'date' | 'unread';

/**
 * The phone Search's starters: each writes its operator into the field and
 * opens its suggestions, and shows the operator's value once the text sets
 * one. The field stays the only source of the search. The desktop Search
 * view's ribbon offers others for each kind (`search-ribbon.ts`).
 */
export const SEARCH_STARTERS: readonly SearchStarter[] = [
  'from',
  'type',
  'tag',
  'date',
  'unread',
];

/**
 * The starters whose values join with an `OR` as alternatives (two senders,
 * two tags): the rest take one value, and a new one replaces it.
 */
const JOINED_STARTERS: readonly SearchStarter[] = [
  'from',
  'tag',
  'author',
  'assignee',
  'in',
];

/** The starters that name a person, for whom `me` is the viewer. */
const PERSON_STARTERS: readonly SearchStarter[] = [
  'from',
  'author',
  'assignee',
];

const isNamedStarter = (name: string): name is NamedStarter =>
  NAMED_STARTERS.some((starter) => starter === name);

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
  if (isNamedStarter(name)) return { starter: name, name, value };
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

/**
 * The text's tokens, split by whitespace outside quotes and outside an
 * operator the search reads whole (a status in two words, `status:in
 * progress`), as typed.
 */
function tokensOf(
  text: string,
  bindings: readonly SearchOperatorBinding[]
): string[] {
  const spans = searchOperatorSpans(text, bindings);
  const inSpan = (index: number) =>
    spans.some(({ start, end }) => index > start && index < end);
  const tokens: string[] = [];
  let token = '';
  let inQuotes = false;
  for (let index = 0; index < text.length; index++) {
    const char = text[index] ?? '';
    if (isPhraseQuote(char)) inQuotes = !inQuotes;
    if (/\s/.test(char) && !inQuotes && !inSpan(index)) {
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
  for (const token of tokensOf(text, bindings)) {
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

/** What a pill names a value: a person's `me` is You. */
function valueLabel({ starter, value }: StarterToken): string {
  return PERSON_STARTERS.includes(starter) && value.toLowerCase() === 'me'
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
 * `tokens` without those `drops` picks, and an `OR` left without an operator
 * on one side by them.
 */
function withoutTokens(
  tokens: readonly string[],
  drops: (token: string) => boolean
): string[] {
  const removed = tokens.map(drops);
  return tokens.filter(
    (token, index) =>
      !removed[index] &&
      (token.toUpperCase() !== 'OR' ||
        (!removed[index - 1] && !removed[index + 1]))
  );
}

/**
 * Whether `token` is what the search reads as `starter`'s operator, or one
 * still being typed: `type:banana` is a word and stays.
 */
const isStarterToken = (
  token: string,
  starter: SearchStarter,
  bindings: readonly SearchOperatorBinding[]
) => starterOf(token)?.starter === starter && isOperatorToken(token, bindings);

/** What is left, with a space after it for the next word, as typing does. */
const joinTokens = (tokens: readonly string[]) =>
  tokens.length ? `${tokens.join(' ')} ` : '';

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
  const tokens = tokensOf(text, bindings);
  const values = searchStarterValues(text, starter, bindings);
  const keeps =
    starter === 'type' && typeLabels(values).length > 1
      ? readOperatorTokens(text, bindings)
      : undefined;
  // Several senders or tags move to the end, as they were joined, so the new
  // one joins them where its suggestions open.
  const moved =
    JOINED_STARTERS.includes(starter) &&
    new Set(values.map(valueLabel)).size > 1
      ? values.flatMap(({ token, joined }, index) =>
          index > 0 && joined ? ['OR', token] : [token]
        )
      : [];
  const drops = (token: string) =>
    isStarterToken(token, starter, bindings) && !keeps?.has(token);
  const joined = withoutTokens(tokens, drops);
  if (starter === 'unread') {
    return joinTokens(tokens.some(drops) ? joined : [...joined, 'is:unread']);
  }
  const name = starter === 'date' ? 'newer_than' : starter;
  const next = moved.length > 0 ? [...moved, 'OR', `${name}:`] : [`${name}:`];
  return [...joined, ...next].join(' ');
}

/**
 * The text with `starter`'s operators taken out, and `token` written in
 * their place at the end when there is one: a date span picked from a
 * menu, which replaces the one the text set.
 */
export function replaceSearchOperator(
  text: string,
  starter: SearchStarter,
  token: string | undefined,
  bindings: readonly SearchOperatorBinding[] = []
): string {
  const rest = withoutTokens(tokensOf(text, bindings), (candidate) =>
    isStarterToken(candidate, starter, bindings)
  );
  return joinTokens(token ? [...rest, token] : rest);
}

/**
 * The text with `starter:value` toggled: taken out where the text sets it
 * (in any case), else written at the end. A starter whose values join
 * (`assignee:`) takes it as one more alternative, its other values moved
 * beside it: Assigned to me beside `assignee:ana` is either of them.
 */
export function toggleSearchOperator(
  text: string,
  starter: NamedStarter,
  value: string,
  bindings: readonly SearchOperatorBinding[] = []
): string {
  const lowered = value.toLowerCase();
  const values = searchStarterValues(text, starter, bindings);
  const set = new Set(
    values.flatMap((found) =>
      found.value.toLowerCase() === lowered ? [found.token] : []
    )
  );
  const tokens = tokensOf(text, bindings);
  if (set.size > 0)
    return joinTokens(withoutTokens(tokens, (token) => set.has(token)));
  const added = `${starter}:${value}`;
  if (!JOINED_STARTERS.includes(starter) || values.length === 0)
    return joinTokens([...tokens, added]);
  const moved = new Set(values.map(({ token }) => token));
  return joinTokens([
    ...withoutTokens(tokens, (token) => moved.has(token)),
    ...values.flatMap(({ token }, index) =>
      index > 0 ? ['OR', token] : [token]
    ),
    'OR',
    added,
  ]);
}

/**
 * The text with the operators of `starters` taken out, its words and other
 * operators kept: what a kind can't search goes when the kind is picked.
 */
export function dropSearchOperators(
  text: string,
  starters: readonly SearchStarter[],
  bindings: readonly SearchOperatorBinding[] = []
): string {
  const tokens = tokensOf(text, bindings);
  const drops = (token: string) =>
    starters.some((starter) => isStarterToken(token, starter, bindings));
  if (!tokens.some(drops)) return text;
  return joinTokens(withoutTokens(tokens, drops));
}

/**
 * The kinds each starter's operator can meet, as the search narrows them
 * (`search-operators.ts`): Date and Unread are Mail's, and From names a
 * sender of mail, messages or calls. Type and Tag meet every kind.
 */
const STARTER_INDEXES: Record<SearchStarter, readonly SearchIndexId[] | 'all'> =
  {
    type: 'all',
    tag: 'all',
    from: ['email', 'channels', 'calls'],
    date: ['email'],
    unread: ['email'],
    author: ['document-or-file', 'task'],
    assignee: ['task'],
    status: ['task', 'calls'],
    priority: ['task'],
    inbox: ['email'],
    in: ['email', 'channels', 'calls'],
  };

/** Every starter, for a caller that looks for whichever the text sets. */
export const ALL_SEARCH_STARTERS = Object.keys(STARTER_INDEXES).filter(
  (name): name is SearchStarter =>
    isNamedStarter(name) || name === 'date' || name === 'unread'
);

/**
 * Whether the kinds the text leaves to search can meet `starter`'s
 * operator, so a starter that can't (Date beside `type:task`) is left out
 * rather than written as a word.
 */
export function searchStarterApplies(
  text: string,
  starter: SearchStarter,
  bindings: readonly SearchOperatorBinding[] = []
): boolean {
  const meets = STARTER_INDEXES[starter];
  if (meets === 'all') return true;
  const indexes = searchOperatorIndexes(
    readSearchOperators(splitSearchTerms(text), true, bindings)
  );
  return meets.some((index) => indexes.includes(index));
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
  if (JOINED_STARTERS.includes(starter)) return valuesLabel(values);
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
  // A status or priority the search names reads as its name, in words
  // (`in_progress` and `in progress` are "In progress"); another as typed.
  if (starter !== 'date') {
    const named = set.value.toLowerCase().replaceAll(' ', '_');
    const key = VALUE_KEYS[named];
    return key ? t(key) : set.value.replaceAll('_', ' ');
  }
  return `${set.name}:${set.value}`;
}

const STARTER_KEYS: Record<SearchStarter, TranslationKey> = {
  from: 'searchOperators.starterFrom',
  type: 'searchOperators.starterType',
  tag: 'searchOperators.starterTag',
  date: 'searchOperators.starterDate',
  unread: 'searchOperators.starterUnread',
  author: 'searchOperators.starterAuthor',
  assignee: 'searchOperators.starterAssignee',
  status: 'searchOperators.starterStatus',
  priority: 'searchOperators.starterPriority',
  inbox: 'searchOperators.starterInbox',
  in: 'searchOperators.starterIn',
};

const VALUE_KEYS: Partial<Record<string, TranslationKey>> = {
  not_started: 'searchOperators.statusNotStarted',
  in_progress: 'searchOperators.statusInProgress',
  in_review: 'searchOperators.statusInReview',
  completed: 'searchOperators.statusCompleted',
  canceled: 'searchOperators.statusCanceled',
  missed: 'searchOperators.statusMissed',
  attended: 'searchOperators.statusAttended',
  unattended: 'searchOperators.statusUnattended',
  urgent: 'searchOperators.priorityUrgent',
  high: 'searchOperators.priorityHigh',
  medium: 'searchOperators.priorityMedium',
  low: 'searchOperators.priorityLow',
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
