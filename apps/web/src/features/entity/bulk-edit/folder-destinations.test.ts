import type { FolderRow } from '@queries/storage/folder-list';
import { describe, expect, it } from 'vitest';
import type { EntityData } from '../types/entity';
import {
  activeSearchIndex,
  entitiesToMove,
  type FolderPickerView,
  type FolderTreeKey,
  firstSearchKey,
  folderPicker,
  folderTreeKeyStep,
  indexFolders,
  initialFolderView,
  newFolderParentKey,
  ROOT_KEY,
  reconcileFolderView,
  rowShown,
  searchFolderRows,
  searchRowKey,
  toggleFolder,
  visibleFolders,
} from './folder-destinations';

const folder = (
  id: string,
  name: string,
  options: { parentId?: string; userId?: string; createdAt?: string } = {}
): FolderRow => ({
  id,
  name,
  parentId: options.parentId,
  userId: options.userId ?? 'macro|me',
  createdAt: options.createdAt,
});

const doc = (id: string, projectId?: string): EntityData => ({
  id,
  type: 'document',
  name: id,
  ownerId: 'macro|me',
  projectId,
});

const folderRow = (id: string, projectId?: string): EntityData => ({
  id,
  type: 'project',
  name: id,
  ownerId: 'macro|me',
  projectId,
});

describe('entitiesToMove', () => {
  const folders = indexFolders([
    folder('work', 'Work'),
    folder('q4', 'Q4', { parentId: 'work' }),
    folder('notes', 'Notes', { parentId: 'q4' }),
  ]);

  it('skips what the folder already holds', () => {
    const inside = doc('inside', 'q4');
    const outside = doc('outside', 'work');

    expect(entitiesToMove([inside, outside], 'q4', folders)).toEqual([outside]);
    expect(entitiesToMove([inside], 'q4', folders)).toEqual([]);
  });

  it('refuses to put a folder inside itself or anything under it', () => {
    const work = folderRow('work');

    expect(entitiesToMove([work], 'work', folders)).toEqual([]);
    expect(entitiesToMove([work], 'notes', folders)).toEqual([]);
    expect(entitiesToMove([doc('a'), work], 'notes', folders)).toEqual([]);
  });

  it('lets a folder move into an unrelated one', () => {
    const notes = folderRow('notes', 'q4');

    expect(entitiesToMove([notes], 'work', folders)).toEqual([notes]);
  });

  it('survives a parent loop in the folder data', () => {
    const looped = indexFolders([
      folder('a', 'A', { parentId: 'b' }),
      folder('b', 'B', { parentId: 'a' }),
    ]);

    expect(entitiesToMove([doc('item')], 'a', looped)).toHaveLength(1);
  });
});

const picker = (
  folders: readonly FolderRow[],
  entities: readonly EntityData[] = [doc('item')]
) =>
  folderPicker({
    folders,
    userId: 'macro|me',
    entities,
    rootName: 'My Drive',
    sharedName: 'Shared folders',
  });

const TREE = [
  folder('work', 'Work'),
  folder('q4', 'Q4', { parentId: 'work' }),
  folder('notes', 'Notes', { parentId: 'q4' }),
  folder('home', 'Home'),
  folder('team', 'Team', { userId: 'macro|teammate' }),
  folder('specs', 'Specs', { userId: 'macro|teammate', parentId: 'team' }),
];

describe('folderPicker', () => {
  it('puts owned folders under My Drive and shared ones after it', () => {
    const tree = picker(TREE);

    expect(tree.root.children.map((f) => f.name)).toEqual(['Home', 'Work']);
    expect(tree.shared.map((f) => f.name)).toEqual(['Team']);
    expect(tree.byKey.get('notes')?.path).toEqual(['My Drive', 'Work', 'Q4']);
    expect(tree.byKey.get('specs')?.path).toEqual(['Shared folders', 'Team']);
  });

  it('marks where the items are, the moved folder, and what is under it', () => {
    const tree = picker(TREE, [folderRow('q4', 'work')]);
    const state = (key: string) => tree.byKey.get(key)?.state;

    expect(state('work')).toBe('current');
    expect(state('q4')).toBe('moving');
    expect(state('notes')).toBe('inside-moving');
    expect(state(ROOT_KEY)).toBe('available');
    expect(state('home')).toBe('available');
  });

  it('hides folders that back a project, still marking what is under a moved one', () => {
    const folders = [
      folder('work', 'Work'),
      {
        ...folder('launch', 'Launch', { parentId: 'work' }),
        initiativeId: 'p1',
      },
      folder('assets', 'Assets', { parentId: 'launch' }),
    ];
    const moving = [folderRow('work')];
    const hidden = folderPicker({
      folders,
      userId: 'macro|me',
      entities: moving,
      rootName: 'My Drive',
      sharedName: 'Shared folders',
      hideProjectFolders: true,
    });

    expect(hidden.byKey.has('launch')).toBe(false);
    expect(hidden.byKey.get('assets')?.state).toBe('inside-moving');
    expect(picker(folders, moving).byKey.get('launch')?.initiativeId).toBe(
      'p1'
    );
  });

  it('marks My Drive current when nothing is in a folder', () => {
    expect(picker(TREE, [doc('loose')]).root.state).toBe('current');
  });

  it('marks nothing current, or chosen, for an item whose data has no folder', () => {
    // Quick Access's entries carry no folder field.
    const recent: EntityData = {
      id: 'recent',
      type: 'document',
      name: 'recent',
      ownerId: 'macro|me',
    };
    const tree = picker(TREE, [recent]);
    const view = initialFolderView(tree, {
      entities: [recent],
      openFolderIds: [],
    });

    expect(tree.root.state).toBe('available');
    expect(tree.byKey.get('work')?.state).toBe('available');
    expect(view.active).toBeUndefined();
  });
});

describe('initialFolderView', () => {
  it('opens on the items’ folder with the rows above it expanded', () => {
    const tree = picker(TREE, [doc('a', 'notes'), doc('b', 'notes')]);
    const view = initialFolderView(tree, {
      entities: [doc('a', 'notes'), doc('b', 'notes')],
      openFolderIds: [],
    });

    expect(view.active).toBe('notes');
    expect(visibleFolders(tree, view.expanded).map((f) => f.key)).toEqual([
      ROOT_KEY,
      'home',
      'work',
      'q4',
      'notes',
      'team',
    ]);
  });

  it('reveals folders open in a split and starts on My Drive when items are spread out', () => {
    const entities = [doc('a', 'home'), doc('b', 'work')];
    const view = initialFolderView(picker(TREE, entities), {
      entities,
      openFolderIds: ['specs'],
    });

    expect(view.active).toBe(ROOT_KEY);
    expect(view.expanded).toEqual([ROOT_KEY, 'team']);
  });

  it('chooses nothing while the items’ one folder is not listed yet', () => {
    const entities = [doc('a', 'notes')];
    const loading = initialFolderView(picker([], entities), {
      entities,
      openFolderIds: [],
    });

    expect(loading).toEqual({ expanded: [ROOT_KEY], active: undefined });
  });

  it('chooses nothing when any item’s folder is not known', () => {
    // At My Drive's root, and a Quick Access entry with no folder field.
    const atRoot = doc('a');
    const unknown: EntityData = {
      id: 'b',
      type: 'document',
      name: 'b',
      ownerId: 'macro|me',
    };
    const entities = [atRoot, unknown];
    const view = initialFolderView(picker(TREE, entities), {
      entities,
      openFolderIds: [],
    });

    expect(view.active).toBeUndefined();
  });
});

describe('rowShown', () => {
  const tree = picker(TREE);

  it('is true only when every row above it is open', () => {
    expect(rowShown(tree, [ROOT_KEY, 'work'], 'q4')).toBe(true);
    expect(rowShown(tree, [ROOT_KEY, 'q4'], 'q4')).toBe(false);
    expect(rowShown(tree, ['work', 'q4'], 'q4')).toBe(false);
    expect(rowShown(tree, [], ROOT_KEY)).toBe(true);
    expect(rowShown(tree, [ROOT_KEY, 'work'], 'gone')).toBe(false);
  });
});

describe('folderTreeKeyStep', () => {
  const tree = picker(TREE);
  const press = (view: FolderPickerView, ...keys: FolderTreeKey[]) =>
    keys.reduce((next, key) => folderTreeKeyStep(tree, next, key), view);
  const start: FolderPickerView = { expanded: [ROOT_KEY], active: ROOT_KEY };

  it('walks the visible rows across both sections', () => {
    expect(press(start, 'ArrowDown').active).toBe('home');
    expect(press(start, 'ArrowDown', 'ArrowDown', 'ArrowDown').active).toBe(
      'team'
    );
    expect(press(start, 'End').active).toBe('team');
    expect(press(start, 'End', 'Home').active).toBe(ROOT_KEY);
    expect(press(start, 'ArrowUp')).toBe(start);
  });

  it('returns the same view when a key changes nothing', () => {
    const loading = picker([]);
    const onRoot: FolderPickerView = { expanded: [ROOT_KEY], active: ROOT_KEY };

    for (const key of ['Home', 'End', 'ArrowUp', 'ArrowDown'] as const) {
      expect(folderTreeKeyStep(loading, onRoot, key)).toBe(onRoot);
    }
  });

  it('chooses the first row, or the last for ArrowUp and End, when none is chosen', () => {
    const none: FolderPickerView = { expanded: [ROOT_KEY], active: undefined };

    expect(press(none, 'ArrowDown').active).toBe(ROOT_KEY);
    expect(press(none, 'Home').active).toBe(ROOT_KEY);
    expect(press(none, 'ArrowUp').active).toBe('team');
    expect(press(none, 'End').active).toBe('team');
  });

  it('opens a row, steps into it, then out and closes it', () => {
    const onWork = { ...start, active: 'work' };
    const opened = press(onWork, 'ArrowRight');

    expect(opened).toEqual({ expanded: [ROOT_KEY, 'work'], active: 'work' });
    expect(press(opened, 'ArrowRight').active).toBe('q4');
    expect(press(opened, 'ArrowRight', 'ArrowLeft').active).toBe('work');
    expect(press(opened, 'ArrowLeft')).toEqual(onWork);
  });

  it('leaves a row without children alone on ArrowRight', () => {
    const onHome = { ...start, active: 'home' };

    expect(press(onHome, 'ArrowRight')).toEqual(onHome);
  });
});

describe('toggleFolder', () => {
  it('chooses the row it closes when the chosen row was inside it', () => {
    const tree = picker(TREE);
    const view = { expanded: [ROOT_KEY, 'work', 'q4'], active: 'notes' };

    expect(toggleFolder(tree, view, 'work')).toEqual({
      expanded: [ROOT_KEY, 'q4'],
      active: 'work',
    });
    expect(toggleFolder(tree, view, 'home').expanded).toContain('home');
  });
});

describe('reconcileFolderView', () => {
  it('keeps the chosen row on screen when the folder list changes', () => {
    const view = { expanded: [ROOT_KEY, 'work'], active: 'q4' };

    expect(reconcileFolderView(picker(TREE), view)).toBe(view);

    // Q4 moved under Home in another tab: Home opens so Q4 stays in view.
    const moved = TREE.map((f) =>
      f.id === 'q4' ? folder('q4', 'Q4', { parentId: 'home' }) : f
    );
    const next = reconcileFolderView(picker(moved), view);
    expect(next.active).toBe('q4');
    expect(
      visibleFolders(picker(moved), next.expanded).map((f) => f.key)
    ).toContain('q4');
  });

  it('chooses nothing once the chosen folder is gone', () => {
    const gone = TREE.filter((f) => f.id !== 'home');

    expect(
      reconcileFolderView(picker(gone), {
        expanded: [ROOT_KEY],
        active: 'home',
      })
    ).toEqual({ expanded: [ROOT_KEY], active: undefined });
  });
});

describe('newFolderParentKey', () => {
  it('creates inside an owned folder not being moved, else in My Drive', () => {
    const tree = picker(TREE, [folderRow('q4', 'work')]);

    expect(newFolderParentKey(tree, 'home')).toBe('home');
    expect(newFolderParentKey(tree, 'work')).toBe('work');
    expect(newFolderParentKey(tree, 'q4')).toBe(ROOT_KEY);
    expect(newFolderParentKey(tree, 'notes')).toBe(ROOT_KEY);
    expect(newFolderParentKey(tree, 'team')).toBe(ROOT_KEY);
    expect(newFolderParentKey(tree, undefined)).toBe(ROOT_KEY);
    // The items' own folder can't take them, but can hold the new folder.
    const current = picker(TREE, [doc('a', 'home')]);
    expect(current.byKey.get('home')?.state).toBe('current');
    expect(newFolderParentKey(current, 'home')).toBe('home');
  });
});

describe('searchFolderRows', () => {
  const tree = picker([
    folder('roadmap', 'Roadmap'),
    folder('road', 'Road', { userId: 'macro|teammate' }),
    folder('broad', 'Broad strokes'),
    folder('unrelated', 'Invoices'),
    folder('a-notes', 'Notes', { parentId: 'roadmap' }),
    folder('b-notes', 'Notes', { parentId: 'unrelated' }),
  ]);
  const rows = (query: string, openFolderIds: string[] = []) =>
    searchFolderRows(tree, query, openFolderIds).map((row) =>
      row.kind === 'folder' ? row.folder.name : `create:${row.name}`
    );

  it('lists nothing until something is typed', () => {
    expect(rows('  ')).toEqual([]);
  });

  it('puts better name matches ahead of an open folder', () => {
    expect(rows('road', ['broad']).slice(0, 3)).toEqual([
      'Road',
      'Roadmap',
      'Broad strokes',
    ]);
  });

  it('tells same-named folders apart by their path', () => {
    const paths = searchFolderRows(tree, 'notes', []).map((row) =>
      row.kind === 'folder' ? row.folder.path.join(' / ') : row.name
    );

    expect(paths.toSorted()).toEqual([
      'My Drive / Invoices',
      'My Drive / Roadmap',
    ]);
  });

  it('offers to create a folder unless the name is taken', () => {
    expect(rows('road')).not.toContain('create:road');
    expect(rows('Inv')).toEqual(['Invoices', 'create:Inv']);
    expect(rows('  Plans ')).toEqual(['create:Plans']);
    expect(rows('my drive')).toEqual(['My Drive', 'create:my drive']);
  });
});

describe('activeSearchIndex', () => {
  const tree = picker(
    [folder('road', 'Road'), folder('roadmap', 'Roadmap')],
    [doc('item', 'road')]
  );

  it('starts on the first result that can take the items', () => {
    const rows = searchFolderRows(tree, 'road', []);

    expect(rows[0]?.kind === 'folder' && rows[0].folder.key).toBe('road');
    expect(activeSearchIndex(rows, firstSearchKey(rows))).toBe(1);
  });

  it('keeps the chosen result when the results refresh around it', () => {
    const before = searchFolderRows(tree, 'road', []);
    const chosen = before[1];
    if (!chosen) throw new Error('expected two results');
    const grown = picker(
      [
        folder('road', 'Road'),
        folder('roads', 'Roads'),
        folder('roadmap', 'Roadmap'),
      ],
      [doc('item', 'road')]
    );
    const after = searchFolderRows(grown, 'road', []);
    const index = activeSearchIndex(after, searchRowKey(chosen));

    expect(after[index] && searchRowKey(after[index])).toBe('roadmap');
  });

  it('chooses nothing once the chosen result is gone', () => {
    // Typed before the folders loaded: the create row was the only result.
    const before = searchFolderRows(picker([]), 'Road', []);
    const after = searchFolderRows(tree, 'Road', []);

    expect(activeSearchIndex(after, firstSearchKey(before))).toBe(-1);
  });
});
