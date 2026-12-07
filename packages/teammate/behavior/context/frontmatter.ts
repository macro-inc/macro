/**
 * Markdown files with a YAML header, read and written by one set of rules:
 * a job (`.jobs/<id>.md`) today, and every other such file the teammate
 * keeps as it moves to this one helper:
 *
 *     ---
 *     id: 01J…
 *     tags:
 *       - a
 *     ---
 *     The body, exactly as written.
 *
 * The header is machine-owned: it is written with a YAML library (never a
 * template), and checked against the file's zod schema both ways. Keys are
 * snake_case and come out in the schema's order. A file with no header is
 * `none` (e.g. a memory entry written by hand); one whose header doesn't
 * parse or doesn't fit is `invalid`, with why, for the caller to report:
 * reading never throws.
 */
import { match } from 'ts-pattern';
import type { z } from 'zod';

const fence = '---';
const newline = '\n';

export type Read<Data> =
  | { readonly kind: 'ok'; readonly data: Data; readonly body: string }
  | { readonly kind: 'none'; readonly body: string }
  | { readonly kind: 'invalid'; readonly error: string };

/**
 * The header's text and the body: `none` when the file doesn't open with a
 * fence, `unclosed` when its header never ends. The body is everything after
 * the closing fence's line, untouched.
 */
const split = (
  text: string
):
  | { readonly kind: 'split'; readonly header: string; readonly body: string }
  | { readonly kind: 'none' }
  | { readonly kind: 'unclosed' } => {
  const crlf = `${fence}\r\n`;
  const lf = `${fence}${newline}`;
  const open = match(text)
    .when(
      (whole) => whole.startsWith(crlf),
      () => crlf.length
    )
    .when(
      (whole) => whole.startsWith(lf),
      () => lf.length
    )
    .otherwise(() => undefined);
  if (open === undefined) return { kind: 'none' };
  for (let at = open; ; ) {
    const end = text.indexOf(newline, at);
    const line = text
      .slice(at, end === -1 ? undefined : end)
      .replace(/\r$/, '');
    if (line === fence)
      return {
        kind: 'split',
        header: text.slice(open, at),
        body: end === -1 ? '' : text.slice(end + 1),
      };
    if (end === -1) return { kind: 'unclosed' };
    at = end + 1;
  }
};

const messageOf = (error: unknown): string =>
  error instanceof Error ? error.message : String(error);

/** Reads a file's header against `schema`, and its body as written. */
export const readFrontmatter = <Schema extends z.ZodType>(
  text: string,
  schema: Schema
): Read<z.output<Schema>> => {
  const parts = split(text);
  if (parts.kind === 'none') return { kind: 'none', body: text };
  if (parts.kind === 'unclosed')
    return { kind: 'invalid', error: "the header's closing --- is missing" };
  let parsed: unknown;
  try {
    parsed = Bun.YAML.parse(parts.header);
  } catch (error) {
    return {
      kind: 'invalid',
      error: `the header isn't YAML: ${messageOf(error)}`,
    };
  }
  const checked = schema.safeParse(parsed ?? {});
  if (!checked.success)
    return {
      kind: 'invalid',
      error: `the header doesn't fit: ${checked.error.issues
        .map(
          ({ path, message }) => `${path.join('.') || '(header)'}: ${message}`
        )
        .join('; ')}`,
    };
  return { kind: 'ok', data: checked.data, body: parts.body };
};

/** Drops undefined values, which YAML has no way to say, at every depth. */
const defined = (value: unknown): unknown => {
  if (Array.isArray(value)) return value.map(defined);
  if (value !== null && typeof value === 'object')
    return Object.fromEntries(
      Object.entries(value)
        .filter(([, inner]) => inner !== undefined)
        .map(([key, inner]) => [key, defined(inner)])
    );
  return value;
};

/**
 * A file's text: `data`, checked against `schema` (which also puts its keys
 * in the schema's order), as the header, then `body` byte for byte. Throws
 * if `data` doesn't fit: a writer's bug, never a file's.
 */
export const writeFrontmatter = <Schema extends z.ZodType>(
  data: z.input<Schema>,
  schema: Schema,
  body: string
): string => {
  const header = Bun.YAML.stringify(defined(schema.parse(data)), null, 2)
    // The library leaves a space after a key whose value is on the next lines.
    .replace(/[ \t]+$/gm, '')
    // An empty list comes out flow on its key's line or alone on the next,
    // depending on the run: always on the key's line, so a file is one text.
    .replace(/^([ \t]*[^\s:#][^:\n]*):\n[ \t]+\[\]$/gm, '$1: []')
    .trimEnd();
  return `${fence}${newline}${header}${newline}${fence}${newline}${body}`;
};
