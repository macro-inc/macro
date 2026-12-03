/**
 * Secrets masked out of what the agent sees and records: a token on a page
 * it looks at (a Slack app's settings show its tokens), in what a script
 * returns, in a log line or on a span. Best effort: known token shapes are
 * masked with their prefix kept as a hint (`xoxb-…[redacted 57 chars]`), and
 * any other long, random-looking string is masked whole. UUIDs, hashes and
 * other hex ids (unless a secret's label is before them on the line), words
 * and identifiers, a URL up to its query, and a data URL's base64 stay, so a
 * page's snapshot is still readable and its links still work. A token of a
 * shape not listed here that is all one case, in a URL's path, or shorter
 * than `shortestRandom`, gets through.
 *
 * Every pattern is linear: no nested quantifier, and each starts on a
 * boundary the scan checks with a lookbehind. Masking is idempotent: a mask
 * is never masked again.
 */

/** A value with its secrets masked, and how many were. */
export type Masked<Value> = { readonly value: Value; readonly count: number };

/** The shortest string masked only for looking random. */
export const shortestRandom = 24;

/** Mixed-case strings below this Shannon entropy (bits per character) read as words. */
const mixedEntropy = 3.5;

/**
 * Mixed-case strings with more of their letters than this in words (three
 * lower case letters after an optional capital, or four capitals) read as
 * identifiers (`useFeatureFlagEnabledForTeam2024`). About 2% of random
 * 24-character strings read so too, and get through.
 */
const mostWordShare = 0.7;

/** Hex strings below this read as repeats or counters. */
const hexEntropy = 3;

/** How far back on its line a hex string's label may be (`Signing Secret …`). */
const labelReach = 80;

/** Words that make the hex string after them a secret rather than an id. */
const secretLabel = /secret|token|password|passwd|credential|signature|key/i;

const ellipsis = '…';

const masked = (hint: string, secret: string): string =>
  `${hint}${ellipsis}[redacted ${secret.length} chars]`;

/** A data URL's payload, which is an image or a file, never a token: kept as is. */
const dataUrl =
  'data:[A-Za-z0-9.+/-]+(?:;[A-Za-z0-9=.+-]+)*;base64,[A-Za-z0-9+/=]*';

/**
 * Where a token may start: not in the middle of a word or a token, nor
 * right after a backslash, but right after an escape (`\n`) in JSON text.
 */
const startAfter = (characters: string): string =>
  // The backslash goes first: a `-` closing `characters` must stay last.
  `(?:(?<![\\\\${characters}])|(?<=\\\\[nrtbf]))`;

const start = startAfter('A-Za-z0-9_');

/** Whether text holds a digit, or both upper and lower case letters. */
const notProse = (text: string): boolean =>
  /[0-9]/.test(text) || (/[a-z]/.test(text) && /[A-Z]/.test(text));

/** Whether text holds upper case, lower case and a digit. */
const mixed = (text: string): boolean =>
  /[a-z]/.test(text) && /[A-Z]/.test(text) && /[0-9]/.test(text);

/**
 * Known token shapes: the part kept as a hint (`hint`, one capture group)
 * and the rest, which is masked. A more specific prefix comes before the
 * one it starts with (`sk-ant-` before `sk-`): the first that matches wins.
 * No secret starts with the ellipsis a mask starts with, so a mask is never
 * masked again. Stripe's publishable `pk_` keys and object ids are public,
 * so they stay (`publicIds`).
 */
const knownShapes: readonly {
  readonly hint: string;
  readonly secret: string;
  /** A check on the masked part, where the shape alone matches ordinary text too. */
  readonly holds?: (secret: string) => boolean;
}[] = [
  {
    hint: '-----BEGIN [A-Z0-9 ]{0,40}PRIVATE KEY-----',
    // To its end line, or when it was cut, to the next block or the end of
    // the text: never past another block, so many cut ones stay linear.
    secret: `(?!${ellipsis})[\\s\\S]*?(?:-----END [A-Z0-9 ]{0,40}PRIVATE KEY-----|(?=-----BEGIN )|$)`,
  },
  {
    hint: '[Bb]earer\\s+',
    secret: '[A-Za-z0-9._~+/-]{16,}=*',
    // `bearer` begins prose too (`bearer access_token_documentation`).
    holds: notProse,
  },
  {
    hint: 'eyJ',
    secret: '[A-Za-z0-9_-]{8,}\\.eyJ[A-Za-z0-9_-]{8,}\\.[A-Za-z0-9_-]*',
  },
  {
    hint: 'https://hooks\\.slack\\.com/services/',
    secret: '[A-Za-z0-9/]{20,}',
  },
  { hint: 'xox[abeprs]-', secret: '[A-Za-z0-9-]{10,}' },
  { hint: 'xapp-', secret: '[A-Za-z0-9-]{10,}' },
  { hint: 'sk-ant-', secret: '[A-Za-z0-9_-]{20,}' },
  { hint: 'sk-proj-', secret: '[A-Za-z0-9_-]{20,}' },
  {
    hint: 'sk-',
    secret: '[A-Za-z0-9_-]{20,}',
    // `sk-` starts ordinary names too (`sk-loading-spinner-2-wide-variant`).
    holds: mixed,
  },
  { hint: '(?:sk|rk)_(?:live|test)_', secret: '[A-Za-z0-9]{10,}' },
  { hint: 'whsec_', secret: '[A-Za-z0-9]{20,}' },
  { hint: 'gh[opsur]_', secret: '[A-Za-z0-9]{30,}' },
  { hint: 'github_pat_', secret: '[A-Za-z0-9_]{20,}' },
  { hint: 'glpat-', secret: '[A-Za-z0-9_-]{20,}' },
  { hint: '(?:AKIA|ASIA)', secret: '[A-Z0-9]{16}(?![A-Za-z0-9])' },
  { hint: 'AIza', secret: '[A-Za-z0-9_-]{35}' },
  { hint: 'npm_', secret: '[A-Za-z0-9]{36}' },
  { hint: 'pypi-', secret: '[A-Za-z0-9_-]{50,}' },
  { hint: 'hf_', secret: '[A-Za-z0-9]{30,}' },
];

const knownPattern = new RegExp(
  [
    `(${dataUrl})`,
    ...knownShapes.map(({ hint, secret }) => `${start}(${hint})(${secret})`),
  ].join('|'),
  'g'
);

const tokenCharacter = 'A-Za-z0-9_+/-';

/**
 * A URL up to its query: its path names pages (a document's id), so it
 * stays whole and works; the query, where tokens go, is scanned. The
 * scheme is bounded, so a long dotted run isn't rescanned from each letter.
 */
const urlToQuery = '[a-z][a-z0-9+.-]{0,31}://[^\\s?#"\'<>()\\[\\]{}|\\\\^`]*';

/** A run of token characters long enough to be a secret, with base64's padding. */
const randomPattern = new RegExp(
  `(${dataUrl}|${urlToQuery})|${startAfter(tokenCharacter)}[${tokenCharacter}]{${shortestRandom},}={0,2}`,
  'g'
);

/** Ids that are random but public: Stripe's publishable keys and object ids. */
const publicIds =
  /^(?:pk_(?:live|test)|acct|ch|cus|evt|in|pi|pm|po|price|prod|re|seti|sub|txn)_/;

/**
 * `text` with each match of `pattern` (global) replaced by what `replace`
 * returns, or kept when it returns undefined; and how many secrets the
 * replacements masked.
 */
const replaceMatches = (
  text: string,
  pattern: RegExp,
  replace: (match: RegExpExecArray) => Masked<string> | undefined
): Masked<string> => {
  const parts: string[] = [];
  let count = 0;
  let from = 0;
  pattern.lastIndex = 0;

  for (
    let match = pattern.exec(text);
    match !== null;
    match = pattern.exec(text)
  ) {
    const replacement = replace(match);
    if (replacement === undefined) continue;
    parts.push(text.slice(from, match.index), replacement.value);
    from = match.index + match[0].length;
    count += replacement.count;
  }

  if (count === 0) return { value: text, count };
  parts.push(text.slice(from));
  return { value: parts.join(''), count };
};

/** Bits per character, from how often each character occurs. */
export const entropy = (text: string): number => {
  const counts = new Map<string, number>();
  for (const character of text)
    counts.set(character, (counts.get(character) ?? 0) + 1);
  let bits = 0;
  for (const count of counts.values()) {
    const share = count / text.length;
    bits -= share * Math.log2(share);
  }
  return bits;
};

/** The share of `text`'s letters in words: high in identifiers, low in random strings. */
const wordShare = (text: string): number => {
  const letters = text.match(/[A-Za-z]/g)?.length ?? 0;
  const inWords = (text.match(/[A-Z]?[a-z]{3,}|[A-Z]{4,}/g) ?? []).join(
    ''
  ).length;
  return letters === 0 ? 0 : inWords / letters;
};

/**
 * What one piece of a token (no `/` in it) looks like: `random` (upper
 * case, lower case and digits mixed, with high entropy and few words),
 * `hex` (one case of hex digits and letters, never a UUID, which has
 * dashes), or neither.
 */
const kindOf = (piece: string): 'random' | 'hex' | undefined => {
  const bare = piece.replace(/=+$/, '');
  if (bare.length < shortestRandom) return undefined;

  if (/^[0-9a-fA-F_-]+$/.test(bare)) {
    const hex =
      (/^[0-9a-f]+$/.test(bare) || /^[0-9A-F]+$/.test(bare)) &&
      /[0-9]/.test(bare) &&
      /[a-fA-F]/.test(bare) &&
      entropy(bare) >= hexEntropy;
    return hex ? 'hex' : undefined;
  }

  const random =
    mixed(bare) &&
    entropy(bare) >= mixedEntropy &&
    wordShare(bare) <= mostWordShare;
  return random ? 'random' : undefined;
};

/** Whether a secret's label (`Signing Secret`, `api_key=`) is shortly before `at`, on its line. */
const labelled = (text: string, at: number): boolean => {
  const before = text.slice(Math.max(0, at - labelReach), at);
  const line = before.slice(before.lastIndexOf('\n') + 1);
  return secretLabel.test(line);
};

/**
 * A run of token characters at `at` in `text`, with its secret pieces
 * masked and counted: a random one always, hex (a hash, an object id or a
 * secret) only after a secret's label, on the line or in `labelledAll`. A
 * run with `/` in it is a path more often than base64: each piece between
 * the slashes is judged on its own, and the whole run is masked only when
 * it reads as base64 (a `+` or `=` padding, not starting at a `/`).
 */
const maskRun = (
  run: string,
  text: string,
  at: number,
  labelledAll: boolean
): Masked<string> | undefined => {
  if (publicIds.test(run)) return undefined;
  const secret = (piece: string): boolean => {
    const kind = kindOf(piece);
    return (
      kind === 'random' ||
      (kind === 'hex' && (labelledAll || labelled(text, at)))
    );
  };

  if (!run.includes('/'))
    return secret(run) ? { value: masked('', run), count: 1 } : undefined;

  const pieces = run.split('/');
  const count = pieces.filter(secret).length;
  if (count > 0)
    return {
      value: pieces
        .map((piece) => (secret(piece) ? masked('', piece) : piece))
        .join('/'),
      count,
    };

  const base64 =
    !run.startsWith('/') &&
    (run.includes('+') || run.endsWith('=')) &&
    kindOf(run.replaceAll('/', '')) === 'random';
  return base64 ? { value: masked('', run), count: 1 } : undefined;
};

/**
 * `text` with the secrets in it masked: known token shapes first, then
 * random-looking strings. `label` names what the text is (an object's key,
 * `api_key`): when it is a secret's label, hex in the text is masked too.
 */
export const maskSecrets = (text: string, label = ''): Masked<string> => {
  const labelledAll = secretLabel.test(label);
  const known = replaceMatches(text, knownPattern, (match) => {
    // Group 1 is a data URL; then each shape is a pair: its hint, its secret.
    if (match[1] !== undefined) return undefined;
    for (const [index, shape] of knownShapes.entries()) {
      const hint = match[2 + index * 2];
      const secret = match[3 + index * 2];
      if (hint === undefined || secret === undefined) continue;
      if (shape.holds !== undefined && !shape.holds(secret)) return undefined;
      return { value: masked(hint, secret), count: 1 };
    }
    return undefined;
  });

  const random = replaceMatches(known.value, randomPattern, (match) =>
    match[1] === undefined
      ? maskRun(match[0], known.value, match.index, labelledAll)
      : undefined
  );

  return { value: random.value, count: known.count + random.count };
};

const mediaTypes: readonly unknown[] = ['image', 'document', 'audio'];

/** Fields that hold a media block's bytes, which are no text and would break masked. */
const mediaData: readonly string[] = ['data', 'base64'];

/** A media block's child that carries its bytes: `{ type: 'image', source: { data } }`. */
const byteCarriers: readonly string[] = ['source', 'file'];

/** An image, a PDF or a sound in a tool's result: `{ type: 'image', ... }`, or a `base64` field. */
const isMedia = (object: object): boolean =>
  ('type' in object && mediaTypes.includes(object.type)) || 'base64' in object;

/**
 * `value` masked, through arrays and plain objects. `label` is the key it
 * sits under, which can make hex in it a secret. `holdsBytes` says the
 * object is a media block or its byte-carrying child, whose `data` or
 * `base64` string is kept; anything else under a media block is masked.
 */
const maskWithin = (
  value: unknown,
  label: string,
  holdsBytes: boolean
): Masked<unknown> => {
  if (typeof value === 'string') return maskSecrets(value, label);

  if (Array.isArray(value)) {
    const items = value.map((item) => maskWithin(item, label, false));
    return {
      value: items.map((item) => item.value),
      count: items.reduce((sum, item) => sum + item.count, 0),
    };
  }

  if (typeof value !== 'object' || value === null) return { value, count: 0 };
  const prototype: unknown = Object.getPrototypeOf(value);
  if (prototype !== Object.prototype && prototype !== null)
    return { value, count: 0 };

  const media = holdsBytes || isMedia(value);
  const entries = Object.entries(value).map(([key, item]) => {
    const keep = media && mediaData.includes(key) && typeof item === 'string';
    const carrier = media && byteCarriers.includes(key);
    return [
      key,
      keep ? { value: item, count: 0 } : maskWithin(item, key, carrier),
    ] as const;
  });
  return {
    value: Object.fromEntries(entries.map(([key, item]) => [key, item.value])),
    count: entries.reduce((sum, [, item]) => sum + item.count, 0),
  };
};

/**
 * `value` with every string in it masked (`maskSecrets`), through arrays and
 * plain objects; keys, numbers, a media block's bytes (`isMedia`) and other
 * objects are kept as they are. For a tool's result, which is parsed JSON.
 */
export const maskSecretsIn = (value: unknown): Masked<unknown> =>
  maskWithin(value, '', false);

/**
 * `value` as its JSON would read back, with the secrets in its strings
 * masked: for a log entry or what a script returned, which may hold objects
 * other than plain ones (a `URL`, an instant), masked as their JSON.
 */
export const maskSecretsInJson = (value: unknown): Masked<unknown> => {
  const text = JSON.stringify(value) ?? 'null';
  const parsed: unknown = JSON.parse(text);
  return maskSecretsIn(parsed);
};

/**
 * `value` as JSON text, with the secrets in its strings masked. Masking the
 * strings, not the text, finds a token whatever escapes are around it.
 */
export const maskedJson = (value: unknown): Masked<string> => {
  const masked = maskSecretsInJson(value);
  return { value: JSON.stringify(masked.value), count: masked.count };
};
