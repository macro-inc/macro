import { match } from 'ts-pattern';
import { z } from 'zod';
import shapesJson from './shapes.json';

/**
 * Secrets masked out of what the agent sees and records: a token on a page
 * it looks at (a Slack app's settings show its tokens), in what a script
 * returns, in a log line, on a span or in a committed transcript. Best
 * effort: known token shapes are masked with their prefix kept as a hint
 * (`xoxb-…[redacted 57 chars]`), any other long, random-looking string is
 * masked whole, and secrets known by value become `…[redacted NAME]`. UUIDs,
 * hashes and other hex ids (unless a secret's label is before them on the
 * line), words and identifiers, a URL up to its query, and a data URL's
 * base64 stay, so a page's snapshot is still readable and its links still
 * work.
 *
 * This is `crates/platform/auth/secret_masking`'s algorithm over a copy of its table
 * (`shapes.json`, held equal by `test/redaction.test.ts`); both run the
 * crate's `fixtures.json`. Change the table there, then copy it here. Every
 * scan is linear, and masking is idempotent: a mask is never masked again.
 */

/** A value with its secrets masked, and how many were. */
export type Masked<Value> = { readonly value: Value; readonly count: number };

/** A secret known by its value, masked wherever it appears. */
export type KnownSecret = {
  /** What the secret is called (`SLACK_TOKEN`), shown in its mask. */
  readonly name?: string;
  readonly value: string;
};

/** What masking a text needs besides the text. */
export type MaskOptions = {
  /** What the text is (an object's key, `api_key`): a secret's label makes hex in it a secret. */
  readonly label?: string;
  /** Secrets known by value, masked first. */
  readonly known?: readonly KnownSecret[];
  /**
   * The shortest known value masked; the table's `known.shortest` unless
   * the values are exactly what the teammate handed over (a TOTP code).
   */
  readonly shortestKnown?: number;
};

const table = z
  .object({
    shapes: z.array(
      z
        .object({
          kind: z.string(),
          hint: z.string(),
          secret: z.discriminatedUnion('type', [
            z.object({ type: z.literal('pattern'), pattern: z.string() }),
            z.object({
              type: z.literal('block'),
              until: z.string(),
              stopBefore: z.string(),
            }),
          ]),
          caseInsensitive: z.boolean().optional(),
          startsInWord: z.boolean().optional(),
          holds: z.enum(['notProse', 'mixed']).optional(),
          followedBy: z.enum(['wordEnd', 'at', 'notMask']).optional(),
        })
        .strict()
    ),
    longestMatch: z.number(),
    dataUrl: z.string(),
    publicIds: z.string(),
    random: z
      .object({
        shortest: z.number(),
        mixedEntropy: z.number(),
        mostWordShare: z.number(),
        hexEntropy: z.number(),
        labelReach: z.number(),
        secretLabel: z.string(),
        urlToQuery: z.string(),
      })
      .strict(),
    known: z.object({ shortest: z.number() }).strict(),
  })
  .strict()
  .parse(shapesJson);

/** The shortest string masked only for looking random. */
export const shortestRandom = table.random.shortest;

/** What every mask starts with. No secret starts with it, so a mask is never masked again. */
const maskStart = '…[redacted';

/** The character a mask starts with, which no shape's secret holds. */
const ellipsis = '…';

const masked = (hint: string, secret: string): string =>
  `${hint}${maskStart} ${secret.length} chars]`;

/** Whether text holds a digit, or both upper and lower case letters. */
const notProse = (text: string): boolean =>
  /[0-9]/.test(text) || (/[a-z]/.test(text) && /[A-Z]/.test(text));

/** Whether text holds upper case, lower case and a digit. */
const mixed = (text: string): boolean =>
  /[a-z]/.test(text) && /[A-Z]/.test(text) && /[0-9]/.test(text);

/**
 * Each shape's hint, anchored (sticky) where a hint was found, and its
 * secret, anchored right after the hint; or, for a block, the block's end.
 */
const shapes = table.shapes.map((shape) => {
  // `u` everywhere, so quantifiers count characters and case folds as in Rust.
  const flags = shape.caseInsensitive === true ? 'iyu' : 'yu';
  if (new RegExp(`^(?:${shape.hint})$`, flags.replace('y', '')).test(''))
    throw new Error(`${shape.kind}'s hint matches nothing`);
  return {
    ...shape,
    hint: new RegExp(shape.hint, flags),
    secret:
      shape.secret.type === 'pattern'
        ? {
            type: 'pattern' as const,
            pattern: new RegExp(shape.secret.pattern, flags),
          }
        : { ...shape.secret, until: new RegExp(shape.secret.until, 'u') },
  };
});

/** Where a shape or a data URL may start: any hint, regardless of case, so none is missed. */
const candidates = new RegExp(
  [table.dataUrl, ...table.shapes.map(({ hint }) => hint)]
    .map((hint) => `(?:${hint})`)
    .join('|'),
  'giu'
);

const dataUrl = new RegExp(table.dataUrl, 'yu');

/** A data URL or a URL up to its query: kept whole, so a page's links still work. */
const keptRuns = new RegExp(
  `${table.dataUrl}|${table.random.urlToQuery}`,
  'gu'
);

/** Ids that are random but public: Stripe's publishable keys and object ids. */
const publicIds = new RegExp(table.publicIds, 'u');

/** Words that make the hex string after them a secret rather than an id. */
const secretLabel = new RegExp(table.random.secretLabel, 'iu');

const isWord = (character: string | undefined): boolean =>
  character !== undefined && /[A-Za-z0-9_]/.test(character);

const isToken = (character: string | undefined): boolean =>
  character !== undefined && /[A-Za-z0-9_+/-]/.test(character);

/**
 * Whether a shape or a token may start at `at`: not in the middle of a word
 * or a token (`inside`), nor right after a backslash, but right after an
 * escape (`\n`) in JSON text.
 */
const startsAt = (
  text: string,
  at: number,
  inside: (character: string | undefined) => boolean
): boolean => {
  if (at === 0) return true;
  const before = text[at - 1];
  if (!inside(before) && before !== '\\') return true;
  return text[at - 2] === '\\' && /[nrtbf]/.test(before ?? '');
};

/**
 * A shape's match at `at`: the hint's length and the secret's. A pattern
 * shape is matched in `window`, the text from `at` on, `longestMatch` long,
 * so a scan stays linear however often a `holds` check fails.
 */
const found = (
  shape: (typeof shapes)[number],
  text: string,
  at: number,
  window: string
): { readonly hint: number; readonly secret: number } | undefined => {
  const block = shape.secret.type === 'block';
  shape.hint.lastIndex = block ? at : 0;
  const hinted = shape.hint.exec(block ? text : window);
  if (hinted === null) return undefined;
  const hint = hinted[0].length;

  const secret = match(shape.secret)
    .with({ type: 'pattern' }, ({ pattern }) => {
      pattern.lastIndex = hint;
      const windowed = pattern.exec(window)?.[0];
      if (windowed === undefined) return undefined;
      // A secret that would run past the window goes on to its end once it
      // is known to be one, so a long one is masked whole.
      const reachedEnd =
        hint + windowed.length === window.length &&
        at + window.length < text.length;
      if (!reachedEnd || !holds(shape, windowed)) return windowed.length;
      pattern.lastIndex = at + hint;
      return pattern.exec(text)?.[0].length;
    })
    .with({ type: 'block' }, ({ until, stopBefore }) => {
      const body = at + hint;
      // A block already masked is not masked again.
      if (text.startsWith(ellipsis, body)) return undefined;
      // Up to the next block at most, so many cut blocks stay linear.
      const next = text.indexOf(stopBefore, body);
      const stop = next === -1 ? text.length : next;
      const end = until.exec(text.slice(body, stop));
      return end === null ? stop - body : end.index + end[0].length;
    })
    .exhaustive();
  if (secret === undefined || secret === 0) return undefined;

  const after = at + hint + secret;
  const followed = match(shape.followedBy)
    .with(undefined, () => true)
    .with('wordEnd', () => !/[A-Za-z0-9]/.test(text[after] ?? ''))
    .with('at', () => text[after] === '@')
    .with('notMask', () => !text.startsWith(ellipsis, after))
    .exhaustive();
  return followed ? { hint, secret } : undefined;
};

const holds = (shape: (typeof shapes)[number], secret: string): boolean =>
  match(shape.holds)
    .with(undefined, () => true)
    .with('notProse', () => notProse(secret))
    .with('mixed', () => mixed(secret))
    .exhaustive();

/** The text from `at` on, `longestMatch` long, never ending in half a character. */
const windowAt = (text: string, at: number): string => {
  const window = text.slice(at, at + table.longestMatch);
  const last = window.charCodeAt(window.length - 1);
  const halfCharacter = last >= 0xd800 && last <= 0xdbff;
  return halfCharacter ? window.slice(0, -1) : window;
};

/**
 * The first shape, in the table's order, that matches at `at`; only those
 * that may start in a word unless `starts`.
 */
const firstShape = (text: string, at: number, starts: boolean) => {
  const window = windowAt(text, at);
  for (const shape of shapes) {
    if (!starts && shape.startsInWord !== true) continue;
    const result = found(shape, text, at, window);
    if (result !== undefined) return { shape, found: result };
  }
  return undefined;
};

type Replacement = {
  readonly from: number;
  readonly to: number;
  readonly value: string;
  readonly count: number;
};

const replaced = (
  text: string,
  replacements: readonly Replacement[]
): Masked<string> => {
  if (replacements.length === 0) return { value: text, count: 0 };
  const parts: string[] = [];
  let from = 0;
  let count = 0;
  for (const replacement of replacements) {
    parts.push(text.slice(from, replacement.from), replacement.value);
    from = replacement.to;
    count += replacement.count;
  }
  parts.push(text.slice(from));
  return { value: parts.join(''), count };
};

/**
 * The secrets of the shapes in `text` from `from` on, in order, each with its
 * mask. `maskEnd` is where a mask ends in the text masked again, which is a
 * start too.
 */
const findShapes = (
  text: string,
  from: number,
  maskEnd: number | undefined
): Replacement[] => {
  const replacements: Replacement[] = [];
  let lastMaskEnd = maskEnd;
  candidates.lastIndex = from;

  for (
    let candidate = candidates.exec(text);
    candidate !== null;
    candidate = candidates.exec(text)
  ) {
    const at = candidate.index;
    // A data URL inside a token is part of the token, as the random scan reads it.
    dataUrl.lastIndex = at;
    if (startsAt(text, at, isToken) && dataUrl.exec(text) !== null) {
      candidates.lastIndex = dataUrl.lastIndex;
      continue;
    }

    // Right after a mask is a start too, as it is when this text is masked again.
    const afterMask = lastMaskEnd === at;
    const matched = firstShape(
      text,
      at,
      afterMask || startsAt(text, at, isWord)
    );
    if (matched === undefined) {
      candidates.lastIndex = at + 1;
      continue;
    }

    const secretFrom = at + matched.found.hint;
    const end = secretFrom + matched.found.secret;
    const secret = text.slice(secretFrom, end);
    if (!holds(matched.shape, secret)) {
      // The secret's text is scanned on, as it is once what follows in it
      // was masked, when this text is masked again.
      candidates.lastIndex = secretFrom;
      continue;
    }

    replacements.push(...hintShapes(text, at, secretFrom, end, afterMask));
    replacements.push({
      from: secretFrom,
      to: end,
      value: masked('', secret),
      count: 1,
    });
    lastMaskEnd = end;
    candidates.lastIndex = end;
  }

  return replacements;
};

/**
 * The secrets of the shapes in the hint from `at` to `secretFrom`, found as
 * a scan of the masked text finds them, once the shape's secret is a mask and
 * the shape no longer matches there: in the hint followed by that mask, after
 * the characters `startsAt` reads before it.
 */
const hintShapes = (
  text: string,
  at: number,
  secretFrom: number,
  end: number,
  afterMask: boolean
): Replacement[] => {
  const from = Math.max(0, at - 2);
  const hintEnd = secretFrom - from;
  const local =
    text.slice(from, secretFrom) + masked('', text.slice(secretFrom, end));
  // No secret holds a mask's start, so none runs on into the mask.
  return findShapes(local, at - from, afterMask ? at - from : undefined)
    .filter((found) => found.to <= hintEnd)
    .map((found) => ({
      ...found,
      from: found.from + from,
      to: found.to + from,
    }));
};

/**
 * Known token shapes, each keeping its hint. The scan walks the places a
 * hint could start. At each: a data URL that doesn't start inside a token
 * is skipped whole; a place inside a word or a token is passed by; otherwise
 * the shapes are tried there, anchored, in the table's order, and the first
 * that matches is masked, or, when its `holds` check fails, the scan goes on
 * after its hint. A masked shape's hint is kept, so it is scanned too, as the
 * masked text is (a token in a URL's scheme, a key in a private key's label).
 * Right after a mask counts as a start, so masking the masked text again
 * finds nothing new. `crates/platform/auth/secret_masking` walks the same
 * way.
 */
const maskShapes = (text: string): Masked<string> =>
  replaced(text, findShapes(text, 0, undefined));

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

/**
 * The share of `text`'s letters in words (three lower case letters after an
 * optional capital, or four capitals): high in identifiers
 * (`useFeatureFlagEnabledForTeam2024`), low in random strings.
 */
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
  if (bare.length < table.random.shortest) return undefined;

  if (/^[0-9a-fA-F_-]+$/.test(bare)) {
    const hex =
      (/^[0-9a-f]+$/.test(bare) || /^[0-9A-F]+$/.test(bare)) &&
      /[0-9]/.test(bare) &&
      /[a-fA-F]/.test(bare) &&
      entropy(bare) >= table.random.hexEntropy;
    return hex ? 'hex' : undefined;
  }

  const random =
    mixed(bare) &&
    entropy(bare) >= table.random.mixedEntropy &&
    wordShare(bare) <= table.random.mostWordShare;
  return random ? 'random' : undefined;
};

/** Whether a secret's label (`Signing Secret`, `api_key=`) is shortly before `at`, on its line. */
const labelled = (text: string, at: number): boolean => {
  const before = text.slice(Math.max(0, at - table.random.labelReach), at);
  const line = before.slice(before.lastIndexOf('\n') + 1);
  return secretLabel.test(line);
};

/**
 * A run of token characters at `at` in `text`, with its secret pieces
 * masked and counted: a random one always, hex (a hash, an object id or a
 * secret) only after a secret's label, on the line or in `labelledAll`. A
 * run with `/` in it is a path more often than base64: each piece between
 * the slashes is judged on its own, and the whole run is masked only when
 * it reads as base64 (a `+` or `=` padding, not starting at a `/`). Once a
 * piece is masked, the pieces before it are a run of their own, as when the
 * text is masked again, and are judged as one.
 */
const maskRun = (
  run: string,
  text: string,
  at: number,
  labelledAll: boolean
): Masked<string> | undefined => {
  // Stripe's public ids are random but no secret; each piece is judged.
  const secret = (piece: string): boolean => {
    if (publicIds.test(piece)) return false;
    const kind = kindOf(piece);
    return (
      kind === 'random' ||
      (kind === 'hex' && (labelledAll || labelled(text, at)))
    );
  };
  const base64 = (whole: string): boolean =>
    !whole.startsWith('/') &&
    !publicIds.test(whole) &&
    (whole.includes('+') || whole.endsWith('=')) &&
    kindOf(whole.replaceAll('/', '')) === 'random';

  if (!run.includes('/'))
    return secret(run) ? { value: masked('', run), count: 1 } : undefined;

  const pieces = run.split('/');
  const secrets = pieces.map(secret);
  const firstSecret = secrets.indexOf(true);
  if (firstSecret === -1)
    return base64(run) ? { value: masked('', run), count: 1 } : undefined;
  const maskedPieces = pieces.map((piece, index) =>
    secrets[index] === true ? masked('', piece) : piece
  );
  const count = secrets.filter((isSecret) => isSecret).length;

  // The pieces before the first secret one, with the `/` after them, end at
  // its mask: a run of their own when the text is masked again.
  const head = run.slice(
    0,
    pieces
      .slice(0, firstSecret)
      .reduce((length, piece) => length + piece.length + 1, 0)
  );
  if (head.length >= table.random.shortest && base64(head))
    return {
      value: masked('', head) + maskedPieces.slice(firstSecret).join('/'),
      count: count + 1,
    };
  return { value: maskedPieces.join('/'), count };
};

/**
 * The first run of token characters at least `random.shortest` long that
 * starts at or after `from` where a token may start, with up to two `=` of
 * padding.
 */
const nextToken = (
  text: string,
  from: number
): { readonly from: number; readonly to: number } | undefined => {
  let at = from;
  while (at < text.length) {
    if (!isToken(text[at])) {
      at += 1;
      continue;
    }

    let runEnd = at;
    while (runEnd < text.length && isToken(text[runEnd])) runEnd += 1;
    // Inside a run only a JSON escape's end (`\n` then the token) can start one.
    let start = at;
    while (start < runEnd && !startsAt(text, start, isToken)) start += 1;
    if (start < runEnd && runEnd - start >= table.random.shortest) {
      let to = runEnd;
      while (to < runEnd + 2 && text[to] === '=') to += 1;
      return { from: start, to };
    }
    at = runEnd;
  }
  return undefined;
};

/**
 * Long, random-looking strings, masked whole with no hint. A data URL or a
 * URL up to its query is skipped whole; where one and a token start at the
 * same place, it wins.
 */
const maskRandom = (text: string, label: string): Masked<string> => {
  const labelledAll = secretLabel.test(label);
  const replacements: Replacement[] = [];
  let cursor = 0;
  keptRuns.lastIndex = 0;
  let kept = keptRuns.exec(text);

  for (
    let run = nextToken(text, cursor);
    run !== undefined;
    run = nextToken(text, cursor)
  ) {
    while (kept !== null && kept.index < cursor) {
      keptRuns.lastIndex = cursor;
      kept = keptRuns.exec(text);
    }
    if (kept !== null && kept.index <= run.from) {
      cursor = kept.index + kept[0].length;
      continue;
    }

    const token = text.slice(run.from, run.to);
    const replacement = maskRun(token, text, run.from, labelledAll);
    if (replacement !== undefined)
      replacements.push({ from: run.from, to: run.to, ...replacement });
    cursor = run.to;
  }

  return replaced(text, replacements);
};

/** `known` without values too short to tell from text, longest first, so a secret containing another is masked whole. */
const prepared = (
  known: readonly KnownSecret[],
  shortest: number
): readonly KnownSecret[] =>
  known
    .filter(({ value }) => value.length >= Math.max(1, shortest))
    .toSorted((a, b) => b.value.length - a.value.length);

/**
 * `text` with every copy of each of `known` masked, as `…[redacted NAME]`,
 * and nothing else: for text masked again once parsed (`maskSecretsIn`).
 */
export const maskKnownSecrets = (
  text: string,
  known: readonly KnownSecret[],
  shortest: number = table.known.shortest
): Masked<string> => {
  let value = text;
  let count = 0;
  for (const secret of prepared(known, shortest)) {
    const pieces = value.split(secret.value);
    if (pieces.length === 1) continue;
    count += pieces.length - 1;
    const name = secret.name === undefined ? '' : ` ${secret.name}`;
    value = pieces.join(`${maskStart}${name}]`);
  }
  return { value, count };
};

/**
 * `text` with the secrets in it masked: the known ones first, then known
 * token shapes, then random-looking strings. `label` names what the text is
 * (an object's key, `api_key`): when it is a secret's label, hex in the text
 * is masked too.
 */
export const maskSecrets = (
  text: string,
  {
    label = '',
    known = [],
    shortestKnown = table.known.shortest,
  }: MaskOptions = {}
): Masked<string> => {
  const byValue = maskKnownSecrets(text, known, shortestKnown);
  const shaped = maskShapes(byValue.value);
  const random = maskRandom(shaped.value, label);
  return {
    value: random.value,
    count: byValue.count + shaped.count + random.count,
  };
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
  if (typeof value === 'string') return maskSecrets(value, { label });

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
