import {
  isPhraseQuote,
  namesSomething,
} from '@app/components/view-shell/search-terms';
import {
  isUnfinishedEmailSearchOperator,
  namesMailView,
  readsAsEmailSearchOperator,
} from '@app/features/email-view/search/email-search-operators';
import { leavesOutMemberAddress } from '@core/util/member-address-match';
import type { EntityData } from '@entity';
import { match } from 'ts-pattern';
import type { SearchIndexId } from './search-filters';

/**
 * The operators the search service reads out of any search's query
 * (`type:task`, `status:in_progress`, `tag:finance`, `assignee:me`,
 * `agent:triage`, `in:#launch`, and beside channels `from:me` and
 * `in:launch`), by the
 * service's own rules
 * (`crates/search_service/src/api/search/search_operators.rs`; both test
 * suites read `typed_operators.json` beside it). The email operators
 * (`subject:`, `is:unread`) are Mail's (`email-search-operators.ts`) and read
 * the terms these leave.
 */

/**
 * Whether the lowercased `typed` names an agent, as the search service reads
 * `agent:`: its handle, with or without the `@`, its whole name, or each
 * typed word starts a word of its name.
 */
export function namesSearchOperatorAgent(
  typed: string,
  agent: { name: string; handle: string }
): boolean {
  const trimmed = typed.trim();
  const handle = trimmed.startsWith('@') ? trimmed.slice(1) : trimmed;
  if (handle.toLowerCase() === agent.handle.toLowerCase()) return true;
  const name = agent.name.toLowerCase();
  if (name === trimmed) return true;
  const words = name.split(/\s+/).filter(Boolean);
  const typedWords = trimmed.split(/\s+/).filter(Boolean);
  return (
    typedWords.length > 0 &&
    typedWords.every((word) =>
      words.some((candidate) => candidate.startsWith(word))
    )
  );
}

/** The kinds `type:` names, in the order the field suggests them. */
export const SEARCH_OPERATOR_TYPES = [
  'task',
  'doc',
  'email',
  'channel',
  'call',
  'folder',
  'agent',
  'calendar',
] as const;

export type SearchOperatorType = (typeof SEARCH_OPERATOR_TYPES)[number];

/** The kind each name `type:` takes names: its name, its plural, the Search
 * view's name for it, or what people call its items (calendar events and
 * meetings). */
const TYPE_NAMES = new Map<string, SearchOperatorType>([
  ['task', 'task'],
  ['tasks', 'task'],
  ['doc', 'doc'],
  ['docs', 'doc'],
  ['document', 'doc'],
  ['documents', 'doc'],
  ['email', 'email'],
  ['emails', 'email'],
  ['mail', 'email'],
  ['channel', 'channel'],
  ['channels', 'channel'],
  ['call', 'call'],
  ['calls', 'call'],
  ['folder', 'folder'],
  ['folders', 'folder'],
  ['agent', 'agent'],
  ['agents', 'agent'],
  ['calendar', 'calendar'],
  ['calendars', 'calendar'],
  ['event', 'calendar'],
  ['events', 'calendar'],
  ['meeting', 'calendar'],
  ['meetings', 'calendar'],
]);

/** The kind a name `type:` takes names, in any case. */
export function searchOperatorTypeNamed(
  name: string
): SearchOperatorType | undefined {
  return TYPE_NAMES.get(name.toLowerCase());
}

/** The names `type:` takes for `type`, its own first. */
export function searchOperatorTypeNames(type: SearchOperatorType): string[] {
  return [...TYPE_NAMES].flatMap(([name, named]) =>
    named === type ? [name] : []
  );
}

/**
 * The file types `type:` names, as Drive's file type filter groups them, in
 * its order; each narrows a search to documents of that file type.
 */
export const SEARCH_OPERATOR_FILE_TYPES = [
  'markdown',
  'canvas',
  'spreadsheet',
  'code',
  'image',
  'pdf',
  'docx',
  'video',
  'snippet',
  'skill',
  'other',
] as const;

export type SearchOperatorFileType =
  (typeof SEARCH_OPERATOR_FILE_TYPES)[number];

/** The file type each name `type:` takes names: Drive's, plural or
 * extension. */
const FILE_TYPE_NAMES = new Map<string, SearchOperatorFileType>([
  ...SEARCH_OPERATOR_FILE_TYPES.map(
    (type): [string, SearchOperatorFileType] => [type, type]
  ),
  ['md', 'markdown'],
  ['canvases', 'canvas'],
  ['spreadsheets', 'spreadsheet'],
  ['images', 'image'],
  ['pdfs', 'pdf'],
  ['videos', 'video'],
  ['snippets', 'snippet'],
  ['skills', 'skill'],
]);

/** The file types a document is by its sub type, as a task is. */
const SUB_TYPED_FILE_TYPES: readonly SearchOperatorFileType[] = [
  'snippet',
  'skill',
];

/** A task's statuses as `status:` names them. */
export const SEARCH_OPERATOR_TASK_STATUSES = [
  'not_started',
  'in_progress',
  'in_review',
  'completed',
  'canceled',
] as const;

/** A call's statuses as `status:` names them. */
export const SEARCH_OPERATOR_CALL_STATUSES = [
  'missed',
  'attended',
  'unattended',
] as const;

export const SEARCH_OPERATOR_PRIORITIES = [
  'urgent',
  'high',
  'medium',
  'low',
] as const;

export type SearchOperatorTaskStatus =
  (typeof SEARCH_OPERATOR_TASK_STATUSES)[number];
export type SearchOperatorCallStatus =
  (typeof SEARCH_OPERATOR_CALL_STATUSES)[number];
export type SearchOperatorPriority =
  (typeof SEARCH_OPERATOR_PRIORITIES)[number];

/** The operators' names as typed, in the order the field suggests them. */
export const SEARCH_OPERATOR_NAMES = [
  'type',
  'from',
  'assignee',
  'agent',
  'author',
  'status',
  'priority',
  'tag',
  'inbox',
  'in',
] as const;

export type SearchOperatorName = (typeof SEARCH_OPERATOR_NAMES)[number];

/**
 * A field that searches some kinds of item only, as find in a channel
 * searches its messages: its operators read as they would beside a `type:`
 * naming those kinds, and only `operators` are offered as they are typed.
 */
export type SearchOperatorScope = {
  kinds: readonly SearchOperatorType[];
  operators: readonly SearchOperatorName[];
};

/** `me`, or the user an address names. */
export type SearchOperatorPerson =
  | { me: true }
  | { me: false; userId: string }
  /** A name, lowercased: the people it names in the caller's directory. */
  | { me: false; name: string };

/** A tag, by the ids of its option and of the tag set holding it. */
export type SearchOperatorTag = { propertyId: string; optionId: string };

/**
 * What an opener wrote `token` into the field for, by id. It applies while
 * the token stays as written, so a tag or channel whose name the person
 * can't type as an operator that reaches it (an emoji-only tag, a
 * teammate's tag, a DM) still searches as the opener meant.
 */
export type SearchOperatorBinding =
  | { token: string; tags: SearchOperatorTag[] }
  | { token: string; channelIds: string[] }
  | { token: string; inboxIds: string[] };

export type SearchOperatorValue =
  | { kind: 'type'; type: SearchOperatorType }
  /** Documents of a file type. */
  | { kind: 'file-type'; fileType: SearchOperatorFileType }
  | { kind: 'task-status'; status: SearchOperatorTaskStatus }
  | { kind: 'call-status'; status: SearchOperatorCallStatus }
  | { kind: 'priority'; priority: SearchOperatorPriority }
  | { kind: 'person'; person: SearchOperatorPerson }
  /** A tag name, an inbox address or a channel name. */
  | { kind: 'name'; name: string }
  /** A name `in:` gives without a `#`: the channel, or the Mail label. */
  | { kind: 'channel-or-label'; name: string }
  /** What a bound token stands for. */
  | { kind: 'tags'; tags: SearchOperatorTag[] }
  | { kind: 'channels'; channelIds: string[] }
  | { kind: 'inboxes'; inboxIds: string[] };

/** Whether `group` holds a bound token, which applies by id. */
export const isBoundSearchOperatorGroup = (group: SearchOperatorGroup) =>
  group.values.some(
    (value) =>
      value.kind === 'tags' ||
      value.kind === 'channels' ||
      value.kind === 'inboxes'
  );

const bindingTerm = (binding: SearchOperatorBinding) =>
  splitSearchTerms(binding.token)[0] ?? binding.token;

/**
 * The term each binding's token reads as, as the service splits it. Two
 * bindings of one token, such as two tags of the same name from different
 * tag sets, stand for the ids of both.
 */
function boundTerms(
  bindings: readonly SearchOperatorBinding[]
): Map<string, SearchOperatorBinding> {
  const bound = new Map<string, SearchOperatorBinding>();
  for (const binding of bindings) {
    const term = bindingTerm(binding);
    const known = bound.get(term);
    bound.set(term, known ? mergedBindings(known, binding) : binding);
  }
  return bound;
}

function mergedBindings(
  known: SearchOperatorBinding,
  added: SearchOperatorBinding
): SearchOperatorBinding {
  if ('tags' in known && 'tags' in added)
    return { token: known.token, tags: [...known.tags, ...added.tags] };
  if ('channelIds' in known && 'channelIds' in added)
    return {
      token: known.token,
      channelIds: [...known.channelIds, ...added.channelIds],
    };
  if ('inboxIds' in known && 'inboxIds' in added)
    return {
      token: known.token,
      inboxIds: [...known.inboxIds, ...added.inboxIds],
    };
  return added;
}

/**
 * The bindings whose token is still in `text`: one the person edited or
 * removed no longer applies, even if they type the same token again later.
 */
export function searchBindingsIn(
  text: string,
  bindings: readonly SearchOperatorBinding[]
): SearchOperatorBinding[] {
  const terms = new Set(splitSearchTerms(text));
  return bindings.filter((binding) => terms.has(bindingTerm(binding)));
}

const boundOperator = (
  binding: SearchOperatorBinding
): { name: SearchOperatorName; value: SearchOperatorValue } => {
  if ('tags' in binding)
    return { name: 'tag', value: { kind: 'tags', tags: binding.tags } };
  if ('channelIds' in binding)
    return {
      name: 'in',
      value: { kind: 'channels', channelIds: binding.channelIds },
    };
  return {
    name: 'inbox',
    value: { kind: 'inboxes', inboxIds: binding.inboxIds },
  };
};

/**
 * One operator, or several of the same name joined by `OR`, with the terms it
 * was read from.
 */
export type SearchOperatorGroup = {
  name: SearchOperatorName;
  values: SearchOperatorValue[];
  terms: string[];
  /** How many operators were typed: `status:open` is one with three values. */
  typed?: number;
  /** A minus stood before it (`-from:me`): it leaves out what it names. */
  exclude?: boolean;
};

/** The term that joins two values of one operator, in any case. */
const OR = 'OR';
const isOr = (term: string) => term.toUpperCase() === OR;

/**
 * The operators an item has one value of, so their values repeated are
 * alternatives: `type:task type:doc` is tasks or docs.
 */
const ONE_VALUE: readonly SearchOperatorName[] = [
  'type',
  'status',
  'priority',
  'agent',
];

const KINDS = {
  doc: 1,
  task: 1 << 1,
  email: 1 << 2,
  channel: 1 << 3,
  call: 1 << 4,
  folder: 1 << 5,
  agent: 1 << 6,
  calendar: 1 << 7,
} as const satisfies Record<SearchOperatorType, number>;

const ALL_KINDS = 0xff;
/** The kinds tags are indexed on: every kind but channels. */
const TAGGED_KINDS = ALL_KINDS & ~KINDS.channel;
const CHANNEL_OR_CALL = KINDS.channel | KINDS.call;
/** The kinds that say who sent or organized them, which `from:` names. */
const WITH_SENDERS = CHANNEL_OR_CALL | KINDS.calendar;

/** The Search view's type for each kind. */
const KIND_INDEX: Record<SearchOperatorType, SearchIndexId> = {
  doc: 'document-or-file',
  task: 'task',
  email: 'email',
  channel: 'channels',
  call: 'calls',
  folder: 'folders',
  agent: 'agent',
  calendar: 'calendar',
};

/**
 * The `type:` token typed search sends for the Search view's type `index`,
 * which the search service narrows kinds by, telling tasks apart from the
 * other documents as the filters' query can't.
 */
export function searchTypeToken(index: SearchIndexId): string | undefined {
  const kind = (Object.keys(KIND_INDEX) as SearchOperatorType[]).find(
    (candidate) => KIND_INDEX[candidate] === index
  );
  return kind ? `type:${kind}` : undefined;
}

const isOneOf = <T extends string>(
  list: readonly T[],
  value: string
): value is T => (list as readonly string[]).includes(value);

const hasWord = (text: string) => /[\p{Alphabetic}\p{N}]/u.test(text);

/**
 * `terms`, the words read from `typed` in its order, with each `OR` that
 * stood between two of them put back, past any term without a letter or
 * digit, which the reader drops: the words as a phrase holds them (`more or
 * less`). `terms` alone when they can't be found in `typed` in that
 * order, as the service's `with_ors_between` does. `typed` is split as
 * `splitOperatorTerms` splits it: once an `OR` is typed in quotes, the reader
 * has dropped every `OR` typed without them, so an `OR` in `terms` is the
 * quoted one.
 */
export function withOrsBetween(
  typed: readonly string[],
  terms: readonly string[]
): string[] {
  const quotesAnOr = typed.some(
    (token) => isOr(asSearched(token)) && !isOr(token)
  );
  const words: string[] = [];
  let ors: string[] = [];
  let next = 0;
  let afterWord = false;
  for (const token of typed) {
    const word = asSearched(token);
    const mayBeATerm = !(quotesAnOr && isOr(token));
    if (mayBeATerm && next < terms.length && terms[next] === word) {
      if (afterWord) words.push(...ors);
      words.push(word);
      ors = [];
      next += 1;
      afterWord = true;
    } else if (afterWord && isOr(token)) {
      ors.push(token);
    } else if (hasWord(token)) {
      afterWord = false;
      ors = [];
    }
  }
  return next < terms.length ? [...terms] : words;
}

/**
 * The query's terms as the service splits them: by whitespace outside
 * quotes, the quotes dropped.
 */
export function splitSearchTerms(text: string): string[] {
  return typedTerms(text).map(({ term }) => term);
}

/**
 * The terms the operator readers read: `splitSearchTerms`'s, except that a
 * term typed in quotes keeps them, in straight quotes (`"from:me"`,
 * `"-draft"`, `"OR"`), so no reader takes it for an operator, a word a minus
 * leaves out or the `OR` that joins, as the service's `split_operator_terms`
 * does. `asSearched` takes them off once every reader is done.
 */
export function splitOperatorTerms(text: string): string[] {
  return typedTerms(text).map(({ token, term }) => readerTerm(token, term));
}

/**
 * What the operator readers read for `term`, typed as `token`: in quotes when
 * it is text to find whatever it holds, typed in quotes from its start or the
 * word `OR` in quotes. A quote after an operator's name (`tag:"team
 * offsite"`) or a minus (`-"team lunch"`) holds its value or the phrase it
 * leaves out instead.
 */
export const readerTerm = (token: string, term: string) =>
  isPhraseQuote(token.charAt(0)) || (isOr(term) && !isOr(token))
    ? `"${term}"`
    : term;

/**
 * `term` as it is searched: without the quotes `splitOperatorTerms` kept,
 * which are the only straight quotes a split term holds.
 */
export const asSearched = (term: string) => /^"(.*)"$/s.exec(term)?.[1] ?? term;

/** The query's terms, each as typed and as split. */
function typedTerms(text: string): { token: string; term: string }[] {
  const terms: { token: string; term: string }[] = [];
  let token = '';
  let current = '';
  let inQuotes = false;
  const push = () => {
    const term = current.trim();
    if (term) terms.push({ token: token.trim(), term });
    token = '';
    current = '';
  };
  for (const char of text) {
    if (/\s/.test(char) && !inQuotes) {
      push();
      continue;
    }
    token += char;
    if (isPhraseQuote(char)) inQuotes = !inQuotes;
    else current += char;
  }
  push();
  return terms;
}

/** `name:value`, the name of letters and underscores. */
const NAME_AND_VALUE = /^([A-Za-z_]+):(.*)$/s;

const ATOM = "[A-Za-z0-9!#%&'*+/=?^_`{|}~-]+";
const LABEL = '[A-Za-z0-9-]+';
/** An address as Macro's user ids take one. */
const ADDRESS = new RegExp(`^${ATOM}(?:\\.${ATOM})*@${LABEL}(?:\\.${LABEL})+$`);
/** Something, `@`, something: the address `inbox:` takes. */
const INBOX_ADDRESS = /^[^@\s]+@[^@\s]+$/;

/** A letter or a digit, as the search service tells a name. */
const LETTER_OR_DIGIT = /[\p{Alphabetic}\p{N}]/u;

/** `me`, an address, or a name (a letter or digit and no `@`). */
function person(value: string): SearchOperatorPerson | undefined {
  if (value === 'me') return { me: true };
  if (!value.includes('@'))
    return LETTER_OR_DIGIT.test(value) ? { me: false, name: value } : undefined;
  if (!ADDRESS.test(value)) return undefined;
  return { me: false, userId: `macro|${value}` };
}

/**
 * Most distinct people's names one search resolves, as the search service
 * caps them (`MAX_PERSON_NAMES`): each reads the person's whole directory.
 */
export const MAX_PERSON_NAMES = 5;

/**
 * The names of people `text` gives after `from:`, `assignee:` or `author:`,
 * lowercased, each once, at most `MAX_PERSON_NAMES`, for a lookup to resolve:
 * only for operators alone that list through the client's feed and leave it
 * some kind of item. Beside a word, or for a sender alone, the search service
 * resolves them itself.
 * `known` names the tags and
 * channels read whole when typed across words, as the filters read them.
 */
export function searchOperatorPersonNames(
  text: string,
  known?: SearchOperatorKnownNames
): string[] {
  const { read, serviceText } = searchQueryParts(text, [], undefined, known);
  if (read.terms.length > 0 || serviceText) return [];
  return searchOperatorIndexes(read).length > 0 ? personNamesOf(read) : [];
}

/**
 * The names of people `read` gives after `from:`, `assignee:` or `author:`,
 * lowercased, each once, at most `MAX_PERSON_NAMES`.
 */
export function personNamesOf(read: SearchOperators): string[] {
  return distinctPersonNames(read).slice(0, MAX_PERSON_NAMES);
}

/** The names of people `read` gives after a person operator, each once. */
export function distinctPersonNames(read: SearchOperators): string[] {
  const names = read.groups.flatMap((group) =>
    group.values.flatMap((value) =>
      value.kind === 'person' && 'name' in value.person
        ? [value.person.name]
        : []
    )
  );
  return [...new Set(names)];
}

/**
 * Whether `read` names more people by name than the search service resolves
 * (`MAX_PERSON_NAMES` distinct names), a search it refuses.
 */
export function namesTooManyPeople(read: SearchOperators): boolean {
  return distinctPersonNames(read).length > MAX_PERSON_NAMES;
}

/** The words people use for task statuses, by the status each names. */
const TASK_STATUS_WORDS = new Map<string, SearchOperatorTaskStatus[]>([
  ['done', ['completed']],
  ['todo', ['not_started']],
  ['to_do', ['not_started']],
  ['cancelled', ['canceled']],
  ['open', ['not_started', 'in_progress', 'in_review']],
]);

/**
 * The statuses a lowercased `value` names: a call's (`missed`), or a task's
 * by its id (`in_progress`) or by the name the app shows, a space or a hyphen
 * between its words (`in progress`), and the words people use for them.
 */
function statuses(value: string): SearchOperatorValue[] | undefined {
  const id = value.trim().replace(/[ -]/g, '_');
  if (isOneOf(SEARCH_OPERATOR_CALL_STATUSES, id))
    return [{ kind: 'call-status', status: id }];
  if (isOneOf(SEARCH_OPERATOR_TASK_STATUSES, id))
    return [{ kind: 'task-status', status: id }];
  return TASK_STATUS_WORDS.get(id)?.map((status) => ({
    kind: 'task-status',
    status,
  }));
}

/** Whether `term` starts a `status:` whose value may go on in the next word. */
function isStatusStart(term: string): boolean {
  const parsed = NAME_AND_VALUE.exec(term);
  return (
    !!parsed &&
    parsed[1]?.toLowerCase() === 'status' &&
    namesSomething(parsed[2] ?? '')
  );
}

/** An operator read from a term. */
type ReadOperator = {
  name: SearchOperatorName;
  values: SearchOperatorValue[];
  exclude?: boolean;
};

/**
 * The operators a minus before leaves out what they name: the people
 * `from:`, `author:` and `assignee:` name. Before any other, a minus leaves
 * out the term as a word.
 */
const LEAVES_OUT: readonly SearchOperatorName[] = [
  'assignee',
  'author',
  'from',
];

/**
 * The operator `term` names, if it is one with a valid value, and the values
 * it names: one, but `status:open` names several. A minus before `from:`,
 * `author:` or `assignee:` (`-from:me`) reads it as one that leaves out
 * its people, as the service reads it.
 */
function operator(term: string): ReadOperator | undefined {
  if (!leavesOut(term)) return includedOperator(term);
  const read = includedOperator(term.slice(1));
  return read && LEAVES_OUT.includes(read.name)
    ? { ...read, exclude: true }
    : undefined;
}

function includedOperator(term: string): ReadOperator | undefined {
  const parsed = NAME_AND_VALUE.exec(term);
  if (!parsed) return undefined;
  const [, typedName = '', value = ''] = parsed;
  if (!namesSomething(value)) return undefined;
  const name = typedName.toLowerCase();
  if (!isOneOf(SEARCH_OPERATOR_NAMES, name)) return undefined;
  const lowered = value.toLowerCase();
  if (name === 'status') {
    const values = statuses(lowered);
    return values && { name, values };
  }
  const read = match(name)
    .with('type', (): SearchOperatorValue | undefined => {
      const type = TYPE_NAMES.get(lowered);
      if (type) return { kind: 'type', type };
      const fileType = FILE_TYPE_NAMES.get(lowered);
      return fileType && { kind: 'file-type', fileType };
    })
    .with('priority', (): SearchOperatorValue | undefined =>
      isOneOf(SEARCH_OPERATOR_PRIORITIES, lowered)
        ? { kind: 'priority', priority: lowered }
        : undefined
    )
    .with('assignee', 'author', 'from', (): SearchOperatorValue | undefined => {
      const named = person(lowered);
      return named && { kind: 'person', person: named };
    })
    // An agent by its name or `@handle`, as a tag by its name.
    .with(
      'tag',
      'agent',
      (): SearchOperatorValue => ({
        kind: 'name',
        name: value,
      })
    )
    .with('inbox', (): SearchOperatorValue | undefined =>
      INBOX_ADDRESS.test(lowered) ? { kind: 'name', name: lowered } : undefined
    )
    // `in:` without a `#` names a Mail view, or a channel or label.
    .with('in', (): SearchOperatorValue | undefined => {
      if (value.startsWith('#'))
        return namesSomething(value.slice(1))
          ? { kind: 'name', name: value.slice(1) }
          : undefined;
      if (namesMailView(lowered)) return undefined;
      return { kind: 'channel-or-label', name: value };
    })
    .exhaustive();
  return read && { name, values: [read] };
}

/**
 * Whether `read` is the operator `group` is, which `OR` joins it to. A minus
 * is part of the operator: `-from:a OR -from:b` leaves out both, and
 * `from:a OR -from:b` joins nothing.
 */
const sameOperator = (group: SearchOperatorGroup, read: ReadOperator) =>
  group.name === read.name && !!group.exclude === !!read.exclude;

const newGroup = (
  read: ReadOperator,
  terms: string[]
): SearchOperatorGroup => ({
  name: read.name,
  values: read.values,
  terms,
  typed: 1,
  ...(read.exclude ? { exclude: true } : {}),
});

/**
 * A word, an operator, or where a repeated operator stood that joined an
 * earlier group, so an `OR` beside it reads its neighbours in the order typed.
 */
type ReadEntry = { word: string } | { group: SearchOperatorGroup };
type Entry = ReadEntry | { folded: SearchOperatorGroup };

/**
 * `terms` as words and operators, joining an operator to the one before it
 * when `OR` (in any case) stands between two of the same name, and to any
 * before it of a name in `ONE_VALUE`.
 */
function entries(
  terms: readonly string[],
  bindings: readonly SearchOperatorBinding[]
): ReadEntry[] {
  const bound = boundTerms(bindings);
  const joined: Entry[] = [];
  for (let index = 0; index < terms.length; index++) {
    const term = terms[index] ?? '';
    const binding = bound.get(term);
    const readTerms = [term];
    let read: ReadOperator | undefined = binding
      ? (({ name, value }) => ({ name, values: [value] }))(
          boundOperator(binding)
        )
      : operator(term);
    // A status the app shows in two words, typed without quotes.
    const next = terms[index + 1];
    if (!read && next !== undefined && isStatusStart(term)) {
      read = operator(`${term} ${next}`);
      if (read) {
        readTerms.push(next);
        index++;
      }
    }
    if (!read) {
      joined.push(...readTerms.map((word) => ({ word })));
      continue;
    }
    const or = joined.at(-1);
    const previous = joined.at(-2);
    const before =
      previous && !('word' in previous)
        ? 'group' in previous
          ? previous.group
          : previous.folded
        : undefined;
    if (
      or &&
      'word' in or &&
      isOr(or.word) &&
      before &&
      sameOperator(before, read)
    ) {
      joined.pop();
      before.values.push(...read.values);
      before.terms.push(or.word, ...readTerms);
      before.typed = (before.typed ?? 1) + 1;
      continue;
    }
    const name = read.name;
    const same = ONE_VALUE.includes(name)
      ? joined.findLast(
          (entry): entry is { group: SearchOperatorGroup } =>
            'group' in entry && entry.group.name === name
        )
      : undefined;
    if (same) {
      same.group.values.push(...read.values);
      same.group.terms.push(...readTerms);
      same.group.typed = (same.group.typed ?? 1) + 1;
      joined.push({ folded: same.group });
      continue;
    }
    joined.push({ group: newGroup(read, readTerms) });
  }
  return joined.filter((entry): entry is ReadEntry => !('folded' in entry));
}

/** The kinds a group's name applies to, apart from what its values say. */
const NAME_KINDS: Record<SearchOperatorName, number> = {
  type: 0,
  author: KINDS.doc | KINDS.task | KINDS.calendar,
  status: KINDS.task,
  priority: KINDS.task,
  assignee: KINDS.task,
  agent: KINDS.task,
  tag: TAGGED_KINDS,
  inbox: KINDS.email,
  in: CHANNEL_OR_CALL,
  from: WITH_SENDERS,
};

function applies(group: SearchOperatorGroup): number {
  const kinds = group.values.reduce((kinds, value) => {
    if (value.kind === 'type') return kinds | KINDS[value.type];
    if (value.kind === 'file-type') return kinds | KINDS.doc;
    if (value.kind === 'call-status') return kinds | KINDS.call;
    return kinds | NAME_KINDS[group.name];
  }, 0);
  return reachesEmail(group) ? kinds | KINDS.email : kinds;
}

/** The Mail label an `in:` names: its one name without a `#`. */
export function searchOperatorLabel(
  group: SearchOperatorGroup
): string | undefined {
  const labels = group.values.flatMap((value) =>
    value.kind === 'channel-or-label' ? [value.name] : []
  );
  return labels.length === 1 ? labels[0] : undefined;
}

/**
 * Whether a `from:` or an `in:` applies to email too: mail meets one sender
 * by its From and one name without a `#` by its label, and of several joined
 * by `OR`, `me` and addresses by one condition any of them meets; neither
 * of two names or labels. A `from:` after a minus leaves out each of its
 * senders, which mail can.
 */
export function reachesEmail(group: SearchOperatorGroup): boolean {
  if (group.name === 'from')
    return (
      group.exclude === true ||
      group.values.length === 1 ||
      joinsMailSenders(group)
    );
  if (group.name === 'in') return searchOperatorLabel(group) !== undefined;
  return false;
}

/**
 * Whether this `from:` joins `me` and addresses by `OR`, which mail meets by
 * one condition. Mail's own operators read each `from:` alone, so beside a
 * search of email alone the service reads this one as Search's.
 */
function joinsMailSenders(group: SearchOperatorGroup): boolean {
  return (
    group.name === 'from' &&
    group.exclude !== true &&
    group.values.length > 1 &&
    group.values.every(
      (value) => value.kind === 'person' && !('name' in value.person)
    )
  );
}

/** Whether this `-from:` joins senders by `OR`, each of whom mail leaves out. */
function leavesOutSenders(group: SearchOperatorGroup): boolean {
  return (
    group.name === 'from' && group.exclude === true && group.values.length > 1
  );
}

/**
 * Whether `groups` narrow a search by the kinds they imply, `author:`
 * meaning a task's creator, rather than every kind they apply to: while no
 * `type:` names kinds and every other operator applies to tasks too. Beside
 * one that applies to no task, as `from:` does, each keeps the kinds it
 * applies to, so `from:me author:me` finds the events you organized.
 */
function narrowsByDefault(
  groups: readonly SearchOperatorGroup[],
  types: number | undefined
): boolean {
  return (
    types === undefined &&
    groups.every(
      (group) =>
        group.name === 'type' ||
        group.name === 'author' ||
        (applies(group) & KINDS.task) !== 0
    )
  );
}

/**
 * The kinds `group` narrows a search to: those it implies when the search
 * narrows by default (`narrowsByDefault`), else those it applies to.
 */
function narrowedBy(group: SearchOperatorGroup, implied: boolean) {
  if (implied && group.name === 'author') return KINDS.task;
  return applies(group);
}

function callStatuses(group: SearchOperatorGroup) {
  return [
    ...new Set(
      group.values.flatMap((value) =>
        value.kind === 'call-status' ? [value.status] : []
      )
    ),
  ];
}

/** A search's terms with its operators read out of them. */
export type SearchOperators = {
  /** The terms left to match, the email operators among them. */
  terms: string[];
  /** How many terms were operators, not counting `OR`. */
  operators: number;
  groups: SearchOperatorGroup[];
  /** The kinds `type:` named, when it named any. */
  types?: number;
};

/**
 * Reads the operators out of `terms`. `reachesSenders` says whether the
 * search can reach channels, calls or calendar events; `from:` names senders
 * and organizers only while the other operators leave one of those to search
 * too, `in:` names channels only while they leave channels or calls, and
 * both are otherwise Mail's. A `from:` of `me` and addresses, or a
 * `-from:`, joined by `OR` is read beside email alone too, which Mail's
 * operators can't join. A `scope` narrows the search as a `type:`
 * naming its kinds would, and an operator it can't apply (`status:` in a
 * channel) stays a word, as Mail's operators do where email isn't searched.
 * No `OR` is left among the terms while an operator, Mail's among them, or
 * another word to find (not one a minus leaves out) is. A term typed in
 * quotes, as `splitOperatorTerms` keeps it, is text to find, an `OR` among
 * them: it stays in quotes among the terms, for Mail's reader and the minus
 * to pass over too, until `asSearched` takes them off.
 */
export function readSearchOperators(
  terms: readonly string[],
  reachesSenders = true,
  bindings: readonly SearchOperatorBinding[] = [],
  scope?: SearchOperatorScope
): SearchOperators {
  const read = entries(terms, bindings);
  // A scoped field reads no minus before an operator: find in a channel
  // can't leave a sender out, so `-from:` stays a word there.
  const inScope = (group: SearchOperatorGroup) =>
    !scope || (appliesInScope(group, scope) && !group.exclude);
  const typeKinds = read.flatMap((entry) =>
    'group' in entry && entry.group.name === 'type' && inScope(entry.group)
      ? [applies(entry.group)]
      : []
  );
  const scoped = scope?.kinds.reduce((kinds, type) => kinds | KINDS[type], 0);
  const types =
    typeKinds.length > 0 || scoped !== undefined
      ? typeKinds.reduce((all, kinds) => all & kinds, scoped ?? ALL_KINDS)
      : undefined;
  // With no email left for Mail's operators, a `from:` or an `in:` the
  // others or a `type:` leave none of its kinds for still reads, and the
  // search matches nothing: as a word it would only search for its own text.
  const besideOtherKinds = (reached: number) =>
    reachesSenders && (reached & KINDS.email) === 0;
  const readable = (group: SearchOperatorGroup, reached: number) => {
    if (!inScope(group)) return false;
    if (group.name === 'from')
      return (
        (reached & WITH_SENDERS) !== 0 ||
        ((joinsMailSenders(group) || leavesOutSenders(group)) &&
          (reached & KINDS.email) !== 0) ||
        besideOtherKinds(reached)
      );
    if (group.name === 'in')
      return (reached & CHANNEL_OR_CALL) !== 0 || besideOtherKinds(reached);
    if (group.name === 'status') return callStatuses(group).length <= 1;
    return true;
  };
  const implied = narrowsByDefault(
    read.flatMap((entry) => ('group' in entry ? [entry.group] : [])),
    types
  );
  const narrowed = read.reduce((kinds, entry) => {
    if (!('group' in entry)) return kinds;
    const { group } = entry;
    if (group.name === 'type' || group.name === 'in' || group.name === 'from')
      return kinds;
    if (!readable(group, 0)) return kinds;
    return kinds & narrowedBy(group, implied);
  }, types ?? ALL_KINDS);
  const reached = reachesSenders ? narrowed : 0;

  const result: SearchOperators = {
    terms: [],
    operators: 0,
    groups: [],
    types,
  };
  for (const entry of read) {
    if ('word' in entry) {
      result.terms.push(entry.word);
    } else if (readable(entry.group, reached)) {
      result.operators += entry.group.typed ?? entry.group.values.length;
      result.groups.push(entry.group);
    } else {
      result.terms.push(...entry.group.terms);
    }
  }
  const findsAWord = (term: string) =>
    !isOr(term) && (!leavesOut(term) || readsAsEmailSearchOperator(term));
  if (result.operators > 0 || result.terms.some(findsAWord)) {
    result.terms = result.terms.filter((term) => !isOr(term));
  }
  return result;
}

/**
 * Whether the service reads `term`, alone, as one of these operators: the
 * field draws exactly these.
 */
export function readsAsSearchOperator(term: string): boolean {
  return readSearchOperators(splitOperatorTerms(term)).operators > 0;
}

/**
 * The kinds of item the operators leave to search, as the Search view's
 * types; every type when none narrows them.
 */
export function searchOperatorIndexes(read: SearchOperators): SearchIndexId[] {
  const implied = narrowsByDefault(read.groups, read.types);
  let kinds = read.types ?? ALL_KINDS;
  for (const group of read.groups) {
    if (group.name !== 'type') kinds &= narrowedBy(group, implied);
  }
  return SEARCH_OPERATOR_TYPES.filter(
    (type) => (kinds & KINDS[type]) !== 0
  ).map((type) => KIND_INDEX[type]);
}

/**
 * Operators of `read`, as typed, that apply to no kind of item in common
 * when they leave the search nothing to find, or undefined while it finds
 * some kind: two of them (`from:me` and `assignee:me`), or, when every two
 * share a kind, the first that leaves none beside the ones before it that
 * leave it none (`status:open OR status:missed from:me` and `author:me`).
 */
export function searchOperatorsApart(
  read: SearchOperators
): [string, string] | undefined {
  if (searchOperatorIndexes(read).length > 0) return undefined;
  const implied = narrowsByDefault(read.groups, read.types);
  const kinds = read.groups.map((group) =>
    group.name === 'type' ? applies(group) : narrowedBy(group, implied)
  );
  const typed = read.groups.map((group) => group.terms.join(' '));
  for (const [first, firstKinds] of kinds.entries()) {
    for (const [second, secondKinds] of kinds.entries()) {
      if (second <= first) continue;
      if ((firstKinds & secondKinds) === 0)
        return [typed[first] ?? '', typed[second] ?? ''];
    }
  }
  const meet = (indexes: readonly number[]) =>
    indexes.reduce((left, index) => left & (kinds[index] ?? 0), ALL_KINDS);
  for (const [index, groupKinds] of kinds.entries()) {
    const before = [...Array(index).keys()];
    if (index === 0 || (meet(before) & groupKinds) !== 0) continue;
    const needed = before.reduce((kept, earlier) => {
      const without = kept.filter((other) => other !== earlier);
      return (meet(without) & groupKinds) === 0 ? without : kept;
    }, before);
    return [needed.map((other) => typed[other]).join(' '), typed[index] ?? ''];
  }
  return undefined;
}

/**
 * Whether a `type:` names a file type with a kind of document named by its
 * sub type (a task, a snippet or a skill), which one document filter can't
 * join: the service refuses it, so the field sends none.
 */
export function searchOperatorTypesConflict(read: SearchOperators): boolean {
  return read.groups.some((group) => {
    if (group.name !== 'type') return false;
    const kinds = group.values.flatMap((value) =>
      value.kind === 'type' ? [value.type] : []
    );
    if (kinds.includes('doc')) return false;
    const fileTypes = group.values.flatMap((value) =>
      value.kind === 'file-type' ? [value.fileType] : []
    );
    const subTyped = (type: SearchOperatorFileType) =>
      SUB_TYPED_FILE_TYPES.includes(type);
    return (
      fileTypes.some((type) => !subTyped(type)) &&
      (kinds.includes('task') || fileTypes.some(subTyped))
    );
  });
}

/** The values an operator with a short list of them takes. */
const LISTED_VALUES: Partial<Record<SearchOperatorName, readonly string[]>> = {
  type: [...TYPE_NAMES.keys(), ...FILE_TYPE_NAMES.keys()],
  status: [
    ...SEARCH_OPERATOR_TASK_STATUSES,
    ...SEARCH_OPERATOR_CALL_STATUSES,
    ...TASK_STATUS_WORDS.keys(),
  ],
  priority: SEARCH_OPERATOR_PRIORITIES,
};

/**
 * An operator still being typed: a name with no value yet (`status:`, `in:#`),
 * part of a value from its list (`type:ta`), or an assignee, author or inbox
 * before the address is whole (`assignee:ana@`). It names nothing yet, so
 * the search leaves it out rather than looking for it as a word.
 */
export function isUnfinishedSearchOperator(term: string): boolean {
  const minus = term.startsWith('-') && !term.startsWith('--');
  const parsed = NAME_AND_VALUE.exec(minus ? term.slice(1) : term);
  if (!parsed) return false;
  const [, typedName = '', value = ''] = parsed;
  const name = typedName.toLowerCase();
  if (!isOneOf(SEARCH_OPERATOR_NAMES, name) || readsAsSearchOperator(term))
    return false;
  // A minus before any other operator leaves out a word, typed whole.
  if (minus && !LEAVES_OUT.includes(name)) return false;
  if (name === 'in') return value === '' || value.startsWith('#');
  if (value === '') return true;
  // `from:ana` is a whole email operator: mail from a name.
  if (name === 'from') return false;
  const lowered = value.toLowerCase();
  const listed = LISTED_VALUES[name];
  if (listed) return listed.some((full) => full.startsWith(lowered));
  // A person or an inbox reads once its address is whole.
  return name !== 'tag' && !/\s/.test(value);
}

/** What a Search query asks for. */
export type SearchQueryParts = {
  /**
   * The text the search service is sent: the query without operators still
   * being typed, or empty when only operators are left, which the view lists
   * itself, unless an `in:` name alone searches the mail it reaches or a
   * sender alone lists what they sent and said, which only the service can
   * check. Bound tokens are left out; they go with the request by id.
   */
  serviceText: string;
  /**
   * `serviceText` without an `OR` the search drops (`tea OR coffee` gives
   * `tea coffee`), quotes kept: the words as typed that names are matched
   * with.
   */
  nameServiceText: string;
  /**
   * The names `in:` gives without a `#` when they alone search mail: a
   * channel the view finds by one of them lists through its feed instead,
   * as `in:#` alone does, since the feed can't check a Mail label.
   */
  channelNamesAlone: string[];
  /**
   * The words names are matched with, or empty when an operator narrows the
   * search past what a name match can be checked against. Words a minus
   * leaves out are not among them; they are `leftOutWords`.
   */
  nameText: string;
  /**
   * The words and phrases a minus leaves out (`draft` for `-draft`): a
   * result whose name holds one is left out (`leavesOutName`), as the
   * service leaves it out.
   */
  leftOutWords: string[];
  /**
   * Every word left is one a minus leaves out (`-draft`), which the service
   * searches for only in email alone: the search waits for a word to look
   * for, as it does while an operator is still being typed.
   */
  waitsForWord: boolean;
  /**
   * `type:` names a file type with a task, a snippet or a skill, which the
   * service refuses to join, so nothing is sent.
   */
  typesConflict: boolean;
  /** The operators read, with the words left as they are searched. */
  read: SearchOperators;
  /** The operators holding a bound token, which the request carries by id. */
  bound: SearchOperators;
};

/**
 * Whether the service lists the events an organizer (`from:` or `author:`)
 * organized with no word: only while nothing else left to search needs one,
 * mail and a listed sender's messages and calls aside.
 */
function listsOrganizerEvents(
  read: SearchOperators,
  indexes: readonly SearchIndexId[],
  listsSender: boolean
): boolean {
  const namesOrganizer = read.groups.some(
    (group) => group.name === 'from' || group.name === 'author'
  );
  return (
    namesOrganizer &&
    indexes.includes('calendar') &&
    indexes.every(
      (index) =>
        index === 'calendar' ||
        index === 'email' ||
        (listsSender && (index === 'channels' || index === 'calls'))
    )
  );
}

/** A token where it sits in the query, with the term it reads as. */
type QueryToken = { token: string; term: string; start: number; end: number };

/**
 * Whether the field knows a tag (`tag`) or a channel (`in`) by `name`: one it
 * reads whole when it is typed across several words (`tag:team offsite`).
 */
export type SearchOperatorKnownNames = (
  operator: 'tag' | 'in',
  name: string
) => boolean;

/** Most words after a `tag:` or `in:#` value read with it as one name. */
const MAX_MORE_NAME_WORDS = 3;

const NAME_OPERATOR = /^(tag:|in:#)(.+)$/i;

/**
 * `tokens` with each `tag:` or `in:#` whose value and the plain words right
 * after it make a longer name the field knows joined into one token, the
 * longest first: read as that name and sent quoted, as a picked suggestion
 * writes it, so the service reads it whole. A name the field doesn't know
 * (yet: its lists may still be loading) keeps today's reading.
 */
export function joinKnownNames(
  text: string,
  tokens: QueryToken[],
  known: SearchOperatorKnownNames | undefined,
  bindings: readonly SearchOperatorBinding[]
): QueryToken[] {
  if (!known) return tokens;
  const bound = new Set(boundTerms(bindings).keys());
  const plain = (token: QueryToken | undefined, after: QueryToken) =>
    token !== undefined &&
    token.token === token.term &&
    !bound.has(token.term) &&
    !isOr(token.term) &&
    !operator(token.term) &&
    text.slice(after.end, token.start).trim() === '';
  const joined: QueryToken[] = [];
  for (let index = 0; index < tokens.length; index++) {
    const token = tokens[index];
    if (!token) continue;
    // A bound token stands for what an opener or a pick meant, by id.
    const parsed =
      token.token === token.term && !bound.has(token.term)
        ? NAME_OPERATOR.exec(token.term)
        : null;
    const prefix = parsed?.[1];
    const value = parsed?.[2];
    if (!prefix || !value) {
      joined.push(token);
      continue;
    }
    const name = prefix.toLowerCase() === 'tag:' ? 'tag' : 'in';
    let words: QueryToken[] = [];
    for (let more = 0; more < MAX_MORE_NAME_WORDS; more++) {
      const next = tokens[index + 1 + more];
      if (!plain(next, tokens[index + more] ?? token)) break;
      words = [...words, next as QueryToken];
    }
    while (
      words.length > 0 &&
      !known(name, [value, ...words.map((word) => word.term)].join(' '))
    ) {
      words = words.slice(0, -1);
    }
    const last = words.at(-1);
    if (!last) {
      joined.push(token);
      continue;
    }
    const whole = [value, ...words.map((word) => word.term)].join(' ');
    joined.push({
      token: `${prefix}"${whole}"`,
      term: `${prefix}${whole}`,
      start: token.start,
      end: last.end,
    });
    index += words.length;
  }
  return joined;
}

/**
 * The query's whole tokens, quotes kept, split by whitespace outside them:
 * the Search view's operators still being typed left out, bound tokens
 * always kept.
 */
function finishedTokens(
  text: string,
  bindings: readonly SearchOperatorBinding[]
): QueryToken[] {
  const bound = boundTerms(bindings);
  const tokens: QueryToken[] = [];
  let start = -1;
  let inQuotes = false;
  const close = (end: number) => {
    if (start < 0) return;
    const token = text.slice(start, end);
    const term = splitSearchTerms(token)[0];
    if (term !== undefined) tokens.push({ token, term, start, end });
    start = -1;
  };
  for (let index = 0; index < text.length; index++) {
    const char = text[index] ?? '';
    if (isPhraseQuote(char)) inQuotes = !inQuotes;
    if (/\s/.test(char) && !inQuotes) close(index);
    else if (start < 0) start = index;
  }
  close(text.length);
  return tokens.filter(({ token, term }, index) => {
    if (bound.has(term) || !isUnfinishedSearchOperator(readerTerm(token, term)))
      return true;
    // A status the app shows in two words (`status:in progress`) starts
    // with what reads as one still being typed.
    const next = tokens[index + 1];
    return (
      next !== undefined &&
      isStatusStart(term) &&
      operator(`${term} ${readerTerm(next.token, next.term)}`) !== undefined
    );
  });
}

/**
 * Whether the reader kept an `OR` that joins, as the only word to find:
 * never beside an `OR` typed in quotes, which is a word.
 */
const keepsJoiningOr = (read: SearchOperators, tokens: QueryToken[]) =>
  read.terms.some(isOr) &&
  !tokens.some(({ token, term }) => isOr(term) && !isOr(token));

/**
 * The tokens the search reads: beside a term with a letter or digit, one
 * without either (`-`, `&`, an emoji) is dropped before operators are read,
 * as the service drops it, so it doesn't count as the word operators need.
 */
const readTokens = (tokens: QueryToken[]) =>
  tokens.some(({ term }) => hasWord(term))
    ? tokens.filter(({ term }) => hasWord(term))
    : tokens;

/**
 * Which of `terms` each of `groups` was read from: a group's terms stand
 * together, in the order the groups were read. Only bound groups (tags,
 * channels, inboxes) are looked up, and their values join by `OR` alone.
 */
function groupTermIndexes(
  terms: readonly string[],
  groups: readonly SearchOperatorGroup[]
): number[][] {
  let from = 0;
  return groups.map((group) => {
    for (
      let start = from;
      start + group.terms.length <= terms.length;
      start++
    ) {
      if (group.terms.every((term, offset) => terms[start + offset] === term)) {
        from = start + group.terms.length;
        return group.terms.map((_, offset) => start + offset);
      }
    }
    return [];
  });
}

/**
 * A query's tokens as the search reads them, with the opener's bindings.
 * Mail's operators still being typed are left out only where email is
 * searched; elsewhere they are words, as on the service.
 */
function readQuery(
  text: string,
  bindings: readonly SearchOperatorBinding[],
  scope: SearchOperatorScope | undefined,
  known?: SearchOperatorKnownNames
) {
  const read = (tokens: QueryToken[]) => {
    const readable = readTokens(tokens);
    const terms = readable.map(({ token, term }) => readerTerm(token, term));
    const operators = readSearchOperators(terms, true, bindings, scope);
    const searchesEmail = searchOperatorIndexes(operators).includes('email');
    return { tokens, readable, terms, read: operators, searchesEmail };
  };
  const all = joinKnownNames(
    text,
    finishedTokens(text, bindings),
    known,
    bindings
  );
  const first = read(all);
  if (!first.searchesEmail) return first;
  const bound = boundTerms(bindings);
  const finished = all.filter(
    ({ token, term }) =>
      bound.has(term) || !isUnfinishedEmailSearchOperator(token)
  );
  return finished.length === all.length ? first : read(finished);
}

/**
 * Whether `term` is a word a minus leaves out, as the service reads it: one
 * minus before a word or quoted phrase (`-draft`), not inside a word
 * (`e-mail`) or doubled (`--force`).
 */
const leavesOut = (term: string) =>
  term.startsWith('-') && !term.startsWith('--') && hasWord(term.slice(1));

/**
 * The words and phrases `text`, a query as the search service is sent it,
 * looks for, to mark in a result: not its operators, Mail's among them, nor
 * the `OR` the service drops, nor the words a minus leaves out, nor what the
 * service drops for having no letter or digit.
 */
export function searchedWords(text: string): string[] {
  const split = splitOperatorTerms(text);
  const terms = split.some(hasWord) ? split.filter(hasWord) : split;
  return readSearchOperators(terms)
    .terms.filter(
      (term) => !leavesOut(term) && !readsAsEmailSearchOperator(term)
    )
    .map(asSearched);
}

/**
 * Whether a local row is left out by `leftOutWords`: its name holds one, or,
 * for a channel, one holding `@` is in another member's address, as the
 * service leaves them out.
 */
export function leavesOutRow(
  entity: EntityData,
  leftOutWords: readonly string[],
  viewerId: string | undefined
): boolean {
  if (leavesOutName(entity.name, leftOutWords)) return true;
  return (
    entity.type === 'channel' &&
    leavesOutMemberAddress(entity.participantIds, viewerId, leftOutWords)
  );
}

/**
 * Whether `name` holds one of `leftOutWords`, ignoring case, as the
 * service's name searches match a word a minus leaves out.
 */
export function leavesOutName(
  name: string,
  leftOutWords: readonly string[]
): boolean {
  const lowered = name.toLowerCase();
  return leftOutWords.some((word) => lowered.includes(word.toLowerCase()));
}

/**
 * Reads a Search query, as typed in its field, with the opener's bindings,
 * in the field's `scope` when it searches less than everything.
 */
export function searchQueryParts(
  text: string,
  bindings: readonly SearchOperatorBinding[] = [],
  scope?: SearchOperatorScope,
  known?: SearchOperatorKnownNames
): SearchQueryParts {
  const { tokens, readable, terms, read, searchesEmail } = readQuery(
    text,
    bindings,
    scope,
    known
  );
  // The request carries one tag group by id, any or all of it. Bound tag
  // groups it can't hold as one (a group of alternatives beside another)
  // stay in the service's text, which reads every group by name. A token
  // bound to two same-named tags is such a group too.
  const boundTagGroups = read.groups.filter(
    (group) => group.name === 'tag' && isBoundSearchOperatorGroup(group)
  );
  const alternatives = (group: SearchOperatorGroup) =>
    group.values.reduce(
      (count, value) => count + (value.kind === 'tags' ? value.tags.length : 1),
      0
    );
  const tagsByName =
    boundTagGroups.length > 1 &&
    boundTagGroups.some((group) => alternatives(group) > 1);
  const sentById = (group: SearchOperatorGroup) =>
    isBoundSearchOperatorGroup(group) && !(tagsByName && group.name === 'tag');
  const boundTokens = new Set(
    groupTermIndexes(terms, read.groups)
      .filter((_, index) => {
        const group = read.groups[index];
        return group !== undefined && sentById(group);
      })
      .flat()
      .map((index) => readable[index])
  );
  // An `OR` beside a bound token, which the reader drops, would reach the
  // service as a word once the token is left out of its text.
  readable.forEach((token, index) => {
    const besideBound =
      boundTokens.has(readable[index - 1]) ||
      boundTokens.has(readable[index + 1]);
    if (isOr(token.token) && besideBound) boundTokens.add(token);
  });
  const boundGroups = read.groups.filter(sentById);
  // Mail's operators are conditions only where email is searched.
  const words = searchesEmail
    ? read.terms.filter((term) => !readsAsEmailSearchOperator(term))
    : read.terms;
  const onlyTypes = read.groups.every((group) => group.name === 'type');
  const indexes = searchOperatorIndexes(read);
  // With no word to look for, an `in:` name searches the mail it reaches,
  // as the service does, and a sender also lists what they sent in channels
  // and said on calls, which only the service can check.
  const reachesMail =
    indexes.includes('email') &&
    read.groups.some(
      (group) =>
        (group.name === 'from' || group.name === 'in') && reachesEmail(group)
    );
  const mailAlone = read.terms.length === 0 && reachesMail;
  const namesSender = read.groups.some((group) => group.name === 'from');
  // The service lists a sender's messages and calls with no word, minus
  // words or not.
  const listsSender =
    namesSender && (indexes.includes('channels') || indexes.includes('calls'));
  const listsOrganizer = listsOrganizerEvents(read, indexes, listsSender);
  const senderAlone =
    read.terms.length === 0 && (listsSender || listsOrganizer);
  const searchesEmailAlone =
    (searchesEmail && words.length < read.terms.length) ||
    (indexes.length === 1 && indexes[0] === 'email');
  const typesConflict = searchOperatorTypesConflict(read);
  const sent =
    (read.terms.length > 0 || mailAlone || senderAlone) && !typesConflict
      ? tokens.filter((token) => !boundTokens.has(token))
      : [];
  const dropsOr = !keepsJoiningOr(read, readable);
  // Bound tokens are sent by id, so the service can read an `OR` the reader
  // drops beside them as the only word to find (`OR -draft`).
  const sentReadable = readTokens(sent);
  const sentKeepsOr =
    dropsOr &&
    keepsJoiningOr(
      readSearchOperators(
        sentReadable.map(({ token, term }) => readerTerm(token, term))
      ),
      sentReadable
    );
  return {
    typesConflict,
    serviceText: sent
      .filter((token) => !(sentKeepsOr && isOr(token.token)))
      .map(({ token }) => token)
      .join(' '),
    nameServiceText: sent
      .filter((token) => !(dropsOr && isOr(token.token)))
      .map(({ token }) => token)
      .join(' '),
    channelNamesAlone:
      mailAlone && !namesSender
        ? read.groups.flatMap((group) =>
            group.name === 'in'
              ? group.values.flatMap((value) =>
                  value.kind === 'channel-or-label' ? [value.name] : []
                )
              : []
          )
        : [],
    nameText:
      onlyTypes && words.length === read.terms.length
        ? words
            .filter((word) => !leavesOut(word))
            .map(asSearched)
            .join(' ')
        : '',
    leftOutWords: words.filter(leavesOut).map((word) => word.slice(1)),
    waitsForWord:
      words.length > 0 &&
      words.every(leavesOut) &&
      !searchesEmailAlone &&
      !reachesMail &&
      !listsSender &&
      !listsOrganizer,
    read: { ...read, terms: read.terms.map(asSearched) },
    bound: {
      terms: [],
      operators: boundGroups.reduce(
        (count, group) => count + group.values.length,
        0
      ),
      groups: boundGroups,
      types: undefined,
    },
  };
}

/** Where an operator sits in a query, as offsets into its text. */
export type SearchOperatorSpan = { start: number; end: number };

/** Whether a scoped field applies `group`: one of its operators, or a `type:` keeping one of its kinds. */
function appliesInScope(
  group: SearchOperatorGroup,
  scope: SearchOperatorScope
): boolean {
  if (scope.operators.includes(group.name)) return true;
  return (
    group.name === 'type' &&
    group.values.some(
      (value) => value.kind === 'type' && scope.kinds.includes(value.type)
    )
  );
}

/**
 * Where the query's operators are, to draw them: each whole token the search
 * reads as an operator, its own or Mail's, read with the rest of the query.
 * Mail's draw only where email is searched, since elsewhere they are words.
 * One still being typed stays plain, as Mail draws it.
 */
export function searchOperatorSpans(
  text: string,
  bindings: readonly SearchOperatorBinding[] = [],
  scope?: SearchOperatorScope,
  known?: SearchOperatorKnownNames
): SearchOperatorSpan[] {
  const { readable, read, searchesEmail } = readQuery(
    text,
    bindings,
    scope,
    known
  );
  // The words the operators leave, counted, so of two equal tokens only the
  // one read as an operator is drawn.
  const words = new Map<string, number>();
  for (const term of read.terms) words.set(term, (words.get(term) ?? 0) + 1);
  const drawn = (token: string, term: string) => {
    const word = readerTerm(token, term);
    const left = words.get(word) ?? 0;
    // Read as an operator in its place; an `OR` joining two stays plain.
    if (left === 0) return !isOr(term);
    words.set(word, left - 1);
    return searchesEmail && readsAsEmailSearchOperator(token);
  };
  const spans: SearchOperatorSpan[] = [];
  let previous: QueryToken | undefined;
  for (const current of readable) {
    if (drawn(current.token, current.term)) {
      const last = spans.at(-1);
      // A status the app shows in two words is drawn whole.
      if (
        last &&
        previous &&
        last.end === previous.end &&
        isStatusStart(previous.term) &&
        operator(`${previous.term} ${current.term}`) !== undefined
      )
        last.end = current.end;
      else spans.push({ start: current.start, end: current.end });
    }
    previous = current;
  }
  return spans;
}
