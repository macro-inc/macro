import {
  isPhraseQuote,
  nameAsTyped,
} from '@app/components/view-shell/search-terms';
import {
  isNameWord,
  nameTextAtEnd,
  nameWordsAtEnd,
  peopleNamedBy,
} from '@app/components/view-shell/trailing-name';
import { namesMailView } from '@app/features/email-view/search/email-search-operators';
import { memberAddressMatch } from '@core/util/member-address-match';
import { match } from 'ts-pattern';
import {
  namesSearchOperatorAgent,
  readSearchOperators,
  SEARCH_OPERATOR_CALL_STATUSES,
  SEARCH_OPERATOR_FILE_TYPES,
  SEARCH_OPERATOR_NAMES,
  SEARCH_OPERATOR_PRIORITIES,
  SEARCH_OPERATOR_TASK_STATUSES,
  SEARCH_OPERATOR_TYPES,
  type SearchOperatorName,
  type SearchOperatorScope,
  type SearchOperatorType,
  searchOperatorTypeNamed,
  searchOperatorTypeNames,
  splitOperatorTerms,
} from './search-operators';

/**
 * The rows the Search field offers under it while an operator is typed at
 * its end: operator names for a word that starts one, then the values the
 * operator takes, so a row writes a whole operator the search reads.
 */

/** Fewest letters typed before operator names are offered for a word. */
const MIN_NAME_PREFIX = 2;

/** Most rows offered at once. */
const MAX_ROWS = 8;

/** Someone `assignee:`, `author:` and `from:` can name. */
export type SearchOperatorPerson = {
  id?: string;
  email: string;
  name?: string;
};

/** A channel or DM `in:#` can name, by the name it shows. */
export type SearchOperatorChannel = {
  id: string;
  name: string;
  /**
   * What tells it apart from another of the same name (a DM's or group's
   * other members, or its team), given only when one shares its name.
   */
  detail?: string;
  /** The addresses of its members other than the viewer, which `in:#`
   * finds it by too; given only for a channel the viewer is in. */
  memberAddresses?: readonly string[];
};

/** What the field can offer as values, from data the app already holds. */
export type SearchOperatorValues = {
  /** People whose name or address starts with what is typed, best first. */
  people: readonly SearchOperatorPerson[];
  tags: readonly string[];
  inboxes: readonly string[];
  /** The addresses of the inboxes the person owns, which `from:me` reads:
   * an inbox someone shared with them is that person's mail. */
  ownInboxes: readonly string[];
  channels: readonly SearchOperatorChannel[];
  /** The caller's mail labels' names, where a search's fix can offer one. */
  labels?: readonly string[];
  /** The caller's agents, which `agent:` names by name or `@handle`. */
  agents?: readonly { name: string; handle: string }[];
};

export type SearchOperatorCompletion =
  | { kind: 'name'; name: SearchOperatorName; insert: string }
  | { kind: 'value'; text: string; insert: string }
  | {
      kind: 'person';
      person: SearchOperatorPerson | 'me';
      insert: string;
      /** The text the row writes over, when more than the field's last token. */
      replaces?: string;
    }
  | { kind: 'tag' | 'inbox'; text: string; insert: string }
  | {
      kind: 'channel';
      text: string;
      insert: string;
      channel: SearchOperatorChannel;
    }
  | { kind: 'word'; filter: SearchOperatorWordFilter; insert: string }
  | {
      kind: 'named';
      name: 'from' | 'assignee';
      person: SearchOperatorPerson;
      insert: string;
      /** The name the row writes over, as typed. */
      replaces: string;
    };

/** The filters a plain word can stand for. */
export type SearchOperatorWordFilter =
  | 'type:task'
  | 'type:email'
  | 'type:doc'
  | 'is:unread';

/** Plain words, typed whole, and the filter each offers in their place. */
const WORD_FILTERS: readonly {
  words: readonly string[];
  filter: SearchOperatorWordFilter;
}[] = [
  { words: ['task', 'tasks'], filter: 'type:task' },
  { words: ['email', 'emails', 'mail'], filter: 'type:email' },
  { words: ['doc', 'docs', 'document', 'documents'], filter: 'type:doc' },
  { words: ['unread'], filter: 'is:unread' },
];

/** The token at the end of `text`, unless the text ends in whitespace. */
export function searchTokenAtEnd(text: string): string | undefined {
  let inQuotes = false;
  let start = 0;
  for (let index = 0; index < text.length; index++) {
    const char = text[index] ?? '';
    if (isPhraseQuote(char)) inQuotes = !inQuotes;
    else if (/\s/.test(char) && !inQuotes) start = index + 1;
  }
  const token = text.slice(start);
  return token === '' ? undefined : token;
}

/**
 * The word to look people up by while a name is typed at the end of the
 * field (`ana`, `pine martin`), so the rows can offer what is from them or
 * assigned to them: its last word, as Mail's field looks them up.
 */
export function searchNameBeingTyped(text: string): string | undefined {
  return nameWordsAtEnd(text)?.at(-1);
}

/** The operators whose value names a person. */
const PERSON_OPERATORS = ['assignee', 'author', 'from'] as const;

/**
 * `token` without the minus before a person operator (`-from:an`), which
 * leaves out the people it names, and the minus itself: rows write it back.
 */
function personMinus(token: string): { minus: '' | '-'; token: string } {
  const colon = token.indexOf(':');
  const minus =
    token.startsWith('-') &&
    !token.startsWith('--') &&
    PERSON_OPERATORS.some(
      (name) => name === token.slice(1, colon).toLowerCase()
    );
  return minus ? { minus: '-', token: token.slice(1) } : { minus: '', token };
}

/**
 * An `assignee:`, `author:` or `from:` whose value goes on past a space, as a
 * full name does (`assignee:Pine Martin`): its own value, which people are
 * looked up by, the name words typed after it, and the text from the
 * operator on.
 */
export function searchPersonValueContinued(text: string):
  | {
      name: (typeof PERSON_OPERATORS)[number];
      minus: '' | '-';
      value: string;
      words: string[];
      typed: string;
    }
  | undefined {
  const words = nameWordsAtEnd(text);
  if (!words) return undefined;
  const before = text
    .slice(0, text.length - nameTextAtEnd(text, words.length).length)
    .trimEnd();
  const token = searchTokenAtEnd(before);
  if (!token) return undefined;
  const { minus, token: operator } = personMinus(token);
  const colon = operator.indexOf(':');
  if (colon < 0) return undefined;
  const name = PERSON_OPERATORS.find(
    (candidate) => candidate === operator.slice(0, colon).toLowerCase()
  );
  const value = operator.slice(colon + 1);
  // A whole `me` is the searcher, and the words after it are search words.
  if (!name || !isNameWord(value) || value.toLowerCase() === 'me') {
    return undefined;
  }
  return {
    name,
    minus,
    value,
    words,
    typed: text.slice(before.length - token.length),
  };
}

/** `value` as a token's value: quoted when it holds whitespace. */
export const asSearchValue = (value: string) =>
  /\s/.test(value) ? `"${value}"` : value;

const startsWith = (candidate: string, typed: string) =>
  candidate.toLowerCase().startsWith(typed.toLowerCase());

/**
 * The operator being typed at the end of the field, if one is, with the
 * minus before a person operator that leaves out who it names.
 */
export function searchOperatorBeingTyped(
  text: string
):
  | { name: SearchOperatorName; value: string; minus: '' | '-' }
  | { prefix: string }
  | undefined {
  const typed = searchTokenAtEnd(text);
  if (!typed) return undefined;
  const { minus, token } = personMinus(typed);
  const colon = token.indexOf(':');
  if (colon < 0) {
    return token.length >= MIN_NAME_PREFIX ? { prefix: token } : undefined;
  }
  const name = token.slice(0, colon).toLowerCase();
  if (!(SEARCH_OPERATOR_NAMES as readonly string[]).includes(name))
    return undefined;
  return {
    name: name as SearchOperatorName,
    value: [...token.slice(colon + 1)]
      .filter((char) => !isPhraseQuote(char))
      .join(''),
    minus,
  };
}

const valueRow = (
  name: SearchOperatorName,
  value: string
): SearchOperatorCompletion => ({
  kind: 'value',
  text: value,
  insert: `${name}:${value}`,
});

const listed = (
  name: SearchOperatorName,
  values: readonly string[],
  typed: string
): SearchOperatorCompletion[] =>
  values
    .filter((value) => startsWith(value, typed))
    .map((value) => valueRow(name, value));

/**
 * The kinds a `type:` value can still name, each by its first name the value
 * starts: its own (`type:ca` offers `call` and `calendar`), or another it
 * takes (`type:mee` offers `meeting`), so the row writes the word being
 * typed and one typed whole needs no row.
 */
const typeRows = (typed: string): SearchOperatorCompletion[] =>
  SEARCH_OPERATOR_TYPES.flatMap((type) => {
    const name = searchOperatorTypeNames(type).find((candidate) =>
      startsWith(candidate, typed)
    );
    return name ? [valueRow('type', name)] : [];
  });

/** The text before the token being typed. */
function textBeforeToken(text: string): string {
  const token = searchTokenAtEnd(text) ?? '';
  return text.slice(0, text.length - token.length);
}

/** The `type:` operators written before the token being typed. */
function typeGroupsBefore(text: string) {
  return readSearchOperators(
    splitOperatorTerms(textBeforeToken(text))
  ).groups.filter((group) => group.name === 'type');
}

/** An operator term as `name:value`, its value unquoted, in any case. */
function operatorTerm(term: string): string | undefined {
  const colon = term.indexOf(':');
  if (colon <= 0) return undefined;
  return `${term.slice(0, colon)}:${nameAsTyped(term.slice(colon + 1))}`.toLowerCase();
}

/**
 * The operators written before the token being typed, each as
 * `operatorTerm` reads it. These are the terms as written, so a sender Mail
 * reads in a search of email alone counts too.
 */
function operatorTermsBefore(text: string): ReadonlySet<string> {
  return new Set(
    splitOperatorTerms(textBeforeToken(text)).flatMap((term) => {
      const read = operatorTerm(term);
      return read ? [read] : [];
    })
  );
}

/**
 * Whether the text already has the operator a person or tag row writes.
 * `from:me` is mail from any of the inboxes the person owns, so as a sender
 * it and those addresses name the same person.
 */
function alreadyWritten(
  insert: string,
  written: ReadonlySet<string>,
  ownInboxes: readonly string[]
): boolean {
  const term = operatorTerm(insert);
  if (!term) return false;
  if (written.has(term)) return true;
  if (!term.startsWith('from:')) return false;
  const own = ownInboxes.map((inbox) => `from:${inbox.toLowerCase()}`);
  if (term === 'from:me') return own.some((address) => written.has(address));
  return own.includes(term) && written.has('from:me');
}

/**
 * The kinds and file types the `type:` operators before the token being
 * typed name, each by any name it takes (`type:meeting` names the calendar).
 */
function typesNamed(text: string): ReadonlySet<string> {
  return new Set(
    typeGroupsBefore(text).flatMap((group) =>
      group.values.flatMap((value): string[] => {
        if (value.kind === 'type') return [value.type];
        return value.kind === 'file-type' ? [value.fileType] : [];
      })
    )
  );
}

/**
 * The kinds the `type:` operators before the token being typed narrow the
 * search to, or undefined when they name none: an item has one type, so
 * repeated ones are alternatives, read as one group, and a file type is a
 * document's.
 */
function kindsNamed(text: string): ReadonlySet<SearchOperatorType> | undefined {
  const named = typeGroupsBefore(text).map(
    (group) =>
      new Set(
        group.values.flatMap((value): SearchOperatorType[] => {
          if (value.kind === 'type') return [value.type];
          return value.kind === 'file-type' ? ['doc'] : [];
        })
      )
  );
  if (named.length === 0) return undefined;
  return named.reduce(
    (kinds, next) => new Set([...kinds].filter((kind) => next.has(kind)))
  );
}

/** Every row for what is typed at the end of `text`, the typed token too. */
function offeredRows(
  text: string,
  values: SearchOperatorValues
): SearchOperatorCompletion[] {
  // A person operator's value goes on past a space while it still names
  // someone (`assignee:Pine Martin`); once it doesn't, the word after it is
  // a word of the search (`assignee:pine budget`).
  const continued = searchPersonValueContinued(text);
  if (continued) {
    const typedName = [continued.value, ...continued.words].join(' ');
    const { people } = peopleNamedBy(values.people, [typedName]);
    if (people.length > 0) {
      return people.map((person) => ({
        kind: 'person',
        person,
        insert: `${continued.minus}${continued.name}:${person.email}`,
        replaces: continued.typed,
      }));
    }
  }
  const typing = searchOperatorBeingTyped(text);
  if (!typing) return [];
  return ((): SearchOperatorCompletion[] => {
    if ('prefix' in typing) {
      // The filter a plain word stands for comes first, then the operators
      // whose names it starts, then the person it names, as in Mail.
      const word = WORD_FILTERS.find(({ words }) =>
        words.includes(typing.prefix.toLowerCase())
      );
      // A name typed whole offers the people it names, not someone else
      // whose name starts like its last word.
      const nameWords = nameWordsAtEnd(text);
      const named = nameWords
        ? peopleNamedBy(values.people, nameWords)
        : { people: [], count: 0 };
      const replaces = named.count > 0 ? nameTextAtEnd(text, named.count) : '';
      return [
        ...(word
          ? [
              {
                kind: 'word' as const,
                filter: word.filter,
                insert: word.filter,
              },
            ]
          : []),
        ...SEARCH_OPERATOR_NAMES.filter((name) =>
          startsWith(name, typing.prefix)
        ).map((name) => ({ kind: 'name' as const, name, insert: `${name}:` })),
        ...named.people.flatMap((person) =>
          (['from', 'assignee'] as const).map((name) => ({
            kind: 'named' as const,
            name,
            person,
            insert: `${name}:${person.email}`,
            replaces,
          }))
        ),
      ];
    }
    const { name, value, minus } = typing;
    // Statuses and priorities apply to some kinds only: those the search is
    // narrowed to by `type:`, or all of them.
    const kinds = kindsNamed(text);
    const narrowedTo = (kind: SearchOperatorType) =>
      kinds === undefined || kinds.has(kind);
    // A whole `me` is the searcher; nobody else is offered in its place.
    const people = (): SearchOperatorCompletion[] =>
      value.toLowerCase() === 'me'
        ? []
        : [
            ...(startsWith('me', value)
              ? [
                  {
                    kind: 'person' as const,
                    person: 'me' as const,
                    insert: `${minus}${name}:me`,
                  },
                ]
              : []),
            ...values.people.map(
              (person): SearchOperatorCompletion => ({
                kind: 'person',
                person,
                insert: `${minus}${name}:${person.email}`,
              })
            ),
          ];
    return match(name)
      .with('type', () => [
        ...typeRows(value),
        ...listed(name, SEARCH_OPERATOR_FILE_TYPES, value),
      ])
      .with('status', () =>
        listed(
          name,
          [
            ...(narrowedTo('task') ? SEARCH_OPERATOR_TASK_STATUSES : []),
            ...(narrowedTo('call') ? SEARCH_OPERATOR_CALL_STATUSES : []),
          ],
          value
        )
      )
      .with('priority', () =>
        listed(
          name,
          narrowedTo('task') ? SEARCH_OPERATOR_PRIORITIES : [],
          value
        )
      )
      .with('assignee', 'author', 'from', people)
      .with('tag', () =>
        values.tags
          .filter((tag) => startsWith(nameAsTyped(tag), value))
          .map(
            (tag): SearchOperatorCompletion => ({
              kind: 'tag',
              text: tag,
              insert: `tag:${asSearchValue(nameAsTyped(tag))}`,
            })
          )
      )
      .with('agent', () =>
        (values.agents ?? [])
          // By the start of its handle as it is typed, or its name.
          .filter(
            (agent) =>
              startsWith(agent.handle, value.replace(/^@/, '')) ||
              namesSearchOperatorAgent(value.toLowerCase(), agent)
          )
          .map(
            (agent): SearchOperatorCompletion => ({
              kind: 'value',
              text: agent.name,
              insert: `agent:@${agent.handle}`,
            })
          )
      )
      .with('inbox', () =>
        values.inboxes
          .filter((inbox) => startsWith(inbox, value))
          .map(
            (inbox): SearchOperatorCompletion => ({
              kind: 'inbox',
              text: inbox,
              insert: `inbox:${inbox}`,
            })
          )
      )
      .with('in', () => {
        // A channel is offered by its name typed with or without the `#`;
        // a whole name without it already names the channel, unless it is
        // also one of Mail's views, which `in:` names first.
        const hashed = value.startsWith('#');
        const typedName = hashed ? value.slice(1) : value;
        const whole = (channel: string) =>
          asSearchValue(nameAsTyped(channel)).toLowerCase() ===
          typedName.toLowerCase();
        const named = values.channels
          .filter((channel) => startsWith(nameAsTyped(channel.name), typedName))
          .filter(
            (channel) =>
              hashed ||
              !whole(channel.name) ||
              namesMailView(typedName.toLowerCase())
          );
        // A value holding `@` also names the channels of the member whose
        // address holds it, as a name search finds them.
        const byAddress = values.channels.filter(
          (channel) =>
            !named.includes(channel) &&
            memberAddressMatch(
              channel.name,
              channel.memberAddresses ?? [],
              typedName
            ) !== undefined
        );
        return [...named, ...byAddress].map(
          (channel): SearchOperatorCompletion => ({
            kind: 'channel',
            text: channel.name,
            insert: `in:#${asSearchValue(nameAsTyped(channel.name))}`,
            channel,
          })
        );
      })
      .exhaustive();
  })();
}

/**
 * Whether the operator at the end of `text` is already one a row writes,
 * typed whole, such as `tag:launch` beside a longer `launch-plan` tag.
 */
export function searchOperatorTypedWhole(
  text: string,
  values: SearchOperatorValues
): boolean {
  // Quotes around a one-word value change nothing it finds.
  const unquoted = (token: string) =>
    [...token.toLowerCase()].filter((char) => !isPhraseQuote(char)).join('');
  const token = unquoted(searchTokenAtEnd(text) ?? '');
  // A name after `in:` without a `#` that is one of Mail's views or a
  // channel's whole name names it already, though no row writes it.
  const name =
    token.startsWith('in:') && !token.startsWith('in:#') && token.slice(3);
  if (
    name &&
    (namesMailView(name) ||
      values.channels.some(
        (channel) => unquoted(asSearchValue(nameAsTyped(channel.name))) === name
      ))
  ) {
    return true;
  }
  return offeredRows(text, values).some(
    (row) => unquoted(row.insert) === token
  );
}

/**
 * The rows for the operator being typed at the end of `text`. A field that
 * binds a picked channel (`bindsChannels`) keeps channels of one name listed
 * even when their name is typed whole, for one to be picked.
 */
export function searchOperatorCompletions(
  text: string,
  values: SearchOperatorValues,
  scope?: SearchOperatorScope,
  bindsChannels = false
): SearchOperatorCompletion[] {
  const rows = offeredRows(text, values);
  const token = searchTokenAtEnd(text) ?? '';
  // A field with a scope offers only the operators it applies.
  const offered = (row: SearchOperatorCompletion) =>
    !scope ||
    scope.operators.some((name) =>
      row.insert.toLowerCase().startsWith(`${name}:`)
    );
  // An operator typed whole needs no row, whatever its case, unless it names
  // channels of one name the field can tell apart by a pick.
  const whole = (row: SearchOperatorCompletion) =>
    row.insert.toLowerCase() === token.toLowerCase() &&
    !(bindsChannels && row.kind === 'channel' && row.channel.detail);
  // A value the search already names adds nothing as another of its
  // operator: a kind or file type by any of its names, a person or a tag.
  const types = typesNamed(text);
  const written = operatorTermsBefore(text);
  const repeated = (row: SearchOperatorCompletion) =>
    match(row)
      .with(
        { kind: 'value' },
        ({ insert, text: value }) =>
          insert.toLowerCase().startsWith('type:') &&
          types.has(searchOperatorTypeNamed(value) ?? value)
      )
      .with({ kind: 'person' }, { kind: 'named' }, { kind: 'tag' }, (picked) =>
        alreadyWritten(picked.insert, written, values.ownInboxes)
      )
      .otherwise(() => false);
  return rows
    .filter((row) => !whole(row) && !repeated(row) && offered(row))
    .slice(0, MAX_ROWS);
}
