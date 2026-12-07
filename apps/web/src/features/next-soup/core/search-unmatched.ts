import {
  isPhraseQuote,
  nameAsTyped,
} from '@app/components/view-shell/search-terms';
import { match } from 'ts-pattern';
import {
  asSearchValue,
  type SearchOperatorValues,
} from './search-operator-completions';
import {
  type SearchOperatorLookup,
  searchOperatorKnownNames,
} from './search-operator-filters';
import {
  distinctPersonNames,
  isUnfinishedSearchOperator,
  joinKnownNames,
  MAX_PERSON_NAMES,
  reachesEmail,
  readerTerm,
  readSearchOperators,
  type SearchOperatorBinding,
  type SearchOperatorGroup,
  type SearchOperatorName,
  type SearchOperators,
  type SearchOperatorValue,
  searchOperatorIndexes,
  searchQueryParts,
  splitSearchTerms,
} from './search-operators';

type NamedKind = 'tag' | 'channel' | 'inbox';

/**
 * Which operator of a search that found nothing names nothing, so its empty
 * state can say so rather than suggest the words were wrong.
 */
export type UnmatchedSearchOperator = {
  /** `channel-or-label`: an `in:` without `#`, which names either. */
  kind: NamedKind | 'channel-or-label' | 'person';
  /** The name as typed. */
  name: string;
  /** Where its token sits in the search, for a fix to write over. */
  start: number;
  end: number;
};

/** The operators whose values name a tag, channel or inbox. */
const NAMED_KINDS: Partial<Record<SearchOperatorName, NamedKind>> = {
  tag: 'tag',
  in: 'channel',
  inbox: 'inbox',
};

/** The value typed after an operator that waits for a whole address. */
const ADDRESS_VALUE = /^(assignee|author|inbox):(.+)$/i;

type Token = { token: string; term: string; start: number; end: number };

/** The search's tokens, split by whitespace outside phrase quotes, in place. */
function tokensOf(text: string): Token[] {
  const tokens: Token[] = [];
  let start = -1;
  let inQuotes = false;
  const close = (end: number) => {
    const token = start < 0 ? '' : text.slice(start, end);
    const term = start < 0 ? undefined : splitSearchTerms(token)[0];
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
  return tokens;
}

/** The kind of name a group's operator takes, and what reaches it. */
function namedKind(
  group: SearchOperatorGroup,
  lookup: SearchOperatorLookup
): { kind: NamedKind; reach: (name: string) => unknown[] } | undefined {
  const kind = NAMED_KINDS[group.name];
  if (!kind) return undefined;
  const reach = match(kind)
    .with('tag', () => lookup.tags)
    .with('channel', () => lookup.channels)
    .with('inbox', () => lookup.inboxes)
    .exhaustive();
  return { kind, reach };
}

/**
 * Which of `tokens` each group was read from, as the reader keeps a group's
 * terms together and the groups in order.
 */
function groupTokens(
  tokens: readonly Token[],
  groups: readonly SearchOperatorGroup[]
): Token[][] {
  let from = 0;
  return groups.map((group) => {
    for (let at = from; at + group.terms.length <= tokens.length; at++) {
      if (
        group.terms.every((term, offset) => {
          const token = tokens[at + offset];
          return (
            token !== undefined && readerTerm(token.token, token.term) === term
          );
        })
      ) {
        from = at + group.terms.length;
        return tokens.slice(at, from);
      }
    }
    return [];
  });
}

/** Whether `term`, read on its own, names the person by `name`. */
const namesPersonAlone = (term: string, name: string) =>
  readSearchOperators([term]).groups.some((group) =>
    group.values.some((value) => personName(value) === name)
  );

/** Whether `term`, read on its own, names `name`. */
const namesAlone = (term: string, name: string) =>
  readSearchOperators([term]).groups.some((group) =>
    group.values.some(
      (value) =>
        (value.kind === 'name' || value.kind === 'channel-or-label') &&
        value.name.toLowerCase() === name.toLowerCase()
    )
  );

/**
 * Whether an `in:` without `#` names nothing: no channel, no tag, and no
 * mail label once the labels and tags are known. The service reads such a
 * name as a label in the caller's inboxes or one of their tags.
 */
const namesNoChannelOrLabel = (name: string, lookup: SearchOperatorLookup) => {
  const labels = lookup.labels?.(name);
  return (
    labels !== undefined &&
    labels.length === 0 &&
    lookup.pending?.('tag') !== true &&
    lookup.tags(name).length === 0 &&
    lookup.channels(name).length === 0
  );
};

/**
 * The kind of name a value names nothing of, if it is a name that reaches
 * nothing: `in:` without `#` names a channel or a mail label.
 */
function missingNameKind(
  value: SearchOperatorValue,
  named: { kind: NamedKind; reach: (name: string) => unknown[] },
  lookup: SearchOperatorLookup
): UnmatchedSearchOperator['kind'] | undefined {
  if (value.kind === 'channel-or-label') {
    return namesNoChannelOrLabel(value.name, lookup)
      ? 'channel-or-label'
      : undefined;
  }
  if (value.kind !== 'name') return undefined;
  return named.reach(value.name).length === 0 ? named.kind : undefined;
}

/** `text` read as the search reads it, with the tokens it was read from. */
function readQueryTokens(
  text: string,
  lookup: SearchOperatorLookup,
  bindings: readonly SearchOperatorBinding[]
) {
  // A tag or channel the lookup knows by a name of several words reads whole,
  // as the search reads it.
  const tokens = joinKnownNames(
    text,
    tokensOf(text),
    searchOperatorKnownNames(lookup),
    bindings
  );
  const read = readSearchOperators(
    tokens.map(({ token, term }) => readerTerm(token, term)),
    true,
    bindings
  );
  return { tokens, read };
}

/** The name a person operator's value gives, if it gives one. */
const personName = (value: SearchOperatorValue) =>
  value.kind === 'person' && 'name' in value.person
    ? value.person.name
    : undefined;

/**
 * The groups of `read` whose people's names the directory alone answers for.
 * A sender in a search that reaches mail also meets mail by the From's own
 * name, external senders included, so the directory can't say it's missing.
 */
function groupsNamingPeople(read: SearchOperators) {
  const searchesMail = searchOperatorIndexes(read).includes('email');
  return read.groups.map((group) =>
    group.name === 'from' && searchesMail && reachesEmail(group)
      ? { ...group, values: [] }
      : group
  );
}

/** A person's name on its way to `me`, which names nobody yet. */
const becomingMe = (name: string) => 'me'.startsWith(name);

/**
 * The people's names `text` gives after `from:`, `assignee:` or `author:`
 * that the directory answers for, each once, with or without a word beside
 * them and as many as the search resolves: what its empty state asks the
 * people resolver about.
 */
export function searchPersonNames(
  text: string,
  lookup: SearchOperatorLookup,
  bindings: readonly SearchOperatorBinding[] = []
): string[] {
  const { read } = readQueryTokens(text, lookup, bindings);
  return distinctPersonNames({ ...read, groups: groupsNamingPeople(read) })
    .filter((name) => !becomingMe(name))
    .slice(0, MAX_PERSON_NAMES);
}

/**
 * The first operator in `text` that names nothing: a tag, channel or inbox
 * no name reaches, a person's name `lookup.people` names nobody by, or an
 * address still being typed, which the search leaves out. The query is read
 * whole, as the search reads it (with `type:email`, `in:#` names a label, not
 * a channel), and tokens bound to ids name what they stand for. A person on
 * their way to `me` names nothing yet, nor does a name whose people are still
 * being asked; an inbox has no `me`.
 */
export function unmatchedSearchOperator(
  text: string,
  lookup: SearchOperatorLookup,
  bindings: readonly SearchOperatorBinding[] = []
): UnmatchedSearchOperator | undefined {
  const { tokens, read } = readQueryTokens(text, lookup, bindings);
  const found: UnmatchedSearchOperator[] = [];
  const tokensOfGroups = groupTokens(tokens, read.groups);
  // A kind whose names are still loading can't yet tell a missing name from
  // one not loaded: say nothing about it until it has.
  const loading = (kind: NamedKind) => lookup.pending?.(kind) === true;
  for (const [index, group] of read.groups.entries()) {
    const named = namedKind(group, lookup);
    if (!named || loading(named.kind)) continue;
    for (const value of group.values) {
      const kind = missingNameKind(value, named, lookup);
      if (!kind || !('name' in value)) continue;
      const token = tokensOfGroups[index]?.find(({ term }) =>
        namesAlone(term, value.name)
      );
      if (token) {
        found.push({
          kind,
          name: value.name,
          start: token.start,
          end: token.end,
        });
        break;
      }
    }
  }
  for (const [index, group] of groupsNamingPeople(read).entries()) {
    for (const value of group.values) {
      const name = personName(value);
      if (name === undefined || becomingMe(name)) continue;
      // Undefined while the name's people are being asked.
      if (lookup.people?.(name)?.length !== 0) continue;
      const token = tokensOfGroups[index]?.find(({ term }) =>
        namesPersonAlone(term, name)
      );
      if (!token) continue;
      const raw = text.slice(token.start, token.end);
      found.push({
        kind: 'person',
        name: nameAsTyped(raw.slice(raw.indexOf(':') + 1)),
        start: token.start,
        end: token.end,
      });
      break;
    }
  }
  const bound = new Set(
    bindings.map(
      (binding) => splitSearchTerms(binding.token)[0] ?? binding.token
    )
  );
  for (const { token, term, start, end } of tokens) {
    if (bound.has(term)) continue;
    const value = ADDRESS_VALUE.exec(readerTerm(token, term));
    if (!value) continue;
    const name = value[2] ?? '';
    // A person by name reads as a name; one still being typed waits for its
    // address.
    if (!isUnfinishedSearchOperator(term)) continue;
    const kind = value[1]?.toLowerCase() === 'inbox' ? 'inbox' : 'person';
    if (kind === 'person' && !name.includes('@')) continue;
    if (kind === 'inbox' && loading('inbox')) continue;
    found.push({ kind, name, start, end });
    break;
  }
  return found.sort((a, b) => a.start - b.start)[0];
}

/** Edits between `a` and `b`, by character: added, taken away or changed. */
function editDistance(a: string, b: string): number {
  const from = [...a];
  const to = [...b];
  let previous = Array.from({ length: to.length + 1 }, (_, index) => index);
  for (const [i, charA] of from.entries()) {
    const current = [i + 1];
    for (const [j, charB] of to.entries()) {
      current.push(
        Math.min(
          (previous[j + 1] ?? 0) + 1,
          (current[j] ?? 0) + 1,
          (previous[j] ?? 0) + (charA === charB ? 0 : 1)
        )
      );
    }
    previous = current;
  }
  return previous[to.length] ?? 0;
}

/** The shortest typed name offered a known name that only holds it. */
const MIN_HELD_LENGTH = 3;

/**
 * The known name closest to what was typed: one that starts with it, then
 * one that holds it, then one a few letters away (one in four); none when
 * nothing is near.
 */
export function closestName(
  typed: string,
  names: readonly string[]
): string | undefined {
  const wanted = typed.toLowerCase();
  const length = [...wanted].length;
  if (!length) return undefined;
  const lower = (name: string) => name.toLowerCase();
  const starts = names.find((name) => lower(name).startsWith(wanted));
  if (starts) return starts;
  // A letter or two inside a longer name is too loose to offer.
  if (length >= MIN_HELD_LENGTH) {
    const holds = names.find((name) => lower(name).includes(wanted));
    if (holds) return holds;
  }
  const allowed = Math.max(1, Math.floor(length / 4));
  let best: { name: string; distance: number } | undefined;
  for (const name of names) {
    if (Math.abs([...name].length - length) > allowed) continue;
    const distance = editDistance(wanted, lower(name));
    if (distance <= allowed && (!best || distance < best.distance)) {
      best = { name, distance };
    }
  }
  return best?.name;
}

/**
 * Why a typed search goes unsent: words a minus leaves out need a word
 * beside them, a search by sender needs a word to search for (only where
 * the service refuses a sender alone: one from before it listed what a
 * sender sent), and an operator still being typed names nothing yet.
 */
export type SearchWait = 'left-out' | 'sender' | 'unfinished';

/**
 * Why `text`, which the Search view leaves unsent, waits. A tag or channel
 * `lookup` knows by a name of several words reads whole, as the search reads
 * it, so the rest of its name is no word to search for.
 */
export function searchWaitReason(
  text: string,
  bindings: readonly SearchOperatorBinding[],
  lookup?: SearchOperatorLookup
): SearchWait {
  const parts = searchQueryParts(
    text,
    bindings,
    undefined,
    lookup ? searchOperatorKnownNames(lookup) : undefined
  );
  if (parts.waitsForWord) return 'left-out';
  if (parts.read.groups.some((group) => group.name === 'from')) return 'sender';
  return 'unfinished';
}

/** The search with an unmatched operator's name changed for a known one. */
export type SearchOperatorFix = {
  /** The known name, as the field's suggestions show it. */
  label: string;
  text: string;
};

/**
 * The search `text` would be with `unmatched` naming the closest known tag,
 * channel or inbox, or the best match among `values.people`, which the
 * caller looks up by the typed name; none when nothing is close.
 */
export function searchOperatorFix(
  text: string,
  unmatched: UnmatchedSearchOperator,
  values: SearchOperatorValues
): SearchOperatorFix | undefined {
  const token = text.slice(unmatched.start, unmatched.end);
  const fix = match(unmatched.kind)
    .with('tag', () => {
      const tag = closestName(unmatched.name, values.tags.map(nameAsTyped));
      if (!tag) return undefined;
      return { label: tag, insert: `tag:${asSearchValue(tag)}` };
    })
    .with('channel', () => {
      const names = values.channels.map((channel) => nameAsTyped(channel.name));
      const name = closestName(unmatched.name, names);
      if (!name) return undefined;
      return { label: `#${name}`, insert: `in:#${asSearchValue(name)}` };
    })
    .with('channel-or-label', () => {
      // Only what the search reaches: channels when it lists them, labels
      // and tags when it searches mail.
      const reaches = searchOperatorIndexes(searchQueryParts(text).read);
      const channels = reaches.includes('channels')
        ? values.channels.map((channel) => nameAsTyped(channel.name))
        : [];
      // A label or tag reaches mail, which `in:` without `#` keeps; it
      // reaches a channel of the same name too.
      const labels = reaches.includes('email')
        ? [...(values.labels ?? []), ...values.tags.map(nameAsTyped)]
        : [];
      const name = closestName(unmatched.name, [...channels, ...labels]);
      if (!name) return undefined;
      const label = labels.find(
        (candidate) => candidate.toLowerCase() === name.toLowerCase()
      );
      if (label) return { label, insert: `in:${asSearchValue(label)}` };
      return { label: `#${name}`, insert: `in:#${asSearchValue(name)}` };
    })
    .with('inbox', () => {
      const inbox = closestName(unmatched.name, values.inboxes);
      if (!inbox) return undefined;
      return { label: inbox, insert: `inbox:${inbox}` };
    })
    .with('person', () => {
      const person = values.people[0];
      if (!person) return undefined;
      // A token quoted whole (`"author:pine"`) opens with its quote.
      const operator = token.split(':')[0]?.replace(/^\W+/, '').toLowerCase();
      return {
        label: person.name ?? person.email,
        insert: `${operator}:${person.email}`,
      };
    })
    .exhaustive();
  if (!fix) return undefined;
  return {
    label: fix.label,
    text:
      text.slice(0, unmatched.start) + fix.insert + text.slice(unmatched.end),
  };
}
