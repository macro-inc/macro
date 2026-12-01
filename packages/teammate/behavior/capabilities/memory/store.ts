/**
 * The index over the files: one record per entry (title, tags, weighted terms),
 * in `state/run/memory/index.json`. It is derived, never committed, and
 * rebuilt incrementally: a file is read again only when its modified time
 * changed, and a file that is gone, or an area that moved, drops out.
 */
import { z } from 'zod';
import type { Base } from '../../context/index.ts';
import { readJson, writeJson } from '../../context/disk.ts';
import { type Layout, Scope, scopes } from './config.ts';
import { type Entry, extension, parse } from './entry.ts';
import { termsOf } from './search.ts';

export type Needs = {
  readonly state: Pick<Base['state'], 'memory' | 'private' | 'run'>;
  readonly disk: Pick<
    Base['disk'],
    'read' | 'write' | 'remove' | 'list' | 'modified' | 'exists'
  >;
  readonly join: Base['join'];
  readonly clock: Pick<Base['clock'], 'now'>;
  readonly config: { readonly root: string };
};

const Record_ = z.object({
  scope: Scope,
  id: z.string(),
  title: z.string(),
  tags: z.array(z.string()),
  updated: z.string(),
  managed: z.boolean(),
  /** The file's modified time when it was read. */
  modified: z.string(),
  length: z.number(),
  terms: z.record(z.string(), z.number()),
});
export type Indexed = z.infer<typeof Record_>;

const Index = z.object({
  version: z.literal(1),
  entries: z.record(z.string(), Record_),
});
type Index = z.infer<typeof Index>;

const indexOwner = 'memory';
const indexFile = 'index.json';

/** The directory an area's files are in. */
export const directoryOf = (
  { state }: Pick<Needs, 'state'>,
  layout: Layout,
  scope: Scope
): string => state[layout[scope].bucket](layout[scope].directory);

export const pathOf = (
  context: Pick<Needs, 'state' | 'join'>,
  layout: Layout,
  scope: Scope,
  id: string
): string =>
  context.join(directoryOf(context, layout, scope), `${id}${extension}`);

/** The index, brought up to date with the files. */
export const refresh = async (
  context: Needs,
  layout: Layout
): Promise<ReadonlyMap<string, Indexed>> => {
  const file = context.join(context.state.run(indexOwner), indexFile);
  const before = (await readJson(context.disk, file, Index))?.entries ?? {};
  const after: Record<string, Indexed> = {};
  for (const scope of scopes) {
    const directory = directoryOf(context, layout, scope);
    for (const name of await context.disk.list(directory)) {
      if (!name.endsWith(extension)) continue;
      const path = context.join(directory, name);
      const modified = (await context.disk.modified(path))?.toString();
      if (modified === undefined) continue;
      const known = before[path];
      if (known?.modified === modified && known.scope === scope) {
        after[path] = known;
        continue;
      }
      const text = await context.disk.read(path);
      if (text === undefined) continue;
      const entry = parse(
        scope,
        name.slice(0, -extension.length),
        text,
        modified
      );
      after[path] = { ...summary(entry), modified, ...termsOf(entry) };
    }
  }
  const same =
    Object.keys(after).length === Object.keys(before).length &&
    Object.entries(after).every(
      ([path, record]) =>
        before[path] === record ||
        JSON.stringify(before[path]) === JSON.stringify(record)
    );
  if (!same)
    await writeJson(context.disk, file, { version: 1, entries: after });
  return new Map(Object.entries(after));
};

const summary = ({ scope, id, title, tags, updated, managed }: Entry) => ({
  scope,
  id,
  title,
  tags: [...tags],
  updated,
  managed,
});
