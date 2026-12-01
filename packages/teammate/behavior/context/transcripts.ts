/**
 * The committed copy of each session: the live file
 * (`state/run/sessions/<kind>/<id>.jsonl`, never committed) passed through
 * the scrubber (`agent/pi/scrub.ts`), entry by entry, into
 * `state/private/sessions/<kind>/<yyyy-mm>/<id>.jsonl`, which git keeps.
 * Images go to `state/log/blobs/<sha256>.<ext>`, pruned like any log. Both
 * files are append-only, so copying again copies only what is new. The copy
 * is a valid Pi session: another computer can open it and go on.
 */
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { appendFile } from 'node:fs/promises';
import { dirname } from 'node:path';
import type { SessionKind } from '../agent/pi/index.ts';
import { type Hashed, type KnownSecret, scrub } from '../agent/pi/scrub.ts';

const extension = '.jsonl';

const extensions: Readonly<Record<string, string>> = {
  'image/png': 'png',
  'image/jpeg': 'jpg',
  'image/gif': 'gif',
  'image/webp': 'webp',
};

const hash = (content: Hashed): string =>
  createHash('sha256')
    .update(
      'base64' in content
        ? Buffer.from(content.base64, 'base64')
        : Buffer.from(content.text)
    )
    .digest('hex');

const lines = (path: string): readonly string[] =>
  existsSync(path)
    ? readFileSync(path, 'utf8')
        .split('\n')
        .filter((line) => line !== '')
    : [];

/** The month a session started in, from its header's timestamp: the folder its copy lives in. */
const monthOf = (header: string | undefined): string => {
  const parsed: unknown = header === undefined ? undefined : JSON.parse(header);
  const timestamp =
    typeof parsed === 'object' &&
    parsed !== null &&
    'timestamp' in parsed &&
    typeof parsed.timestamp === 'string'
      ? parsed.timestamp
      : undefined;
  if (timestamp === undefined) throw new Error('a session without a header');
  return Temporal.Instant.from(timestamp)
    .toZonedDateTimeISO('UTC')
    .toPlainDate()
    .toPlainYearMonth()
    .toString();
};

export type Transcripts = {
  /** Copies what is new in a session's live file to its committed copy; how many entries, and how many secrets were taken out. */
  readonly copy: (
    kind: SessionKind,
    id: string
  ) => Promise<{ readonly entries: number; readonly redactions: number }>;
  /** Where a session's committed copy is. */
  readonly committed: (kind: SessionKind, id: string) => string | undefined;
};

export const transcripts = ({
  live,
  committedDirectory,
  blobDirectory,
  secrets,
  join,
}: {
  readonly live: (kind: SessionKind, id: string) => string;
  /** `state/private/sessions`. */
  readonly committedDirectory: string;
  /** `state/log/blobs`. */
  readonly blobDirectory: string;
  /** Every secret this teammate holds, by name, at the time of copying. */
  readonly secrets: () => Promise<readonly KnownSecret[]>;
  readonly join: (...parts: readonly string[]) => string;
}): Transcripts => {
  const committed = (kind: SessionKind, id: string): string | undefined => {
    const [header] = lines(live(kind, id));
    return header === undefined
      ? undefined
      : join(committedDirectory, kind, monthOf(header), `${id}${extension}`);
  };
  // One copy of a session at a time: each reads where the last one ended.
  const copying = new Map<string, Promise<unknown>>();
  const copyOnce = async (kind: SessionKind, id: string) => {
    const target = committed(kind, id);
    if (target === undefined) return { entries: 0, redactions: 0 };
    const source = lines(live(kind, id));
    const fresh = source.slice(lines(target).length);
    if (fresh.length === 0) return { entries: 0, redactions: 0 };
    const known = await secrets();
    let redactions = 0;
    const out: string[] = [];
    for (const line of fresh) {
      const scrubbed = scrub(JSON.parse(line), { secrets: known, hash });
      redactions += scrubbed.redactions;
      for (const blob of scrubbed.blobs) {
        const file = join(
          blobDirectory,
          `${blob.sha256}.${extensions[blob.mimeType] ?? 'bin'}`
        );
        if (existsSync(file)) continue;
        mkdirSync(blobDirectory, { recursive: true });
        writeFileSync(file, Buffer.from(blob.base64, 'base64'));
      }
      out.push(`${JSON.stringify(scrubbed.entry)}\n`);
    }
    mkdirSync(dirname(target), { recursive: true });
    await appendFile(target, out.join(''));
    return { entries: fresh.length, redactions };
  };
  return {
    committed,
    copy: (kind, id) => {
      const key = `${kind}/${id}`;
      const next = (copying.get(key) ?? Promise.resolve())
        .catch(() => undefined)
        .then(() => copyOnce(kind, id));
      copying.set(key, next);
      return next;
    },
  };
};
