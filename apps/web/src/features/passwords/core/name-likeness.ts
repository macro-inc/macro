/**
 * How much a search resembles an item's name and URL, as the vault's own
 * search judges it (pg_trgm in `crates/passwords/passwords/outbound`): trigrams of
 * each word, padded as pg_trgm pads them, compared over the run of words in the text
 * that the search resembles most. A typo ("gogle") or a longer search around
 * a name ("google acct") resembles "Google" past `RESEMBLANCE`.
 */
export const RESEMBLANCE = 0.5;

const words = (text: string): string[] =>
  text
    .toLocaleLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);

const trigramsOf = (wordList: readonly string[]): Set<string> => {
  const trigrams = new Set<string>();
  for (const word of wordList) {
    const padded = `  ${word} `;
    for (let index = 0; index + 3 <= padded.length; index += 1)
      trigrams.add(padded.slice(index, index + 3));
  }
  return trigrams;
};

const similarity = (left: Set<string>, right: Set<string>): number => {
  if (left.size === 0 || right.size === 0) return 0;
  let shared = 0;
  for (const trigram of left) if (right.has(trigram)) shared += 1;
  return shared / (left.size + right.size - shared);
};

/** 0 to 1: the best match of `search` against any run of words in `text`. */
export function nameLikeness(search: string, text: string): number {
  const searchWords = words(search);
  const textWords = words(text);
  const searchTrigrams = trigramsOf(searchWords);
  // Runs up to one word longer than the search: a longer run only dilutes it.
  const longest = Math.min(textWords.length, searchWords.length + 1);
  let best = 0;
  for (let start = 0; start < textWords.length; start += 1)
    for (
      let length = 1;
      length <= longest && start + length <= textWords.length;
      length += 1
    )
      best = Math.max(
        best,
        similarity(
          searchTrigrams,
          trigramsOf(textWords.slice(start, start + length))
        )
      );
  return best;
}
