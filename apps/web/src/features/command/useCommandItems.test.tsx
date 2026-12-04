import type {
  Bucket,
  QuickAccessItem,
  QuickAccessListOptions,
} from '@core/context/quickAccess/types';
import type { CommandWithInfo } from '@core/hotkey/getCommands';
import { TOKENS } from '@core/hotkey/tokens';
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';

const fixtures = vi.hoisted(() => {
  const project: QuickAccessItem = {
    id: 'launch',
    kind: 'entity',
    bucket: 'initiative',
    searchText: 'Launch',
    sortTimestamp: 1,
    timestamps: {},
    data: {
      id: 'launch',
      type: 'initiative',
      name: 'Launch',
      ownerId: 'owner',
    },
  };
  return {
    commands: [] as CommandWithInfo[],
    requests: [] as Bucket[][],
    project,
    projects: (): QuickAccessItem[] => [project],
  };
});

vi.mock('@queries/team/members', () => ({
  useTeamMembers: () => ({
    users: () => [],
    isLoading: () => false,
    isError: () => false,
  }),
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|viewer@macro.com',
}));
vi.mock('@core/context/quickAccess', () => ({
  exclude: () => [],
  useQuickAccess: () => ({
    useList: (options: Bucket | QuickAccessListOptions) => {
      if (typeof options === 'string') return { items: () => [] };
      fixtures.requests.push([...options.buckets]);
      return {
        items: () =>
          options.buckets.includes('initiative') ? fixtures.projects() : [],
        isLoading: () => false,
        hasMore: () => false,
        isLoadingMore: () => false,
        error: () => undefined,
        loadMore: async () => {},
      };
    },
    usesRecordSelection: () => false,
    usesSearchProjection: () => true,
  }),
}));
vi.mock('@core/hotkey/getCommands', () => ({
  getActiveCommandsFromScope: (scope: string) =>
    scope === 'root' ? fixtures.commands : [],
}));
vi.mock('@core/hotkey/state', () => ({
  activeScope: () => 'root',
  hotkeyScopeTree: new Map(),
}));

vi.mock('./rank-command-search-items', async (importOriginal) => {
  const actual =
    await importOriginal<typeof import('./rank-command-search-items')>();
  return {
    ...actual,
    rankCommandSearchItems: vi.fn(actual.rankCommandSearchItems),
  };
});

import { rankCommandSearchItems } from './rank-command-search-items';
import { trackCommandUsage } from './recency';
import type { CategoryFilter } from './types';
import { useCommandItems } from './useCommandItems';

afterEach(() => {
  cleanup();
  fixtures.requests = [];
  fixtures.projects = () => [fixtures.project];
  vi.mocked(rankCommandSearchItems).mockClear();
});

const createCommands: CommandWithInfo[] = [
  {
    hotkeyToken: TOKENS.create.initiative,
    description: 'Create project',
    scopeId: 'root',
    scopeLevel: 0,
    hotkeyIsShadowed: false,
    runWithInputFocused: false,
  },
  {
    hotkeyToken: TOKENS.create.project,
    description: 'Create folder',
    scopeId: 'root',
    scopeLevel: 0,
    hotkeyIsShadowed: false,
    runWithInputFocused: false,
  },
];

it('lists Projects from Quick Access with project creation beside Folder', () => {
  const [category, setCategory] = createSignal<CategoryFilter>('projects');
  fixtures.commands = createCommands;
  let source!: ReturnType<typeof useCommandItems>;
  render(() => {
    source = useCommandItems(() => '', category, {
      searchActive: () => true,
    });
    return null;
  });
  const ids = () => source.items().map((item) => item.id);

  expect(fixtures.requests.at(-1)).toEqual(['initiative']);
  expect(ids()).toEqual(['launch', 'new-project']);
  setCategory('commands');
  expect(ids()).toEqual(['command-Create-project', 'command-Create-folder']);
});

it('adds projects to All only for typed queries', () => {
  const [query, setQuery] = createSignal('');
  render(() => {
    useCommandItems(query, () => 'all', { searchActive: () => true }).items();
    return null;
  });

  expect(fixtures.requests.at(-1)).not.toContain('initiative');
  setQuery('launch');
  expect(fixtures.requests.at(-1)).toContain('initiative');
});

it('ranks a short All query once when no command matches it', () => {
  fixtures.commands = createCommands;
  let source!: ReturnType<typeof useCommandItems>;
  render(() => {
    source = useCommandItems(
      () => 'lau',
      () => 'all',
      { searchActive: () => true }
    );
    return null;
  });

  expect(source.items().map((item) => item.id)).toEqual([
    'search:all:lau',
    'launch',
  ]);
  expect(rankCommandSearchItems).toHaveBeenCalledTimes(1);
});

it('ranks again only when a republished list holds different rows', () => {
  fixtures.commands = [];
  const [projects, setProjects] = createSignal<QuickAccessItem[]>([
    fixtures.project,
  ]);
  fixtures.projects = projects;
  let source!: ReturnType<typeof useCommandItems>;
  render(() => {
    source = useCommandItems(
      () => 'launch',
      () => 'all',
      { searchActive: () => true }
    );
    return null;
  });
  const names = () =>
    source
      .items()
      .flatMap((item) => (item.kind === 'entity' ? [item.data.name] : []));

  expect(names()).toEqual(['Launch']);
  expect(rankCommandSearchItems).toHaveBeenCalledTimes(1);

  setProjects([
    {
      id: 'launch',
      kind: 'entity',
      bucket: 'initiative',
      searchText: 'Launch',
      sortTimestamp: 1,
      timestamps: {},
      data: {
        id: 'launch',
        type: 'initiative',
        name: 'Launch',
        ownerId: 'owner',
      },
    },
  ]);
  expect(names()).toEqual(['Launch']);
  expect(rankCommandSearchItems).toHaveBeenCalledTimes(1);

  setProjects([
    {
      id: 'launch',
      kind: 'entity',
      bucket: 'initiative',
      searchText: 'Launch week',
      sortTimestamp: 1,
      timestamps: {},
      data: {
        id: 'launch',
        type: 'initiative',
        name: 'Launch week',
        ownerId: 'owner',
      },
    },
  ]);
  expect(names()).toEqual(['Launch week']);
  expect(rankCommandSearchItems).toHaveBeenCalledTimes(2);
});

const command = (
  description: string,
  extra: Partial<CommandWithInfo> = {}
): CommandWithInfo => ({
  description,
  scopeId: 'root',
  scopeLevel: 0,
  hotkeyIsShadowed: false,
  runWithInputFocused: false,
  ...extra,
});

const project = (id: string, name: string): QuickAccessItem => ({
  id,
  kind: 'entity',
  bucket: 'initiative',
  searchText: name,
  sortTimestamp: 1,
  timestamps: {},
  data: { id, type: 'initiative', name, ownerId: 'owner' },
});

function idsFor(query: string, commands: CommandWithInfo[], names: string[]) {
  fixtures.commands = commands;
  const projects = names.map((name, index) => project(`p${index}`, name));
  fixtures.projects = () => projects;
  let source!: ReturnType<typeof useCommandItems>;
  render(() => {
    source = useCommandItems(
      () => query,
      () => 'all',
      { searchActive: () => true }
    );
    return null;
  });
  return source.items().map((item) => item.id);
}

it.each([
  {
    query: 'out',
    name: 'Outpost launch',
    commands: [command('Logout'), command('Go to Routines')],
    expected: ['search:all:out', 'p0'],
    after: ['command-Logout', 'command-Go-to-Routines'],
  },
  {
    query: 'em',
    name: 'Email campaigns',
    commands: [command('Change theme'), command('Go to Email')],
    expected: ['search:all:em', 'command-Go-to-Email', 'p0'],
    after: ['command-Change-theme'],
  },
])(
  'lists $name before commands $query matches only inside a word',
  ({ query, name, commands, expected, after }) => {
    const ids = idsFor(query, commands, [name]);

    expect(ids.slice(0, expected.length)).toEqual(expected);
    for (const id of after) {
      expect(ids.indexOf(id)).toBeGreaterThan(expected.length - 1);
    }
  }
);

it('lists first a command a short query starts a keyword of', () => {
  const ids = idsFor(
    'add',
    [command('Create task', { keywords: ['new', 'make', 'add'] })],
    ['Address book']
  );

  expect(ids).toEqual(['search:all:add', 'command-Create-task', 'p0']);
});

it('lists first a command a short query in a script without spaces matches', () => {
  const ids = idsFor('设置', [command('显示/隐藏设置')], ['设置页面']);

  expect(ids).toEqual(['search:all:设置', 'command-显示/隐藏设置', 'p0']);
});

it('keeps a used command that a short query starts a later word of first', () => {
  trackCommandUsage('command-Go-to-Settings');
  const ids = idsFor(
    'set',
    [
      command('Set default dark theme'),
      command('MCP setup', { tags: ['mcp', 'setup'] }),
      command('Go to Settings'),
    ],
    ['Settings page']
  );

  expect(ids.slice(0, 2)).toEqual(['search:all:set', 'command-Go-to-Settings']);
  expect(ids.indexOf('p0')).toBe(4);
});
