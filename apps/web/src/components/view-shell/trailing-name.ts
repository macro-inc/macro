import {
  foldName,
  nameMatchRank,
  startsWordsOf,
} from '@core/util/name-match-score';
import { isPhraseQuote } from './search-terms';

/**
 * What a search field reads as a person's name typed at its end, and the
 * people it names. The Search field and Mail's both offer the people a typed
 * name stands for, by the same rules.
 */

/** Most words of a name read at the end of the field. */
const MAX_NAME_WORDS = 3;

/**
 * Fewest characters of the last word before people are looked up: each word
 * typed looks people up, so a short one would on almost every search.
 */
const MIN_LAST_WORD_LENGTH = 3;

/** A word of a name: letters, marks and digits, with apostrophes, dots and hyphens. */
const NAME_WORD = String.raw`[\p{L}\p{N}][\p{L}\p{M}\p{N}'’.-]*`;

/** Whether `text` is one word of a name. */
export function isNameWord(text: string): boolean {
  return new RegExp(`^${NAME_WORD}$`, 'u').test(text);
}

/** The last `count` words of `text`, each a name word, or undefined. */
function trailingWords(text: string, count: number): string | undefined {
  if (count < 1) return undefined;
  const pattern = new RegExp(
    String.raw`(?<=^|\s)${NAME_WORD}(?:\s+${NAME_WORD}){${count - 1}}$`,
    'u'
  );
  return pattern.exec(text)?.[0];
}

/**
 * The words at the end of `text` that could be someone's name ("pine martin",
 * "gab test3"), up to three, as typed; undefined when the field ends in a
 * space, an operator, or a last word too short to look people up by.
 */
export function nameWordsAtEnd(text: string): string[] | undefined {
  // Words inside an open phrase quote belong to the phrase.
  if ([...text].filter(isPhraseQuote).length % 2 === 1) return undefined;
  for (let count = MAX_NAME_WORDS; count >= 1; count--) {
    const words = trailingWords(text, count)?.split(/\s+/);
    if (!words) continue;
    const last = words.at(-1) ?? '';
    if (last.length < MIN_LAST_WORD_LENGTH) return undefined;
    if (!/\p{L}/u.test(last)) return undefined;
    return words;
  }
  return undefined;
}

/**
 * The last `count` words of `text` exactly as typed, spaces included, for a
 * row that replaces the name it matched.
 */
export function nameTextAtEnd(text: string, count: number): string {
  return trailingWords(text, count) ?? '';
}

/**
 * The people `words` name: those with a name word starting with each of the
 * most trailing words that any of them match, whole-name matches first, then
 * in the order given. `count` is how many trailing words they match, 0 when
 * none does.
 */
export function peopleNamedBy<P extends { name?: string }>(
  people: readonly P[],
  words: readonly string[]
): { people: P[]; count: number } {
  // Accents and apostrophes are folded on both sides, so `jose` names José.
  const name = (person: P) => foldName(person.name ?? '');
  for (let count = words.length; count >= 1; count--) {
    const typed = foldName(words.slice(-count).join(' '));
    const named = people.filter(
      (person) => !!person.name && startsWordsOf(name(person), typed)
    );
    if (named.length === 0) continue;
    const whole = named.filter(
      (person) => nameMatchRank(name(person), typed) === 2
    );
    return {
      people: [...whole, ...named.filter((person) => !whole.includes(person))],
      count,
    };
  }
  return { people: [], count: 0 };
}
