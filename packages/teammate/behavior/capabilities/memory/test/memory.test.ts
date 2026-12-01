import { expect, test } from 'bun:test';
import { defaultLayout, layoutOf, MemoryConfig } from '../config.ts';
import { parse, render, slug } from '../entry.ts';
import {
  catalog,
  due,
  forget,
  prune,
  recall,
  remember,
  search,
} from '../index.ts';
import { keywordRanker } from '../search.ts';

const join = (...parts: readonly string[]) => parts.join('/');

const fake = (start: string) => {
  const files = new Map<string, string>();
  const times = new Map<string, Temporal.Instant>();
  let now = Temporal.Instant.from(start);
  const touch = (path: string) => times.set(path, now);
  return {
    files,
    seed: (path: string, text: string) => {
      files.set(path, text);
      touch(path);
    },
    advance: (days: number) => {
      now = now.add({ hours: days * 24 });
    },
    join,
    clock: { now: () => now },
    config: { root: '/repo' },
    state: {
      memory: (owner: string) => `/repo/state/memory/${owner}`,
      private: (owner: string) => `/repo/state/private/${owner}`,
      run: (owner: string) => `/repo/state/run/${owner}`,
    },
    disk: {
      read: async (path: string) => files.get(path),
      write: async (path: string, text: string) => {
        files.set(path, text);
        touch(path);
      },
      remove: async (path: string) => {
        files.delete(path);
      },
      exists: async (path: string) => files.has(path),
      modified: async (path: string) =>
        files.has(path) ? times.get(path) : undefined,
      list: async (directory: string) =>
        [...files.keys()]
          .filter((path) => path.startsWith(`${directory}/`))
          .map((path) => path.slice(directory.length + 1))
          .filter((name) => !name.includes('/'))
          .sort(),
    },
  };
};

test('remember then recall returns the entry, and the same title replaces it', async () => {
  const context = fake('2026-12-01T10:00:00Z');
  const { id } = await remember(context, {
    scope: 'projects',
    title: 'Launch plan',
    body: 'Ship the beta on Friday.',
    tags: ['launch', 'beta', 'launch'],
  });
  expect(id).toBe('launch-plan');
  expect(context.files.get('/repo/state/memory/projects/launch-plan.md')).toBe(
    [
      '---',
      'id: launch-plan',
      'title: Launch plan',
      'tags: launch, beta',
      'updated: 2026-12-01T10:00:00Z',
      '---',
      '',
      'Ship the beta on Friday.',
      '',
    ].join('\n')
  );
  context.advance(1);
  await remember(context, {
    scope: 'projects',
    title: 'Launch plan',
    body: 'Moved to Monday.',
  });
  expect(await recall(context, { scope: 'projects', id })).toEqual({
    scope: 'projects',
    id: 'launch-plan',
    title: 'Launch plan',
    tags: [],
    updated: '2026-12-02T10:00:00Z',
    body: 'Moved to Monday.',
    managed: true,
  });
  expect(
    await recall(context, { scope: 'projects', id: 'nope' })
  ).toBeUndefined();
});

test('the default layout puts people in the private bucket and notes in shared memory', async () => {
  const context = fake('2026-12-01T10:00:00Z');
  await remember(context, {
    scope: 'people',
    title: 'Ada',
    body: 'Prefers short messages.',
  });
  await remember(context, {
    scope: 'notes',
    title: 'Waiting',
    body: 'On the invoice.',
  });
  expect([...context.files.keys()].sort()).toEqual([
    '/repo/state/memory/shared/waiting.md',
    '/repo/state/private/people/ada.md',
  ]);
});

test('config/memory.json moves an area, sets a limit, and a broken or overlapping one fails loudly', async () => {
  const context = fake('2026-12-01T10:00:00Z');
  context.files.set(
    '/repo/config/memory.json',
    JSON.stringify({
      version: 1,
      areas: { projects: { directory: 'work', maxEntryBytes: 200 } },
    })
  );
  await remember(context, { scope: 'projects', title: 'Plan', body: 'Short.' });
  expect(context.files.has('/repo/state/memory/work/plan.md')).toBe(true);
  await expect(
    remember(context, {
      scope: 'projects',
      title: 'Big',
      body: 'x'.repeat(300),
    })
  ).rejects.toThrow('over the 200');
  expect(() =>
    layoutOf(
      MemoryConfig.parse({ areas: { projects: { directory: 'shared' } } })
    )
  ).toThrow(
    'notes and projects share memory/shared'.replace(
      'notes and projects',
      'notes and projects'
    )
  );
  context.files.set('/repo/config/memory.json', '{"areas":{"mood":{}}}');
  await expect(recall(context, { scope: 'notes', id: 'x' })).rejects.toThrow();
});

test('a file the area had before is read but never replaced or forgotten', async () => {
  const context = fake('2026-12-01T10:00:00Z');
  context.seed(
    '/repo/state/memory/shared/notes.md',
    '# Notes\n\nWaiting on the invoice.\n'
  );
  const entry = await recall(context, { scope: 'notes', id: 'notes' });
  expect(entry).toMatchObject({
    title: 'Notes',
    managed: false,
    body: '# Notes\n\nWaiting on the invoice.',
  });
  await expect(
    remember(context, { scope: 'notes', title: 'Notes', body: 'x' })
  ).rejects.toThrow('did not write with remember');
  await expect(
    forget(context, { scope: 'notes', id: 'notes' })
  ).rejects.toThrow('did not write with remember');
  expect((await search(context, { query: 'invoice' }))[0]?.id).toBe('notes');
});

test('ids are checked so a path cannot escape the area', async () => {
  const context = fake('2026-12-01T10:00:00Z');
  await expect(
    remember(context, {
      scope: 'notes',
      title: 'x',
      body: 'y',
      id: '../../etc/passwd',
    })
  ).rejects.toThrow('is not an id');
  await expect(recall(context, { scope: 'notes', id: '../x' })).rejects.toThrow(
    'is not an id'
  );
  await expect(
    remember(context, { scope: 'notes', title: '   ', body: 'y' })
  ).rejects.toThrow('title: empty');
  await expect(
    remember(context, { scope: 'notes', title: '!!!', body: 'y' })
  ).rejects.toThrow('is not an id');
});

test('search ranks title and tag matches over body mentions, within a scope or across', async () => {
  const context = fake('2026-12-01T10:00:00Z');
  await remember(context, {
    scope: 'projects',
    title: 'Billing rewrite',
    body: 'Move invoices to the new ledger.',
    tags: ['stripe'],
  });
  await remember(context, {
    scope: 'notes',
    title: 'Standup',
    body: 'Mentioned the billing rewrite once, in passing.',
  });
  await remember(context, {
    scope: 'people',
    title: 'Ada',
    body: 'Likes coffee.',
  });
  const hits = await search(context, { query: 'billing rewrite' });
  expect(hits.map(({ scope, id }) => `${scope}/${id}`)).toEqual([
    'projects/billing-rewrite',
    'notes/standup',
  ]);
  expect(hits[1]?.snippet).toBe(
    'Mentioned the billing rewrite once, in passing.'
  );
  expect(
    (await search(context, { query: 'stripe' })).map(({ id }) => id)
  ).toEqual(['billing-rewrite']);
  expect(await search(context, { query: 'billing', scope: 'people' })).toEqual(
    []
  );
  expect((await search(context, { query: 'invoice' }))[0]?.id).toBe(
    'billing-rewrite'
  );
  await expect(search(context, { query: '  ' })).rejects.toThrow(
    'query: empty'
  );
});

test('catalog lists newest first without bodies; the index follows edits and removals', async () => {
  const context = fake('2026-12-01T10:00:00Z');
  await remember(context, { scope: 'notes', title: 'First', body: 'alpha' });
  context.advance(1);
  await remember(context, { scope: 'notes', title: 'Second', body: 'beta' });
  expect(
    (await catalog(context, { scope: 'notes' })).map(({ id }) => id)
  ).toEqual(['second', 'first']);
  context.advance(1);
  await remember(context, { scope: 'notes', title: 'First', body: 'gamma' });
  expect((await search(context, { query: 'gamma' }))[0]?.id).toBe('first');
  expect(await search(context, { query: 'alpha' })).toEqual([]);
  expect(await forget(context, { scope: 'notes', id: 'first' })).toBe(true);
  expect(await forget(context, { scope: 'notes', id: 'first' })).toBe(false);
  expect(
    (await catalog(context, { scope: 'notes' })).map(({ id }) => id)
  ).toEqual(['second']);
  expect(await search(context, { query: 'gamma' })).toEqual([]);
});

test('the index is read again only for files that changed', async () => {
  const context = fake('2026-12-01T10:00:00Z');
  await remember(context, { scope: 'notes', title: 'One', body: 'alpha' });
  await remember(context, { scope: 'notes', title: 'Two', body: 'beta' });
  await catalog(context, { scope: 'notes' });
  const reads: string[] = [];
  const read = context.disk.read;
  context.disk.read = async (path: string) => {
    reads.push(path);
    return read(path);
  };
  await catalog(context, { scope: 'notes' });
  expect(reads).toEqual([
    '/repo/config/memory.json',
    '/repo/state/run/memory/index.json',
  ]);
  context.advance(1);
  await remember(context, { scope: 'notes', title: 'Two', body: 'delta' });
  reads.length = 0;
  await catalog(context, { scope: 'notes' });
  expect(reads).toContain('/repo/state/memory/shared/two.md');
  expect(reads).not.toContain('/repo/state/memory/shared/one.md');
});

test('prune removes only remembered entries past their area retention', async () => {
  const context = fake('2026-12-01T10:00:00Z');
  context.files.set(
    '/repo/config/memory.json',
    JSON.stringify({ areas: { notes: { retentionDays: 30 } } })
  );
  context.seed('/repo/state/memory/shared/notes.md', '# Notes\n\nold file\n');
  await remember(context, { scope: 'notes', title: 'Old', body: 'x' });
  await remember(context, { scope: 'projects', title: 'Kept', body: 'y' });
  context.advance(20);
  await remember(context, { scope: 'notes', title: 'Newer', body: 'z' });
  context.advance(20);
  expect(await prune(context)).toEqual([{ scope: 'notes', id: 'old' }]);
  expect(
    (await catalog(context, { scope: 'notes' })).map(({ id }) => id).sort()
  ).toEqual(['newer', 'notes']);
  expect((await catalog(context, { scope: 'projects' })).length).toBe(1);
});

test('due is pure: it needs a retention and a managed entry', () => {
  const now = Temporal.Instant.from('2026-12-31T00:00:00Z');
  const entry = {
    scope: 'notes',
    id: 'a',
    title: 'a',
    tags: [],
    updated: '2026-12-01T00:00:00Z',
    body: '',
    managed: true,
  } as const;
  const layout = {
    ...defaultLayout,
    notes: { ...defaultLayout.notes, retentionDays: 29 },
  };
  expect(due(layout, [entry], now)).toEqual([entry]);
  expect(due(layout, [{ ...entry, managed: false }], now)).toEqual([]);
  expect(due(defaultLayout, [entry], now)).toEqual([]);
});

test('entry files round-trip and a title may hold a colon', () => {
  const text = render({
    id: 'a',
    title: 'Plan: v2',
    tags: ['x', 'y'],
    updated: '2026-12-01T10:00:00Z',
    body: 'Body\n\nMore',
  });
  expect(parse('notes', 'a', text, 'mod')).toEqual({
    scope: 'notes',
    id: 'a',
    title: 'Plan: v2',
    tags: ['x', 'y'],
    updated: '2026-12-01T10:00:00Z',
    body: 'Body\n\nMore',
    managed: true,
  });
  expect(slug('  Hello, World! ')).toBe('hello-world');
  expect(slug('???')).toBeUndefined();
});

test('a ranker can be swapped in', async () => {
  const context = {
    ...fake('2026-12-01T10:00:00Z'),
    ranker: (_: string, candidates: readonly { key: string }[]) =>
      candidates.map(({ key }) => ({ key, score: 1 })),
  };
  await remember(context, { scope: 'notes', title: 'One', body: 'alpha' });
  expect((await search(context, { query: 'unrelated words' })).length).toBe(1);
  expect(keywordRanker('x', [])).toEqual([]);
});
