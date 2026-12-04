import { parseSearchFilters } from '../../next-soup/core/search-filters';
import {
  type SearchFilterNames,
  searchFiltersOperatorText,
} from '../../next-soup/core/search-operator-filters';
import {
  readSearchOperators,
  type SearchOperatorBinding,
  type SearchOperatorType,
  searchOperatorIndexes,
  searchOperatorsApart,
  searchQueryParts,
  splitOperatorTerms,
  splitSearchTerms,
} from '../../next-soup/core/search-operators';
import type { InputFields } from './input';
import {
  type Recipient,
  type RecipientChoices,
  resolveRecipientTerms,
} from './recipients';

/** Structured model terms already have boundaries; never split them again. */
export function searchPeopleTerms(value: string): string[] {
  const draft = parseSearchFilters(value);
  if (draft.type === 'channels') return draft.channels.from;
  if (draft.type === 'calls') return draft.calls.from;
  if (draft.type === 'task')
    return [...draft.task.assignees, ...draft.task.createdBy];
  if (draft.type === 'document-or-file') return draft.task.createdBy;
  return [];
}

const FIRST_PERSON = new Set(['me', 'my', 'mine', 'myself', 'i']);

/**
 * Resolve against the directory. A person, channel or inbox the model
 * extracted that it matches to no one or to several holds the search, so a
 * guess never broadens it: the person picks one. A name typed after an
 * operator in Search for is the person's own, and searches by name
 * (`unresolvedSearchPeople`).
 */
export function resolveSearchFilters(
  value: string,
  people: RecipientChoices,
  channels: Recipient[],
  inboxes: { id: string; email_address: string }[] = [],
  viewerId?: string
) {
  const draft = parseSearchFilters(value);
  const unresolved: string[] = [];
  const unresolvedPeople: string[] = [];
  const resolve = (
    terms: string[],
    options: RecipientChoices,
    person = false
  ) => {
    const result = resolveRecipientTerms(terms, options, false);
    unresolved.push(...result.unresolved);
    if (person) unresolvedPeople.push(...result.unresolved);
    return [
      ...result.recipients.map((recipient) => recipient.id),
      ...result.unresolved,
    ];
  };
  // A first-person word is the viewer, as `assignee:me` is in Search. The
  // extraction returns the word as the draft wrote it (my documents, tasks I
  // created), since one provider only returns words the draft contains.
  const isMe = (term: string) =>
    Boolean(viewerId) && FIRST_PERSON.has(term.trim().toLowerCase());
  const resolvePeople = (terms: string[]) => [
    ...new Set([
      ...(terms.some(isMe) && viewerId ? [viewerId] : []),
      ...resolve(
        terms.filter((term) => !isMe(term)),
        people,
        true
      ),
    ]),
  ];
  const state = { ...draft };
  if (draft.type === 'channels')
    state.channels = {
      in: resolve(draft.channels.in, channels),
      from: resolvePeople(draft.channels.from),
    };
  if (draft.type === 'calls')
    state.calls = {
      ...draft.calls,
      in: resolve(draft.calls.in, channels),
      from: resolvePeople(draft.calls.from),
    };
  if (draft.type === 'email' && draft.email.inboxIds)
    state.email = {
      ...draft.email,
      inboxIds: resolve(
        draft.email.inboxIds,
        inboxes.map((inbox) => ({
          id: inbox.id,
          email: inbox.email_address,
          label: inbox.email_address,
          kind: 'user',
        }))
      ),
    };
  if (draft.type === 'document-or-file')
    state.task = {
      ...draft.task,
      createdBy: resolvePeople(draft.task.createdBy),
    };
  if (draft.type === 'task')
    state.task = {
      ...draft.task,
      assignees: resolvePeople(draft.task.assignees),
      createdBy: resolvePeople(draft.task.createdBy),
    };
  return {
    state,
    draft,
    unresolved: [...new Set(unresolved)],
    unresolvedPeople: [...new Set(unresolvedPeople)],
  };
}

/** The draft's whole search as its Search for field shows it. */
export type SearchDraftText = {
  text: string;
  /** What the text's tokens stand for, by id: a DM, a tag. */
  bindings: SearchOperatorBinding[];
  /** The names that hold the search: people, channels and inboxes. */
  unresolved: string[];
  /**
   * The operators naming a person the model extracted whom no one was matched
   * to (`from:Pat`). An edit that leaves one as it was keeps holding the
   * search: the person didn't type it.
   */
  held: string[];
};

/** The bindings an edited Search for kept, as the draft stores them. */
export function parseSearchBindings(value: string): SearchOperatorBinding[] {
  if (!value) return [];
  try {
    const parsed: unknown = JSON.parse(value);
    return Array.isArray(parsed) ? (parsed as SearchOperatorBinding[]) : [];
  } catch {
    return [];
  }
}

/** The held operators an edited Search for kept, as the draft stores them. */
export function parseSearchHeld(value: string): string[] {
  if (!value) return [];
  try {
    const parsed: unknown = JSON.parse(value);
    return Array.isArray(parsed)
      ? parsed.filter((term): term is string => typeof term === 'string')
      : [];
  } catch {
    return [];
  }
}

/** The held operators `text` still holds, word for word. */
export function searchHeldIn(text: string, held: readonly string[]): string[] {
  const terms = new Set(splitSearchTerms(text));
  return held.filter((term) => terms.has(term));
}

/** An operator term that names a person, and the person it names. */
type SearchPersonNamed = { term: string; value: string };

const WHOLE_ADDRESS = /^[^@\s]+@[^@\s]+\.[^@\s]+$/;

/**
 * The operators in text that need someone (`assignee:`, `author:`, or
 * `from:` where it names a sender rather than Mail's) and name them other
 * than by `me`: by a name, an address, or an address still being typed.
 */
function searchPeopleOperators(text: string): SearchPersonNamed[] {
  const terms = splitOperatorTerms(text);
  const read = readSearchOperators(terms);
  const types = read.groups
    .filter((group) => group.name === 'type')
    .flatMap((group) =>
      group.values.flatMap((value): SearchOperatorType[] => {
        if (value.kind === 'type') return [value.type];
        return value.kind === 'file-type' ? ['doc'] : [];
      })
    );
  // As the reader decides, `from:` names a sender or organizer once it reads
  // it, or while the other operators leave channels, calls or calendar events
  // to search, with or without a `type:`; a `type:` naming email keeps it
  // Mail's, which takes a name.
  const reached = searchOperatorIndexes(
    readSearchOperators(terms.filter((term) => !/^-?from:/i.test(term)))
  );
  const senders =
    !types.includes('email') &&
    (read.groups.some((group) => group.name === 'from') ||
      reached.includes('channels') ||
      reached.includes('calls') ||
      reached.includes('calendar'));
  return terms.flatMap((term) => {
    const parsed = /^-?(from|assignee|author):(.+)$/i.exec(term);
    if (!parsed) return [];
    const name = (parsed[1] ?? '').toLowerCase();
    const value = (parsed[2] ?? '').replaceAll('"', '');
    if (value.toLowerCase() === 'me') return [];
    if (name === 'from' && !senders) return [];
    return [{ term, value }];
  });
}

/** The people text names other than by a whole address. */
function searchPeopleNamed(text: string): SearchPersonNamed[] {
  return searchPeopleOperators(text).filter(
    ({ value }) => !WHOLE_ADDRESS.test(value)
  );
}

/**
 * The people typed text names that hold its search: an address still being
 * typed (`assignee:pat@`). A typed name searches for the people it names in
 * the directory, as the search service resolves it.
 */
export function unresolvedSearchPeople(text: string): string[] {
  return searchPeopleNamed(text).flatMap(({ value }) =>
    value.includes('@') ? [value] : []
  );
}

/**
 * Whether the text names a sender or speaker that nothing searches for: the
 * feed can't check who sent a message or spoke on a call, and the service is
 * asked about a sender only where it can list their messages or calls.
 * Operators that share no kind of item find nothing whatever word joins
 * them, and Search says why.
 */
export function searchNeedsWord(
  text: string,
  bindings: readonly SearchOperatorBinding[] = []
): boolean {
  const parts = searchQueryParts(text, bindings);
  return (
    !parts.serviceText.trim() &&
    parts.read.groups.some((group) => group.name === 'from') &&
    !searchOperatorsApart(parts.read)
  );
}

/**
 * The draft's whole search as Search for shows it. Until the field is
 * edited, its extracted filters are written as operators before its words,
 * tags and channels bound to the ids picked so a DM or an emoji-only tag
 * still narrows it; an edit makes that text, and its bindings, the search.
 */
export function searchDraftText(
  fields: Pick<InputFields, 'query' | 'searchFilters' | 'searchBindings'> &
    Partial<Pick<InputFields, 'searchHeld'>>,
  lookups: {
    people: RecipientChoices;
    channels: Recipient[];
    inboxes: { id: string; email_address: string }[];
    names: SearchFilterNames;
  }
): SearchDraftText {
  if (!fields.searchFilters) {
    // A person the model extracted that an edit left as it was still holds.
    const kept = parseSearchHeld(fields.searchHeld ?? '');
    const held = searchPeopleOperators(fields.query).filter(({ term }) =>
      kept.includes(term)
    );
    return {
      text: fields.query,
      bindings: parseSearchBindings(fields.searchBindings),
      unresolved: [
        ...new Set([
          ...unresolvedSearchPeople(fields.query),
          ...held.map(({ value }) => value),
        ]),
      ],
      held: held.map(({ term }) => term),
    };
  }
  const filters = resolveSearchFilters(
    fields.searchFilters,
    lookups.people,
    lookups.channels,
    lookups.inboxes,
    lookups.names.userId
  );
  const operators = searchFiltersOperatorText(filters.state, lookups.names);
  // A name no channel or inbox was matched to is written as typed, standing
  // for no id.
  const unmatched = new Set(filters.unresolved);
  const text = [operators.text, fields.query.trim()].filter(Boolean).join(' ');
  // Every person the text names other than by `me` or an address is one the
  // directory matched to no one or several, or one the model wrote into its
  // words (`from:Pat`), which no lookup asks about: each holds the search.
  const named = searchPeopleNamed(text);
  const unresolved = [
    ...new Set([...filters.unresolved, ...named.map(({ value }) => value)]),
  ];
  const heldPeople = new Set([
    ...filters.unresolvedPeople,
    ...named.map(({ value }) => value),
  ]);
  return {
    text,
    bindings: operators.bindings.filter((binding) => {
      const ids =
        'channelIds' in binding
          ? binding.channelIds
          : 'inboxIds' in binding
            ? binding.inboxIds
            : [];
      return !ids.some((id) => unmatched.has(id));
    }),
    unresolved,
    // An address the directory doesn't know holds through edits too; a
    // channel or inbox nothing matched never holds a person.
    held: searchPeopleOperators(text).flatMap(({ term, value }) =>
      heldPeople.has(value) ? [term] : []
    ),
  };
}
