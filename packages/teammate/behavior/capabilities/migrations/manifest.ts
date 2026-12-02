/**
 * A migration's manifest, `.migrations/<NN>/MIGRATION.md`: YAML frontmatter
 * and a longer explanation. The runtime package carries the source, with no
 * state; the brain gets a copy only when the agent answers, with its answer
 * written in (`applyMigration`, `declineMigration`): that copy is the record
 * Macro indexes.
 *
 * Bun's parser reads the frontmatter. The answer is written back by
 * rewriting only the state fields, so every other key keeps its lines,
 * comments included, and the body keeps its bytes. Macro's index parses the same file with serde_yaml, so what is
 * written here is always plain YAML, quoted where a value needs it.
 */
import { z } from 'zod';
import { parseYaml } from '../../context/yaml.ts';

export const statuses = ['applied', 'adapted', 'declined', 'failed'] as const;
export type Status = (typeof statuses)[number];

/** The fields in the order they are written back; any other key follows them, as it was. */
const order = [
  'number',
  'title',
  'why',
  'owner_message',
  'touches',
  'ask_owner',
  'reversible',
  'status',
  'decided_at',
  'decided_by',
  'reason',
  'commit',
] as const;

/** One top-level key and the lines it was written on. */
type Entry = { readonly key: string; readonly lines: readonly string[] };

/** A manifest as read: its frontmatter's keys in their order, their values, and its body exactly. */
export type Document = {
  /** Lines before the first key (comments), kept as they were. */
  readonly preamble: readonly string[];
  readonly entries: readonly Entry[];
  /** The frontmatter, as Bun's YAML parser reads it. */
  readonly fields: unknown;
  readonly body: string;
};

const fence = '---';
/** A top-level key starts a line; anything else (indented, a `- ` item, a comment) belongs to the key above. */
const keyLine = /^([A-Za-z_][\w-]*):(?:\s|$)/;

/** Reads a manifest. Throws when it has no frontmatter, or the frontmatter isn't YAML. */
export const parseDocument = (text: string): Document => {
  if (!text.startsWith(`${fence}\n`))
    throw new Error('a manifest starts with a --- line');
  const lines = text.slice(fence.length + 1).split('\n');
  const close = lines.indexOf(fence);
  if (close === -1) throw new Error('the frontmatter has no closing --- line');
  const frontmatter = lines.slice(0, close);
  const preamble: string[] = [];
  const entries: { key: string; lines: string[] }[] = [];
  for (const line of frontmatter) {
    const key = keyLine.exec(line)?.[1];
    const last = entries.at(-1);
    if (key !== undefined) entries.push({ key, lines: [line] });
    else if (last === undefined) preamble.push(line);
    else last.lines.push(line);
  }
  return {
    preamble,
    entries,
    fields: parseYaml(frontmatter.join('\n')) ?? {},
    body: lines.slice(close + 1).join('\n'),
  };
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
  const parsed = Fields.safeParse(document.fields);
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
