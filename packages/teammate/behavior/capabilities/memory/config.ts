/**
 * The memory's layout and policy, as data: `config/memory.json` in the agent's
 * repository. It is the teammate's own layer (the character-development skill
 * may change it), so a layout change is data, never charter text. A repository
 * without the file, or without an area in it, gets today's layout.
 */
import { z } from 'zod';
import type { Base } from '../../context/index.ts';

/** What memory is about. A scope is a kind of thing remembered, not a path. */
export const scopes = ['identity', 'people', 'notes', 'projects'] as const;
export type Scope = (typeof scopes)[number];
export const Scope = z.enum(scopes);

const directoryName = /^[a-z0-9][a-z0-9_-]*$/;

/** Where an area lives: `memory` and `private` are both committed (see `context/state.ts`). */
export const Area = z.object({
  bucket: z.enum(['memory', 'private']),
  /** The owner directory inside the bucket. */
  directory: z.string().regex(directoryName),
  /** What the area keeps, in words, for the agent and the person who edits this file. */
  keeps: z.string(),
  /** The largest entry `remember` accepts. */
  maxEntryBytes: z.number().int().positive(),
  /** Entries `remember` wrote and nobody touched for this long are due to `prune`. Absent: kept forever. */
  retentionDays: z.number().int().positive().optional(),
  /** The entry count past which the area wants compacting (merging, tidying); `tidy-memory` reads it. Absent: never asks. */
  compactAfterEntries: z.number().int().positive().optional(),
});
export type Area = z.infer<typeof Area>;

export const MemoryConfig = z
  .object({
    version: z.literal(1).optional(),
    areas: z
      .object({
        identity: Area.partial().optional(),
        people: Area.partial().optional(),
        notes: Area.partial().optional(),
        projects: Area.partial().optional(),
      })
      .strict()
      .optional(),
  })
  .strict();

export type Layout = Readonly<Record<Scope, Area>>;

const kib = 1024;

/** Today's layout: the charter's files, people beside the private state, projects new. */
export const defaultLayout: Layout = {
  identity: {
    bucket: 'memory',
    directory: 'identity',
    keeps: 'Who you are: your purpose, how you talk, what you never do.',
    maxEntryBytes: 16 * kib,
  },
  people: {
    bucket: 'private',
    directory: 'people',
    keeps: 'What people told you and what you remember of them.',
    maxEntryBytes: 8 * kib,
  },
  notes: {
    bucket: 'memory',
    directory: 'shared',
    keeps:
      'What you did, what you wait on, what is next, and what you learned.',
    maxEntryBytes: 16 * kib,
  },
  projects: {
    bucket: 'memory',
    directory: 'projects',
    keeps: 'What you know about each piece of work: goal, state, decisions.',
    maxEntryBytes: 32 * kib,
  },
};

/** The layout a parsed file asks for, over the defaults. Throws when two scopes share a directory. */
export const layoutOf = (parsed: z.infer<typeof MemoryConfig>): Layout => {
  const merged = Object.fromEntries(
    scopes.map((scope) => [
      scope,
      Area.parse({ ...defaultLayout[scope], ...parsed.areas?.[scope] }),
    ])
  ) as Layout;
  const seen = new Map<string, Scope>();
  for (const scope of scopes) {
    const place = `${merged[scope].bucket}/${merged[scope].directory}`;
    const other = seen.get(place);
    if (other !== undefined)
      throw new Error(
        `config/memory.json: ${other} and ${scope} share ${place}`
      );
    seen.set(place, scope);
  }
  return merged;
};

export type LayoutNeeds = {
  readonly disk: Pick<Base['disk'], 'read'>;
  readonly join: Base['join'];
  readonly config: { readonly root: string };
};

const configDirectory = 'config';
const memoryFile = 'memory.json';

/** The repository's layout; a missing file means the defaults, a broken one fails loudly. */
export const readLayout = async ({
  disk,
  join,
  config,
}: LayoutNeeds): Promise<Layout> => {
  const text = await disk.read(join(config.root, configDirectory, memoryFile));
  if (text === undefined || text.trim() === '') return defaultLayout;
  return layoutOf(MemoryConfig.parse(JSON.parse(text)));
};
