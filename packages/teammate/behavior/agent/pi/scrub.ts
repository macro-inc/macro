/**
 * The scrubber: what a session entry becomes before it is committed. The
 * live session file keeps everything; the committed copy is the same Pi
 * session, one entry per entry, with:
 *
 * 1. every value of a secret this teammate holds replaced by `[secret:<name>]`,
 * 2. anything shaped like a credential (private keys, bearer tokens, JWTs,
 *    provider and GitHub keys, auth and cookie headers) by `[secret:<shape>]`,
 * 3. each image taken out into a blob, named by its sha256, and
 * 4. each text block over 64 KB cut to its first and last 8 KB.
 *
 * It is pure: hashing is given, and the blobs come back to be written.
 */

/** A secret whose value must never be written, by the name it is known by. */
export type KnownSecret = { readonly name: string; readonly value: string };

/** An image taken out of an entry. */
export type Blob = {
  readonly sha256: string;
  readonly mimeType: string;
  /** Its bytes, as the entry had them: base64. */
  readonly base64: string;
};

export type Scrubbed = {
  readonly entry: unknown;
  readonly blobs: readonly Blob[];
  /** How many secrets were replaced. */
  readonly redactions: number;
};

/** Shorter values are too likely to be ordinary text to replace everywhere. */
const shortestSecret = 8;
const textLimit = 64 * 1024;
const keptEnd = 8 * 1024;

/** Credential shapes, each replaced whole by `[secret:<name>]`. */
const shapes: readonly { readonly name: string; readonly pattern: RegExp }[] = [
  {
    name: 'private-key',
    pattern:
      /-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----/g,
  },
  {
    name: 'jwt',
    pattern: /\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}/g,
  },
  { name: 'anthropic-key', pattern: /\bsk-ant-[A-Za-z0-9_-]{20,}/g },
  { name: 'openai-key', pattern: /\bsk-(?:proj-)?[A-Za-z0-9_-]{20,}/g },
  {
    name: 'github-token',
    pattern: /\b(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{22,})/g,
  },
  { name: 'aws-access-key', pattern: /\b(?:AKIA|ASIA)[0-9A-Z]{16}\b/g },
  { name: 'google-api-key', pattern: /\bAIza[0-9A-Za-z_-]{35}/g },
  { name: 'slack-token', pattern: /\bxox[abposr]-[A-Za-z0-9-]{10,}/g },
  {
    name: 'bearer',
    pattern: /\bBearer\s+[A-Za-z0-9._~+/=-]{16,}/g,
  },
  {
    name: 'header',
    pattern:
      /\b(?:authorization|proxy-authorization|cookie|set-cookie|x-api-key|x-macro-user-api-key)\s*[:=]\s*[^\n"\\]+/gi,
  },
];

const record = (value: unknown): value is Readonly<Record<string, unknown>> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

/** Each occurrence of `find` in `text` replaced, and how many there were. */
const replaceAll = (
  text: string,
  find: string | RegExp,
  by: string
): { readonly text: string; readonly count: number } => {
  let count = 0;
  const replaced =
    typeof find === 'string'
      ? text.split(find).join(by)
      : text.replace(find, () => {
          count += 1;
          return by;
        });
  return {
    text: replaced,
    count: typeof find === 'string' ? text.split(find).length - 1 : count,
  };
};

/** Every secret in one string replaced, and how many. */
export const redact = (
  text: string,
  secrets: readonly KnownSecret[]
): { readonly text: string; readonly count: number } => {
  let result = text;
  let count = 0;
  // Longest first, so a secret containing another is replaced whole.
  for (const { name, value } of [...secrets]
    .filter(({ value }) => value.length >= shortestSecret)
    .sort((a, b) => b.value.length - a.value.length)) {
    const replaced = replaceAll(result, value, `[secret:${name}]`);
    result = replaced.text;
    count += replaced.count;
  }
  for (const { name, pattern } of shapes) {
    const replaced = replaceAll(result, pattern, `[secret:${name}]`);
    result = replaced.text;
    count += replaced.count;
  }
  return { text: result, count };
};

/** Content to hash: bytes (as base64) or text (as UTF-8). */
export type Hashed = { readonly base64: string } | { readonly text: string };

/** One session entry, scrubbed. `hash` is a sha256, as hex. */
export const scrub = (
  entry: unknown,
  {
    secrets,
    hash,
  }: {
    readonly secrets: readonly KnownSecret[];
    readonly hash: (content: Hashed) => string;
  }
): Scrubbed => {
  const blobs: Blob[] = [];
  let redactions = 0;
  const walk = (value: unknown): unknown => {
    if (typeof value === 'string') {
      const { text, count } = redact(value, secrets);
      redactions += count;
      return text;
    }
    if (Array.isArray(value)) return value.map(walk);
    if (!record(value)) return value;
    if (
      value.type === 'image' &&
      typeof value.data === 'string' &&
      typeof value.mimeType === 'string'
    ) {
      const sha256 = hash({ base64: value.data });
      blobs.push({ sha256, mimeType: value.mimeType, base64: value.data });
      const padding = /=*$/.exec(value.data)?.[0].length ?? 0;
      const bytes = Math.floor((value.data.length * 3) / 4) - padding;
      return {
        type: 'text',
        text: `[image sha256:${sha256} ${value.mimeType} ${bytes} bytes]`,
      };
    }
    const walked = Object.fromEntries(
      Object.entries(value).map(([key, inner]) => [key, walk(inner)])
    );
    if (
      walked.type === 'text' &&
      typeof walked.text === 'string' &&
      walked.text.length > textLimit
    ) {
      const text = walked.text;
      return {
        ...walked,
        text: `${text.slice(0, keptEnd)}[… ${text.length - 2 * keptEnd} characters, sha256:${hash({ text })}]${text.slice(-keptEnd)}`,
      };
    }
    return walked;
  };
  return { entry: walk(entry), blobs, redactions };
};
