/**
 * Tidies the teammate's memory as `config/memory.json` says: removes what
 * the retention policy has made due, and in each area past its
 * `compactAfterEntries`, merges entries about the same thing. A model picks
 * the groups from titles and tags, then writes each merged body from the
 * entries' bodies; the skill writes the merged entry before it forgets the
 * old ones, and never touches an entry it can't rewrite.
 */
import { z } from 'zod';
import { skill } from '../../behavior/capabilities/skills/skill.ts';
import grouping from './group.md' with { type: 'text' };
import guidance from './guidance.md' with { type: 'text' };
import merging from './merge.md' with { type: 'text' };

const scopes = ['identity', 'people', 'notes', 'projects'] as const;
/** The most merges in one area per run. */
export const mostMerges = 5;

const Groups = z.strictObject({
  groups: z
    .array(
      z.strictObject({
        ids: z.array(z.string().min(1)).min(2).max(5),
        title: z.string().min(1),
        tags: z.array(z.string()).optional(),
      })
    )
    .max(mostMerges),
});

/** The groups in a model's answer, if it is the asked shape. */
export const parseGroups = (
  text: string
): z.infer<typeof Groups>['groups'] | undefined => {
  const start = text.indexOf('{');
  const end = text.lastIndexOf('}');
  if (start === -1 || end < start) return undefined;
  try {
    const parsed = Groups.safeParse(JSON.parse(text.slice(start, end + 1)));
    return parsed.success ? parsed.data.groups : undefined;
  } catch {
    return undefined;
  }
};

const Merged = z.object({
  scope: z.enum(scopes),
  from: z.array(z.string()),
  into: z.string(),
});

export const tidyMemory = skill({
  name: 'tidy-memory',
  version: 1,
  useWhen:
    'Use when your memory has grown untidy: entries past their retention, or an area past its compactAfterEntries with the same things written more than once.',
  input: z.object({
    /** The areas to tidy; all of them when left out. */
    scopes: z.array(z.enum(scopes)).min(1).optional(),
  }),
  output: z.object({
    pruned: z.number().int().nonnegative(),
    merged: z.array(Merged),
    /** Groups left alone: an entry in them can't be rewritten, or a body didn't come back. */
    skipped: z.number().int().nonnegative(),
  }),
  needs: { self: ['memory', 'think'] },
  guidance,
  run: async (s, input) => {
    const memory = s.self.memory;
    const pruned = (await memory.prune()).length;
    const policy = await memory.policy();
    const merged: z.infer<typeof Merged>[] = [];
    let skipped = 0;
    for (const scope of input.scopes ?? scopes) {
      const limit = policy[scope].compactAfterEntries;
      if (limit === undefined) continue;
      const lines = await memory.catalog(scope);
      if (lines.length <= limit) continue;
      const groups =
        parseGroups(
          await s.self.think(
            grouping,
            lines.map(({ id, title, tags, updated }) => ({
              id,
              title,
              tags,
              updated,
            }))
          )
        ) ?? [];
      const known = new Set(lines.map((line) => line.id));
      const used = new Set<string>();
      for (const group of groups) {
        const ids = [...new Set(group.ids)].filter(
          (id) => known.has(id) && !used.has(id)
        );
        if (ids.length < 2) {
          skipped += 1;
          continue;
        }
        const entries = await Promise.all(
          ids.map((id) => memory.recall(scope, id))
        );
        const whole = entries.flatMap((entry) =>
          entry !== undefined && entry.managed ? [entry] : []
        );
        if (whole.length !== ids.length) {
          skipped += 1;
          continue;
        }
        const body = (
          await s.self.think(
            merging,
            whole.map(({ title, updated, body: text }) => ({
              title,
              updated,
              body: text,
            }))
          )
        ).trim();
        if (body === '') {
          skipped += 1;
          continue;
        }
        const tags = [
          ...new Set([
            ...(group.tags ?? []),
            ...whole.flatMap((entry) => entry.tags),
          ]),
        ];
        // The merged entry is written first: nothing is forgotten unless it is kept.
        const into = await memory.remember(scope, {
          title: group.title,
          body,
          tags,
        });
        for (const id of ids) if (id !== into) await memory.forget(scope, id);
        for (const id of ids) used.add(id);
        merged.push({ scope, from: ids, into });
      }
    }
    return { pruned, merged, skipped };
  },
});
