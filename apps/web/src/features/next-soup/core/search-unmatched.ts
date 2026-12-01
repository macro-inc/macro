import {
  isPhraseQuote,
  nameAsTyped,
} from '@app/components/view-shell/search-terms';
import { match } from 'ts-pattern';
import {
  asSearchValue,
  type SearchOperatorValues,
} from './search-operator-completions';
import type { SearchOperatorLookup } from './search-operator-filters';
import {
  isUnfinishedSearchOperator,
  readSearchOperators,
  type SearchOperatorBinding,
  type SearchOperatorName,
  searchQueryParts,
  splitSearchTerms,
} from './search-operators';

type NamedKind = 'tag' | 'channel' | 'inbox';

/**
 * Which operator of a search that found nothing names nothing, so its empty
 * state can say so rather than suggest the words were wrong.
 */
export type UnmatchedSearchOperator = {
  kind: NamedKind | 'person';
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

type Token = { term: string; start: number; end: number };

/** The search's tokens, split by whitespace outside phrase quotes, in place. */
function tokensOf(text: string): Token[] {
  const tokens: Token[] = [];
  let start = -1;
  let inQuotes = false;
  const close = (end: number) => {
    const term =
      start < 0 ? undefined : splitSearchTerms(text.slice(start, end))[0];
    if (term !== undefined) tokens.push({ term, start, end });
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

/** A name operator's value, when `term` names something `lookup` can't reach. */
function unreachedName(
  term: string,
  lookup: SearchOperatorLookup
): { kind: NamedKind; name: string } | undefined {
  for (const group of readSearchOperators([term]).groups) {
    const kind = NAMED_KINDS[group.name];
    if (!kind) continue;
    const reach = match(kind)
      .with('tag', () => lookup.tags)
      .with('channel', () => lookup.channels)
      .with('inbox', () => lookup.inboxes)
      .exhaustive();
    for (const value of group.values) {
      if (value.kind === 'name' && reach(value.name).length === 0) {
        return { kind, name: value.name };
      }
    }
  }
  return undefined;
}

/**
 * The first operator in `text` that names nothing: a tag, channel or inbox
 * no name reaches, or a person or inbox written by a name rather than an
 * address, which the search leaves out. Tokens bound to ids name what they
 * stand for, and a value on its way to `me` names nothing yet.
 */
export function unmatchedSearchOperator(
  text: string,
  lookup: SearchOperatorLookup,
  bindings: readonly SearchOperatorBinding[] = []
): UnmatchedSearchOperator | undefined {
  const bound = new Set(
    bindings.map(
      (binding) => splitSearchTerms(binding.token)[0] ?? binding.token
    )
  );
  for (const { term, start, end } of tokensOf(text)) {
    if (bound.has(term)) continue;
    const named = unreachedName(term, lookup);
    if (named) return { ...named, start, end };
    const value = ADDRESS_VALUE.exec(term);
    if (!value || !isUnfinishedSearchOperator(term)) continue;
    const name = value[2] ?? '';
    if ('me'.startsWith(name.toLowerCase())) continue;
    const kind = value[1]?.toLowerCase() === 'inbox' ? 'inbox' : 'person';
    return { kind, name, start, end };
  }
  return undefined;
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
 * beside them, and an operator still being typed names nothing yet.
 */
export type SearchWait = 'left-out' | 'unfinished';

/** Why `text`, which the Search view leaves unsent, waits. */
export function searchWaitReason(
  text: string,
  bindings: readonly SearchOperatorBinding[]
): SearchWait {
  return searchQueryParts(text, bindings).waitsForWord
    ? 'left-out'
    : 'unfinished';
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
    .with('inbox', () => {
      const inbox = closestName(unmatched.name, values.inboxes);
      if (!inbox) return undefined;
      return { label: inbox, insert: `inbox:${inbox}` };
    })
    .with('person', () => {
      const person = values.people[0];
      if (!person) return undefined;
      const operator = token.split(':')[0]?.toLowerCase();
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
