/**
 * A migration's manifest, `.migrations/<NN>/MIGRATION.md`: YAML frontmatter
 * and a longer explanation. The runtime package carries the source, with no
 * state; the brain gets a copy only when the agent answers, with its answer
 * written in (`applyMigration`, `declineMigration`): that copy is the record
 * Macro indexes.
 *
 * The frontmatter is flat: scalars and one list (`touches`). This reads that
 * much YAML, and writes the decision back by rewriting only the state fields:
 * every other key keeps its lines, comments included, and the body keeps its
 * bytes. Macro's index parses the same file with serde_yaml, so what is
 * written here is always plain YAML, quoted where a value needs it.
 */
import { z } from 'zod';

export const statuses = ['applied', 'adapted', 'declined', 'failed'] as const;
export type Status = (typeof statuses)[number];

/** The fields in the order they are written back; any other key follows them, as it was. */
const order = [
  'number',
  'title',
  'why',
  'owner_message',
  'requires',
  'touches',
  'ask_owner',
  'reversible',
  'status',
  'decided_at',
  'decided_by',
  'reason',
  'commit',
] as const;

/** A frontmatter value, as far as a manifest uses YAML. */
export type Yaml = string | number | boolean | null | readonly Yaml[];

/** One top-level key and the lines it was written on. */
type Entry = {
  readonly key: string;
  readonly lines: readonly string[];
  readonly value: Yaml;
};

/** A manifest as read: its keys in their order, and its body exactly. */
export type Document = {
  /** Lines before the first key (comments), kept as they were. */
  readonly preamble: readonly string[];
  readonly entries: readonly Entry[];
  readonly body: string;
};

const fence = '---';
const keyLine = /^([A-Za-z_][\w-]*):(?:[ \t]+(.*))?$/;
const integer = /^[-+]?\d+$/;
const nulls = new Set(['', '~', 'null', 'Null', 'NULL']);
const trues = new Set(['true', 'True', 'TRUE']);
const falses = new Set(['false', 'False', 'FALSE']);

/** A value with a trailing ` # comment` removed; quoted text is left alone. */
const uncommented = (text: string): string => {
  const quote = text[0];
  if (quote === "'" || quote === '"') return text;
  const at = text.search(/\s#/);
  return (at === -1 ? text : text.slice(0, at)).trim();
};

/** The end of a quoted scalar that starts `text`, past its closing quote. */
const quotedEnd = (text: string): number => {
  const quote = text[0];
  for (let at = 1; at < text.length; at++) {
    if (quote === "'" && text[at] === "'") {
      if (text[at + 1] === "'") at++;
      else return at + 1;
    }
    if (quote === '"' && text[at] === '\\') at++;
    else if (quote === '"' && text[at] === '"') return at + 1;
  }
  throw new Error(`unclosed quote in ${text}`);
};

const scalar = (raw: string): Yaml => {
  const text = raw.trim();
  if (text.startsWith("'"))
    return text.slice(1, quotedEnd(text) - 1).replaceAll("''", "'");
  if (text.startsWith('"')) {
    const parsed: unknown = JSON.parse(text.slice(0, quotedEnd(text)));
    if (typeof parsed !== 'string') throw new Error(`not a string: ${text}`);
    return parsed;
  }
  const plain = uncommented(text);
  if (nulls.has(plain)) return null;
  if (trues.has(plain)) return true;
  if (falses.has(plain)) return false;
  if (integer.test(plain)) return Number(plain);
  return plain;
};

/** `[a, 'b, c']` as its items. */
const flowList = (text: string): readonly Yaml[] => {
  const inner = text.slice(1, text.lastIndexOf(']')).trim();
  const items: Yaml[] = [];
  let rest = inner;
  while (rest !== '') {
    const end =
      rest[0] === "'" || rest[0] === '"'
        ? quotedEnd(rest)
        : rest.indexOf(',') === -1
          ? rest.length
          : rest.indexOf(',');
    items.push(scalar(rest.slice(0, end)));
    rest = rest.slice(end).trim().replace(/^,/, '').trim();
  }
  return items;
};

/** A key's value from its first line's text and the lines under it. */
const parsedValue = (first: string, more: readonly string[]): Yaml => {
  const head = uncommented(first.trim());
  const content = more.filter(
    (line) => line.trim() !== '' && !line.trim().startsWith('#')
  );
  if (head.startsWith('['))
    return flowList([head, ...content.map((line) => line.trim())].join(' '));
  if (/^[|>][-+]?$/.test(head)) {
    const indent = Math.min(
      ...content.map((line) => line.length - line.trimStart().length)
    );
    const lines = more.map((line) => line.slice(indent));
    const joined = head.startsWith('|')
      ? lines.join('\n')
      : lines.join(' ').replace(/ \n/g, '\n');
    return head.endsWith('-') ? joined.replace(/\n+$/, '') : `${joined}\n`;
  }
  if (head === '' && content.length > 0 && content[0]?.trim().startsWith('-'))
    return content.map((line) => scalar(line.trim().replace(/^-\s*/, '')));
  if (content.length > 0 && !head.startsWith("'") && !head.startsWith('"'))
    return scalar([head, ...content.map((line) => line.trim())].join(' '));
  return scalar(head);
};

/** Reads a manifest. Throws when it has no frontmatter. */
export const parseDocument = (text: string): Document => {
  if (!text.startsWith(`${fence}\n`))
    throw new Error('a manifest starts with a --- line');
  const lines = text.slice(fence.length + 1).split('\n');
  const close = lines.indexOf(fence);
  if (close === -1) throw new Error('the frontmatter has no closing --- line');
  const preamble: string[] = [];
  const grouped: { key: string; lines: string[] }[] = [];
  for (const line of lines.slice(0, close)) {
    const key = keyLine.exec(line)?.[1];
    const last = grouped.at(-1);
    if (key !== undefined) grouped.push({ key, lines: [line] });
    else if (last === undefined) preamble.push(line);
    else last.lines.push(line);
  }
  const entries = grouped.map(({ key, lines: own }): Entry => {
    const [first = '', ...more] = own;
    return {
      key,
      lines: own,
      value: parsedValue(keyLine.exec(first)?.[2] ?? '', more),
    };
  });
  return { preamble, entries, body: lines.slice(close + 1).join('\n') };
};

const Status = z.enum(statuses);
const Text = z.string().min(1);
const optional = <Schema extends z.ZodType>(schema: Schema) =>
  schema.nullable().optional();

/** A touched path: relative, inside the repository, and never `.migrations/` or the secrets file. */
const Touch = Text.refine(
  (path) =>
    !path.startsWith('/') &&
    !path.split('/').includes('..') &&
    !forbidden(normalized(path)),
  {
    message:
      'a touched path is relative, inside the repository, and never .migrations/ or secrets.enc.json',
  }
);

const Fields = z.object({
  number: z.number().int().positive(),
  title: Text,
  why: Text,
  requires: optional(z.string()),
  touches: z.array(Touch).min(1),
  owner_message: Text,
  ask_owner: optional(z.boolean()),
  reversible: z.boolean(),
  status: optional(Status),
  decided_at: optional(z.string()),
  decided_by: optional(z.string()),
  reason: optional(z.string()),
  commit: optional(z.string()),
});

/** A manifest's fields, as the agent reads them. */
export type Manifest = {
  readonly number: number;
  readonly title: string;
  readonly why: string;
  /** The message the agent suggests to its owner, sent as it is or adapted. */
  readonly ownerMessage: string;
  readonly requires: string | null;
  readonly touches: readonly string[];
  readonly askOwner: boolean;
  readonly reversible: boolean;
  /** Null in the source, and in a copy staged but not answered yet. */
  readonly status: Status | null;
  readonly decidedAt: string | null;
  readonly decidedBy: string | null;
  readonly reason: string | null;
  readonly commit: string | null;
};

/** The manifest's fields, or why they aren't a manifest's. */
export const manifestOf = (
  document: Document
):
  | { readonly kind: 'valid'; readonly manifest: Manifest }
  | { readonly kind: 'invalid'; readonly error: string } => {
  const parsed = Fields.safeParse(
    Object.fromEntries(document.entries.map(({ key, value }) => [key, value]))
  );
  if (!parsed.success)
    return { kind: 'invalid', error: z.prettifyError(parsed.error) };
  const fields = parsed.data;
  return {
    kind: 'valid',
    manifest: {
      number: fields.number,
      title: fields.title,
      why: fields.why,
      ownerMessage: fields.owner_message,
      requires: fields.requires ?? null,
      touches: fields.touches,
      // Asking is the default: a migration says so when it needn't.
      askOwner: fields.ask_owner ?? true,
      reversible: fields.reversible,
      status: fields.status ?? null,
      decidedAt: fields.decided_at ?? null,
      decidedBy: fields.decided_by ?? null,
      reason: fields.reason ?? null,
      commit: fields.commit ?? null,
    },
  };
};

/** Reads a manifest's text, or says why it isn't one. */
export const readManifest = (
  text: string
):
  | {
      readonly kind: 'valid';
      readonly manifest: Manifest;
      readonly document: Document;
    }
  | { readonly kind: 'invalid'; readonly error: string } => {
  try {
    const document = parseDocument(text);
    const read = manifestOf(document);
    return read.kind === 'valid' ? { ...read, document } : read;
  } catch (error) {
    return {
      kind: 'invalid',
      error: error instanceof Error ? error.message : String(error),
    };
  }
};

/** The agent's answer to a request. */
export type Decision = {
  readonly status: Status;
  /** ISO-8601, UTC. */
  readonly decidedAt: string;
  /** `agent`, or the owner who answered. */
  readonly decidedBy: string;
  readonly reason: string | null;
  /** The commit that made the change; null when nothing was changed. */
  readonly commit: string | null;
};

const reserved = /^(?:y|n|yes|no|on|off|true|false|null|~)$/i;
const plain = /^[A-Za-z_][\w./@+-]*$/;
const instant = /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?Z$/;

/** A string as a YAML scalar: plain when it can only read back as itself, single-quoted otherwise. */
export const yamlString = (text: string): string =>
  (plain.test(text) && !reserved.test(text)) || instant.test(text)
    ? text
    : `'${text.replace(/\s+/g, ' ').replaceAll("'", "''")}'`;

const rendered = (key: string, value: string | null): string =>
  `${key}: ${value === null ? 'null' : yamlString(value)}`;

/**
 * The manifest's text with `decision` written into it. The other keys keep
 * their lines; the known ones come first, in `order`, then any other key as
 * it was; the body is untouched.
 */
export const withDecision = (
  document: Document,
  decision: Decision
): string => {
  const values = new Map<string, string | null>([
    ['status', decision.status],
    ['decided_at', decision.decidedAt],
    ['decided_by', decision.decidedBy],
    ['reason', decision.reason],
    ['commit', decision.commit],
  ]);
  const known = new Set<string>(order);
  const byKey = new Map(document.entries.map((entry) => [entry.key, entry]));
  const lines = [
    ...document.preamble,
    ...order.flatMap((key): readonly string[] => {
      const value = values.get(key);
      if (value !== undefined) return [rendered(key, value)];
      return byKey.get(key)?.lines ?? [];
    }),
    ...document.entries
      .filter((entry) => !known.has(entry.key))
      .flatMap((entry) => entry.lines),
  ];
  return [fence, ...lines, fence, document.body].join('\n');
};

/** A folder's name for a migration's number: decimal, at least two digits. */
export const folderOf = (number: number): string =>
  String(number).padStart(2, '0');

/** A path as `touches` compares it: no leading `./`, no trailing `/`. */
export const normalized = (path: string): string =>
  path.replace(/^(?:\.\/)+/, '').replace(/\/+$/, '');

const migrationsFolder = '.migrations';
const secretsFile = 'secrets.enc.json';

/** What no migration may change, whatever its `touches` say. */
export const forbidden = (path: string): boolean =>
  path === migrationsFolder ||
  path.startsWith(`${migrationsFolder}/`) ||
  path === secretsFile;

/** Whether `touches` covers a changed path: the path itself, or a folder it is in. */
export const covered = (touches: readonly string[], path: string): boolean =>
  !forbidden(path) &&
  touches
    .map(normalized)
    .some((touch) => path === touch || path.startsWith(`${touch}/`));
