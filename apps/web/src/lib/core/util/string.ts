/** truncates a string to a given length
 * if the string required truncation, it will append an ellipsis
 * @param str - the string to truncate
 * @param maxLength - the maximum length of the string
 * @returns the truncated string
 *
 * @example
 * truncate('Hello World', 10); // 'Hello...'
 */
export function truncateString(str: string, maxLength: number) {
  if (str.length <= maxLength) return str;
  return str.slice(0, maxLength) + '...';
}

const DEFAULT_LABEL_MAX_CHARS = 30;

/**
 * Truncates a display label to a max character count, appending a single
 * ellipsis character (`…`). Used for chip labels, display names, and other
 * UI labels where character-based truncation is preferred over CSS truncation.
 */
export function truncateLabel(raw: string, max = DEFAULT_LABEL_MAX_CHARS) {
  return raw.length > max ? `${raw.slice(0, max)}…` : raw;
}

let encoder: TextEncoder;
/**
 * Encodes a string to UTF-8 bytes
 * @param text - the string to encode
 * @returns the UTF-8 encoded bytes
 */
export function utf8Encode(text: string) {
  if (!encoder) encoder = new TextEncoder();
  return encoder.encode(text);
}

let decoder: TextDecoder;
/**
 * Decodes a array buffer to a string
 */
export function bufToString(buf: ArrayBuffer) {
  if (!decoder) decoder = new TextDecoder();
  return decoder.decode(buf);
}

/**
 * Pluralize a string if the `length` is great than 1
 */
export function plural(singular: string, length: number, suffix = 's') {
  if (!singular.length) return singular;

  if (length === 1) return singular;

  return `${singular}${suffix}`;
}

/** Formats an integer as an English ordinal, such as `1st` or `23rd`. */
export function formatOrdinal(value: number) {
  const integer = Math.trunc(value);
  const absolute = Math.abs(integer);
  const tens = absolute % 100;
  const suffix =
    tens >= 11 && tens <= 13
      ? 'th'
      : absolute % 10 === 1
        ? 'st'
        : absolute % 10 === 2
          ? 'nd'
          : absolute % 10 === 3
            ? 'rd'
            : 'th';

  return `${integer < 0 ? '-' : ''}${absolute}${suffix}`;
}

/**
 * Regex pattern to match emoji-only strings.
 * Uses alternation to match:
 * - Extended pictographic characters (most emojis)
 * - Emoji presentation characters
 * - Variation selectors (\uFE0F)
 * - Zero-width joiners (\u200D) for composite emojis (e.g., family emoji)
 * - Whitespace
 */
const EMOJI_ONLY_REGEX =
  /^(?:\p{Extended_Pictographic}|\p{Emoji_Presentation}|\uFE0F|\u200D|\s)+$/u;

/**
 * Checks if a string contains only emoji characters (and whitespace).
 * Returns true for messages like "🎉", "👍👍👍", "🎊 🎉", etc.
 * Returns false for messages with any text, links, or other content.
 *
 * @param text - the string to check
 * @returns true if the string contains only emojis (and whitespace)
 *
 * @example
 * isEmojiOnly('🎉'); // true
 * isEmojiOnly('👨‍👩‍👧‍👦'); // true (family emoji)
 * isEmojiOnly('Hello 👋'); // false
 * isEmojiOnly(''); // false
 */
export function isEmojiOnly(text: string): boolean {
  const trimmed = text.trim();
  if (trimmed.length === 0) return false;
  return EMOJI_ONLY_REGEX.test(trimmed);
}

/** Whether `token`'s characters appear in `text` in order, with gaps allowed. */
export function isCharacterSubsequence(token: string, text: string) {
  let position = 0;
  for (const character of token) {
    const next = text.indexOf(character, position);
    if (next === -1) return false;
    position = next + character.length;
  }
  return true;
}

/** Split as the cache's `SearchQuery` splits: at Unicode white space and
 * commas. */
export const queryTokens = (query: string) =>
  query
    .toLowerCase()
    .split(/[\p{White_Space},]+/u)
    .filter(Boolean);

/** Whether every query token appears in `text` as an ordered character
 * subsequence, case-insensitively. Whitespace and commas separate tokens. */
export function matchesTokenSubsequences(text: string, query: string) {
  const tokens = queryTokens(query);
  if (tokens.length === 0) return !query.trim();

  const haystack = text.toLowerCase();
  return tokens.every((token) => isCharacterSubsequence(token, haystack));
}

const NON_ASCII_ALPHANUMERIC = /[\p{Alphabetic}\p{Number}]/u;
const LETTERS_AND_DIGITS = /^[\p{Alphabetic}\p{Number}]+$/u;

function isAlphanumeric(codePoint: number) {
  if (codePoint < 128)
    return (
      (codePoint >= 48 && codePoint <= 57) ||
      (codePoint >= 65 && codePoint <= 90) ||
      (codePoint >= 97 && codePoint <= 122)
    );
  return NON_ASCII_ALPHANUMERIC.test(String.fromCodePoint(codePoint));
}

/** Arabic harakat and Hebrew points, as `subsequence_match`'s
 * `is_pointing_mark` lists them. Writing leaves them out at will, so a run
 * skips them in the text and in the typed word alike. */
function isPointingMark(codePoint: number) {
  if (codePoint < 0x0591 || codePoint > 0x06ed) return false;
  return (
    codePoint <= 0x05bd ||
    codePoint === 0x05bf ||
    codePoint === 0x05c1 ||
    codePoint === 0x05c2 ||
    codePoint === 0x05c4 ||
    codePoint === 0x05c5 ||
    codePoint === 0x05c7 ||
    (codePoint >= 0x0610 && codePoint <= 0x061a) ||
    (codePoint >= 0x064b && codePoint <= 0x065f) ||
    codePoint === 0x0670 ||
    (codePoint >= 0x06d6 && codePoint <= 0x06dc) ||
    (codePoint >= 0x06df && codePoint <= 0x06e4) ||
    codePoint === 0x06e7 ||
    codePoint === 0x06e8 ||
    (codePoint >= 0x06ea && codePoint <= 0x06ed)
  );
}

const POINTING_MARKS =
  /[\u0591-\u05BD\u05BF\u05C1\u05C2\u05C4\u05C5\u05C7\u0610-\u061A\u064B-\u065F\u0670\u06D6-\u06DC\u06DF-\u06E4\u06E7\u06E8\u06EA-\u06ED]/g;

/** The code point ending just before UTF-16 offset `at`. */
function codePointBefore(text: string, at: number) {
  const low = text.charCodeAt(at - 1);
  if (at >= 2 && low >= 0xdc00 && low <= 0xdfff)
    return text.codePointAt(at - 2) ?? low;
  return low;
}

/** Whether `letters` run from `start` on, skipping separators and pointing
 * marks. */
function runsFrom(text: string, start: number, letters: string) {
  let at = start;
  let wanted = 0;
  while (wanted < letters.length) {
    const letter = text.codePointAt(at);
    if (letter === undefined) return false;
    at += letter > 0xffff ? 2 : 1;
    if (!isAlphanumeric(letter) || isPointingMark(letter)) continue;
    const next = letters.codePointAt(wanted) ?? -1;
    if (letter !== next) return false;
    wanted += next > 0xffff ? 2 : 1;
  }
  return true;
}

let checkedToken = '';
let checkedTokenLetters = '';
/** A token's letters without pointing marks, or empty when it holds anything
 * but letters and digits. A ranking pass asks for every row, so the last
 * answer is kept. */
function runLetters(token: string) {
  if (token !== checkedToken) {
    checkedToken = token;
    checkedTokenLetters = LETTERS_AND_DIGITS.test(token)
      ? token.replace(POINTING_MARKS, '')
      : '';
  }
  return checkedTokenLetters;
}

/** Written before a domain's last label in search text: a typed word never
 * starts in that label, so `com` doesn't match every `.com` address, while
 * `acme` and `acme.com` still do. `TOP_LEVEL_MARK` in the subsequence_match
 * crate is the same character. */
export const TOP_LEVEL_MARK = '\u2060';

/** `domain` with `TOP_LEVEL_MARK` before its last label, unchanged when it has
 * a single label. Mirrors `mark_top_level_label`. */
export function markTopLevelLabel(domain: string) {
  const dot = domain.lastIndexOf('.');
  if (dot < 0) return domain;
  return `${domain.slice(0, dot + 1)}${TOP_LEVEL_MARK}${domain.slice(dot + 1)}`;
}

/** Whether UTF-16 offset `at` falls inside a marked last label: a mark comes
 * after the word's start and before `at`. */
function inTopLevelLabel(text: string, at: number) {
  for (let index = at - 1; index >= 0; index -= 1) {
    const character = text[index];
    if (character === TOP_LEVEL_MARK) return true;
    if (/\s/.test(character)) return false;
  }
  return false;
}

/** Whether `token` runs across a mark: its part through one of its dots ends
 * just before a mark, and the rest follows the mark. */
function runsAcrossTopLevelMark(text: string, token: string) {
  if (!token.includes('.')) return false;
  for (
    let mark = text.indexOf(TOP_LEVEL_MARK);
    mark >= 0;
    mark = text.indexOf(TOP_LEVEL_MARK, mark + 1)
  ) {
    for (
      let dot = token.indexOf('.');
      dot >= 0;
      dot = token.indexOf('.', dot + 1)
    ) {
      const head = token.slice(0, dot + 1);
      const rest = token.slice(dot + 1);
      if (
        text.slice(0, mark).endsWith(head) &&
        text.startsWith(rest, mark + TOP_LEVEL_MARK.length)
      )
        return true;
    }
  }
  return false;
}

/** Whether `token` occurs in `text` where a run may start: anywhere but inside
 * a marked last label, or across the mark for a token holding a dot. */
function occursAsRun(text: string, token: string) {
  for (
    let start = text.indexOf(token);
    start >= 0;
    start = text.indexOf(token, start + 1)
  ) {
    if (!inTopLevelLabel(text, start)) return true;
  }
  return runsAcrossTopLevelMark(text, token);
}

/** Whether `token`, letters and digits only, is the start of `text`'s words
 * from some word on, joined without their separators. Only word starts
 * holding the token's first character are walked; a marked last label starts
 * none. */
function runsAcrossWords(text: string, token: string) {
  const letters = runLetters(token);
  if (!letters) return false;
  const first = String.fromCodePoint(letters.codePointAt(0) ?? 0);
  for (
    let start = text.indexOf(first);
    start >= 0;
    start = text.indexOf(first, start + 1)
  ) {
    const before = start === 0 ? undefined : codePointBefore(text, start);
    const startsWord =
      before === undefined ||
      (!isAlphanumeric(before) && before !== TOP_LEVEL_MARK.codePointAt(0));
    if (startsWord && runsFrom(text, start, letters)) return true;
  }
  return false;
}

/** Whether lowercase `token` occurs in lowercase `text` as an unbroken run:
 * whole, or run on across the following words from a word's start, their
 * separators skipped (`userzero` in "user zero"). Letters spread out
 * otherwise don't count. Mirrors `holds_run` in the subsequence_match crate. */
export function holdsTokenRun(text: string, token: string) {
  return occursAsRun(text, token) || runsAcrossWords(text, token);
}

/** Whether every query token appears in `text` as an unbroken run
 * (`holdsTokenRun`), case-insensitively. Whitespace and commas separate
 * tokens. Mirrors the Quick Access cache search (`SearchQuery::matches` in
 * cache_core/src/search.rs). */
export function matchesTokenRuns(text: string, query: string) {
  const tokens = queryTokens(query);
  if (tokens.length === 0) return !query.trim();

  const haystack = text.toLowerCase();
  return tokens.every((token) => holdsTokenRun(haystack, token));
}
