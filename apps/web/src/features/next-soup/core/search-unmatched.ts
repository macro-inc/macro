import { nameAsTyped } from '@app/components/view-shell/search-terms';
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
  searchQueryParts,
  splitSearchTerms,
} from './search-operators';

/**
 * Which operator of a search that found nothing names nothing, so its empty
 * state can say so rather than suggest the words were wrong.
 */
export type UnmatchedSearchOperator = {
  kind: 'tag' | 'channel' | 'inbox' | 'person';
  /** The name as typed. */
  name: string;
  /** The term it was typed in, for a fix to write over. */
  term: string;
};

/** The value typed after an operator that waits for a whole address. */
const ADDRESS_VALUE = /^(assignee|author|inbox):(.+)$/i;

/**
 * The first operator in `text` that names nothing: a tag, channel or inbox
 * no name reaches, or a person or inbox written by a name rather than an
 * address, which the search leaves out.
 */
export function unmatchedSearchOperator(
  text: string,
  lookup: SearchOperatorLookup
): UnmatchedSearchOperator | undefined {
  const terms = splitSearchTerms(text);
  for (const group of readSearchOperators(terms).groups) {
    const named = match(group.name)
      .with('tag', () => ({ kind: 'tag' as const, reach: lookup.tags }))
      .with('in', () => ({ kind: 'channel' as const, reach: lookup.channels }))
      .with('inbox', () => ({ kind: 'inbox' as const, reach: lookup.inboxes }))
      .otherwise(() => undefined);
    if (!named) continue;
    for (const value of group.values) {
      if (value.kind !== 'name' || named.reach(value.name).length > 0) continue;
      const wanted = value.name.toLowerCase();
      const term =
        group.terms.find((typed) => typed.toLowerCase().includes(wanted)) ?? '';
      return { kind: named.kind, name: value.name, term };
    }
  }
  for (const term of terms) {
    const value = ADDRESS_VALUE.exec(term);
    if (!value || !isUnfinishedSearchOperator(term)) continue;
    const kind = value[1]?.toLowerCase() === 'inbox' ? 'inbox' : 'person';
    return { kind, name: value[2] ?? '', term };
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

/**
 * The known name closest to what was typed: one that starts with it, then
 * one that holds it, then one a few letters away; none when nothing is near.
 */
export function closestName(
  typed: string,
  names: readonly string[]
): string | undefined {
  const wanted = typed.toLowerCase();
  if (!wanted) return undefined;
  const lower = (name: string) => name.toLowerCase();
  const starts = names.find((name) => lower(name).startsWith(wanted));
  if (starts) return starts;
  const holds = names.find((name) => lower(name).includes(wanted));
  if (holds) return holds;
  const allowed = Math.max(1, Math.floor([...wanted].length / 4));
  let best: { name: string; distance: number } | undefined;
  for (const name of names) {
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
  if (!unmatched.term || !text.includes(unmatched.term)) return undefined;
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
      const operator = unmatched.term.split(':')[0]?.toLowerCase();
      return {
        label: person.name ?? person.email,
        insert: `${operator}:${person.email}`,
      };
    })
    .exhaustive();
  if (!fix) return undefined;
  return { label: fix.label, text: text.replace(unmatched.term, fix.insert) };
}
