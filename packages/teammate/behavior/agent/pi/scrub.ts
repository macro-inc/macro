/**
 * The scrubber: what a session entry becomes before it is committed. The
 * live session file keeps everything; the committed copy is the same Pi
 * session, one entry per entry, with:
 *
 * 1. every value of a secret this teammate holds, and anything shaped like
 *    a secret, masked (`maskSecrets`: `…[redacted MACRO_API_KEY]`,
 *    `xoxb-…[redacted 44 chars]`),
 * 2. each image taken out into a blob, named by its sha256, and
 * 3. each text block over 64 KB cut to its first and last 8 KB.
 *
 * It is pure: hashing is given, and the blobs come back to be written.
 */
import { maskSecrets } from '../../redaction/index.ts';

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

const textLimit = 64 * 1024;
const keptEnd = 8 * 1024;

const record = (value: unknown): value is Readonly<Record<string, unknown>> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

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
      const masked = maskSecrets(value, { known: secrets });
      redactions += masked.count;
      return masked.value;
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
