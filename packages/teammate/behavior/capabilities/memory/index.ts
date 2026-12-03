/**
 * Memory: what you know, as typed markdown you can remember, recall, search
 * and forget. It is the one way to keep knowledge, whichever model is the
 * brain: plain functions over files, no model or runtime in sight. Where each
 * kind of thing lives, and how much of it is kept, is `config/memory.json`.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { Base } from '../../context/index.ts';
import { type Layout, readLayout, type Scope } from './config.ts';
import { type Entry, isId, parse, render, slug } from './entry.ts';
import { keywordRanker, type Ranker, snippet } from './search.ts';
import { pathOf, refresh, type Needs as StoreNeeds } from './store.ts';

/** What memory needs of the context; an embedding `ranker` may be added later. */
export type Needs = StoreNeeds & { readonly ranker?: Ranker };

/** One line of a catalog or a search: enough to choose, never the body. */
export type Line = {
  readonly scope: Scope;
  readonly id: string;
  readonly title: string;
  readonly tags: readonly string[];
  readonly updated: string;
};

export type Hit = Line & {
  readonly score: number;
  readonly snippet: string;
};

const defaultLimit = 8;
const maxLimit = 50;

const line = ({ scope, id, title, tags, updated }: Line): Line => ({
  scope,
  id,
  title,
  tags,
  updated,
});

const idOf = (id: string): string => {
  if (!isId(id))
    throw new Error(
      `id: "${id}" is not an id (lowercase letters, digits, - and _, at most 64)`
    );
  return id;
};

const entryAt = async (
  context: Needs,
  layout: Layout,
  scope: Scope,
  id: string
): Promise<Entry | undefined> => {
  const path = pathOf(context, layout, scope, idOf(id));
  const text = await context.disk.read(path);
  if (text === undefined) return undefined;
  const modified = await context.disk.modified(path);
  return parse(scope, id, text, modified?.toString() ?? '');
};

/**
 * Writes down what you learned, under `scope`: `identity` (who you are),
 * `people` (what they told you), `notes` (what you did, wait on, learned) or
 * `projects` (a piece of work: goal, state, decisions).
 *
 * `title` says what it is in a few words; `body` is the whole of it, in
 * markdown. Give an `id` to replace an entry you wrote before (read it with
 * `recall` first and keep what is still true); without one the id comes from
 * the title, so the same title replaces itself. `tags` are words you will
 * search by. Files the area had before this (like `shared/notes.md`) are not
 * yours to replace here: use a new id. Returns the entry's id.
 */
export const remember = async (
  context: Needs,
  {
    scope,
    title,
    body,
    tags = [],
    id,
  }: {
    readonly scope: Scope;
    readonly title: string;
    readonly body: string;
    readonly tags?: readonly string[];
    readonly id?: string;
  }
): Promise<{ readonly id: string }> => {
  const layout = await readLayout(context);
  const heading = title.trim();
  if (heading === '') throw new Error('title: empty');
  if (body.trim() === '') throw new Error('body: empty');
  const entryId = idOf(id ?? slug(heading) ?? '');
  const text = render({
    id: entryId,
    title: heading,
    tags: [
      ...new Set(tags.map((tag) => tag.trim()).filter((tag) => tag !== '')),
    ],
    updated: context.clock.now().toString(),
    body,
  });
  const limit = layout[scope].maxEntryBytes;
  const size = new TextEncoder().encode(text).length;
  if (size > limit)
    throw new Error(
      `body: ${size} bytes is over the ${limit} a ${scope} entry may take; split it, or keep the short form`
    );
  const existing = await entryAt(context, layout, scope, entryId);
  if (existing !== undefined && !existing.managed)
    throw new Error(
      `id: ${scope}/${entryId} is a file you did not write with remember; pick another id`
    );
  await context.disk.write(pathOf(context, layout, scope, entryId), text);
  return { id: entryId };
};

/** One entry, whole: `undefined` if there is none under that id. Find ids with `catalog` or `search`. */
export const recall = async (
  context: Needs,
  { scope, id }: { readonly scope: Scope; readonly id: string }
): Promise<Entry | undefined> =>
  entryAt(context, await readLayout(context), scope, id);

/**
 * What `scope` holds, newest first, one line each (id, title, tags, when),
 * without the bodies. Cheap at any size: start here, then `recall` the ones
 * you need.
 */
export const catalog = async (
  context: Needs,
  {
    scope,
    limit = maxLimit,
  }: { readonly scope: Scope; readonly limit?: number }
): Promise<readonly Line[]> => {
  const index = await refresh(context, await readLayout(context));
  return [...index.values()]
    .filter((record) => record.scope === scope)
    .sort(
      (a, b) => b.updated.localeCompare(a.updated) || a.id.localeCompare(b.id)
    )
    .slice(0, Math.min(Math.max(limit, 1), maxLimit))
    .map(line);
};

/**
 * Finds memories by words, best first, with a short snippet each; give `scope`
 * to look in one area. Words match titles, tags and bodies (titles and tags
 * count more). Then `recall` the hits you need.
 */
export const search = async (
  context: Needs,
  {
    query,
    scope,
    limit = defaultLimit,
  }: {
    readonly query: string;
    readonly scope?: Scope;
    readonly limit?: number;
  }
): Promise<readonly Hit[]> => {
  if (query.trim() === '') throw new Error('query: empty');
  const layout = await readLayout(context);
  const index = await refresh(context, layout);
  const candidates = [...index.entries()]
    .filter(([, record]) => scope === undefined || record.scope === scope)
    .map(([key, { terms, length }]) => ({ key, terms, length }));
  const ranked = (context.ranker ?? keywordRanker)(query, candidates).slice(
    0,
    Math.min(Math.max(limit, 1), maxLimit)
  );
  const hits: Hit[] = [];
  for (const { key, score } of ranked) {
    const record = index.get(key);
    const text = await context.disk.read(key);
    if (record === undefined || text === undefined) continue;
    hits.push({
      ...line(record),
      score: Math.round(score * 1000) / 1000,
      snippet: snippet(
        parse(record.scope, record.id, text, record.modified).body,
        query
      ),
    });
  }
  return hits;
};

/**
 * Removes an entry you wrote with `remember`. Returns whether there was one.
 * Files the area had before (like `shared/notes.md`) are edited as files, not
 * forgotten here.
 */
export const forget = async (
  context: Needs,
  { scope, id }: { readonly scope: Scope; readonly id: string }
): Promise<boolean> => {
  const layout = await readLayout(context);
  const existing = await entryAt(context, layout, scope, id);
  if (existing === undefined) return false;
  if (!existing.managed)
    throw new Error(
      `id: ${scope}/${id} is a file you did not write with remember; edit it as a file`
    );
  await context.disk.remove(pathOf(context, layout, scope, id));
  return true;
};

const millisecondsPerDay = 86_400_000;

/** The entries of `entries` the policy says are due: written by `remember`, past the area's `retentionDays`. */
export const due = (
  layout: Layout,
  entries: readonly Entry[],
  now: Temporal.Instant
): readonly Entry[] =>
  entries.filter(({ scope, managed, updated }) => {
    const days = layout[scope].retentionDays;
    if (days === undefined || !managed) return false;
    const written = Temporal.Instant.from(updated);
    return (
      now.epochMilliseconds - written.epochMilliseconds >
      days * millisecondsPerDay
    );
  });

/**
 * Removes what the retention policy in `config/memory.json` says is due and
 * returns what it removed (scope and id). Run it from the heartbeat, not
 * mid-conversation.
 */
export const prune = async (
  context: Needs
): Promise<readonly { readonly scope: Scope; readonly id: string }[]> => {
  const layout = await readLayout(context);
  const index = await refresh(context, layout);
  const entries: Entry[] = [];
  for (const record of index.values()) {
    if (!record.managed || layout[record.scope].retentionDays === undefined)
      continue;
    const entry = await entryAt(context, layout, record.scope, record.id);
    if (entry !== undefined) entries.push(entry);
  }
  const gone = due(layout, entries, context.clock.now());
  for (const { scope, id } of gone)
    await context.disk.remove(pathOf(context, layout, scope, id));
  return gone.map(({ scope, id }) => ({ scope, id }));
};

export const memoryModule = module({
  name: 'memory',
  summary:
    'What you know, as markdown by kind (identity, people, notes, projects): remember it, catalog and recall it, search it by words, forget it.',
  file: import.meta.path,
  functions: { remember, recall, catalog, search, forget, prune },
});

export const memoryCapabilities = behavior<Base>().capability(memoryModule);
