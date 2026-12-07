import { createHash } from 'node:crypto';

const BASE32 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
const MIN_KEY_LENGTH = 4;

/** Base32 (uppercase) of the SHA-256 of `text`. */
function digest(text: string): string {
  let bits = 0;
  let value = 0;
  let out = '';
  for (const byte of createHash('sha256').update(text).digest()) {
    value = (value << 8) | byte;
    bits += 8;
    while (bits >= 5) {
      out += BASE32[(value >>> (bits - 5)) & 31];
      bits -= 5;
    }
  }
  return out;
}

/**
 * One key per original: the shortest common prefix length (at least 4) of
 * their hashes at which every key is distinct and none already appears in
 * `content`. A repeated original hashes with its occurrence number, so every
 * key is unique. Deterministic, so unmask rebuilds the same keys.
 */
export function assignKeys(originals: string[], content = ''): string[] {
  const seen = new Map<string, number>();
  const hashes = originals.map((original) => {
    const count = seen.get(original) ?? 0;
    seen.set(original, count + 1);
    return digest(count ? `${original}\u0000${count}` : original);
  });
  const upper = content.toUpperCase();
  for (let length = MIN_KEY_LENGTH; ; length++) {
    const keys = hashes.map((hash) => hash.slice(0, length));
    if (
      new Set(keys).size === keys.length &&
      keys.every((key) => !upper.includes(`ZQ${key}`))
    )
      return keys;
  }
}

/** The text key a model sees. */
export const textKey = (key: string) => `<ZQ${key}/>`;

/**
 * Every spelling of a key a model may write back (`<ZQAB12/>`, `<zqab12 />`,
 * `<ZQAB12></ZQAB12>`), with the key in group 1.
 */
export const KEY_SPELLINGS =
  /<\s*zq([a-z2-7]+)\s*\/?\s*>(?:\s*<\/\s*zq\1\s*>)?/gi;

/**
 * Rewrites each spelling of a key in `known` with `write(key)`, leaving
 * anything else, including keys never sent, as written.
 */
export function rewriteKeys(
  text: string,
  known: ReadonlySet<string>,
  write: (key: string, offset: number, spelling: string) => string
): string {
  return text.replace(KEY_SPELLINGS, (spelling, key: string, offset: number) =>
    known.has(key.toUpperCase())
      ? write(key.toUpperCase(), offset, spelling)
      : spelling
  );
}

/** Joins blocks into parts of at most `max` characters; a bigger block goes alone. */
export function splitParts(
  blocks: string[],
  max: number,
  separator: string
): string[] {
  const parts: string[] = [];
  let current: string | undefined;
  for (const block of blocks) {
    if (current === undefined) current = block;
    else if (current.length + separator.length + block.length <= max)
      current += separator + block;
    else {
      parts.push(current);
      current = block;
    }
  }
  if (current !== undefined) parts.push(current);
  return parts;
}
