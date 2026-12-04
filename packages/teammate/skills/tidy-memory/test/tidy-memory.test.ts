import { expect, test } from 'bun:test';
import type { Entry } from '../../../behavior/capabilities/memory/entry.ts';
import type { Listed } from '../../../behavior/capabilities/skills/library.ts';
import {
  type Recorded,
  replay,
} from '../../../behavior/capabilities/skills/replay.ts';
import grouping from '../group.md' with { type: 'text' };
import merging from '../merge.md' with { type: 'text' };
import { parseGroups, tidyMemory } from '../skill.ts';

const skills: readonly Listed[] = [{ source: 'macro', skill: tidyMemory }];
const at = '2026-12-04T12:00:00Z';
const line = (id: string, title: string) => ({
  scope: 'notes' as const,
  id,
  title,
  tags: ['ops'],
  updated: '2026-11-30T09:00:00Z',
});
const entry = (id: string, body: string, managed = true): Entry => ({
  ...line(id, id),
  body,
  managed,
});
const policy = {
  identity: {},
  people: {},
  notes: { compactAfterEntries: 2 },
  projects: {},
};
const lines = [
  line('deploys-1', 'How deploys work'),
  line('deploys-2', 'Deploys'),
  line('lunch', 'Lunch order'),
];
const groupsAnswer = JSON.stringify({
  groups: [
    {
      ids: ['deploys-1', 'deploys-2'],
      title: 'How deploys work',
      tags: ['deploys'],
    },
  ],
});
const start: readonly Recorded[] = [
  { call: 'memory.prune', result: [{ scope: 'notes', id: 'old' }] },
  { call: 'memory.policy', result: policy },
  { call: 'memory.catalog', scope: 'notes', result: lines },
  {
    call: 'self.think',
    task: grouping,
    facts: lines.map(({ id, title, tags, updated }) => ({
      id,
      title,
      tags,
      updated,
    })),
    result: groupsAnswer,
  },
];

test('prunes, then merges entries about the same thing, writing before it forgets', async () => {
  const replayed = await replay(skills, {
    skill: 'tidy-memory',
    input: {},
    at,
    steps: [
      ...start,
      {
        call: 'memory.recall',
        scope: 'notes',
        id: 'deploys-1',
        result: entry('deploys-1', 'Run just deploy.'),
      },
      {
        call: 'memory.recall',
        scope: 'notes',
        id: 'deploys-2',
        result: entry('deploys-2', 'Deploys need a green CI.'),
      },
      {
        call: 'self.think',
        task: merging,
        facts: [
          {
            title: 'deploys-1',
            updated: '2026-11-30T09:00:00Z',
            body: 'Run just deploy.',
          },
          {
            title: 'deploys-2',
            updated: '2026-11-30T09:00:00Z',
            body: 'Deploys need a green CI.',
          },
        ],
        result: 'Run just deploy, once CI is green.',
      },
      {
        call: 'memory.remember',
        scope: 'notes',
        entry: {
          title: 'How deploys work',
          body: 'Run just deploy, once CI is green.',
          tags: ['deploys', 'ops'],
        },
        result: 'how-deploys-work',
      },
      { call: 'memory.forget', scope: 'notes', id: 'deploys-1', result: true },
      { call: 'memory.forget', scope: 'notes', id: 'deploys-2', result: true },
    ],
  });
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.unused).toBe(0);
  expect(replayed.ran.outcome).toEqual({
    kind: 'ok',
    output: {
      pruned: 1,
      merged: [
        {
          scope: 'notes',
          from: ['deploys-1', 'deploys-2'],
          into: 'how-deploys-work',
        },
      ],
      skipped: 0,
    },
  });
});

test("leaves a group alone when an entry isn't one it may rewrite", async () => {
  const replayed = await replay(skills, {
    skill: 'tidy-memory',
    input: {},
    at,
    steps: [
      ...start,
      {
        call: 'memory.recall',
        scope: 'notes',
        id: 'deploys-1',
        result: entry('deploys-1', 'x'),
      },
      {
        call: 'memory.recall',
        scope: 'notes',
        id: 'deploys-2',
        result: entry('deploys-2', 'y', false),
      },
    ],
  });
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.ran.outcome).toEqual({
    kind: 'ok',
    output: { pruned: 1, merged: [], skipped: 1 },
  });
});

test('reads only areas past their compactAfterEntries', async () => {
  const replayed = await replay(skills, {
    skill: 'tidy-memory',
    input: { scopes: ['notes'] },
    at,
    steps: [
      { call: 'memory.prune', result: [] },
      { call: 'memory.policy', result: policy },
      { call: 'memory.catalog', scope: 'notes', result: lines.slice(0, 2) },
    ],
  });
  expect(replayed.ran.outcome).toEqual({
    kind: 'ok',
    output: { pruned: 0, merged: [], skipped: 0 },
  });
});

test('takes groups only in the asked shape', () => {
  expect(parseGroups('{"groups":[{"ids":["a"],"title":"t"}]}')).toBeUndefined();
  expect(parseGroups('none')).toBeUndefined();
  expect(parseGroups('{"groups":[]}')).toEqual([]);
});
