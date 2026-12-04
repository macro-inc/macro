import { describe, expect, it } from 'vitest';
import {
  buildFolderTree,
  filterBackingFolders,
  filterFolderTree,
  folderAncestors,
  isDescendantFolder,
} from './folder-tree';

const folders = [
  { id: 'root', name: 'Design' },
  { id: 'child', name: 'Wireframes', parentId: 'root' },
  { id: 'nested', name: 'Drive', parentId: 'child' },
  { id: 'orphan', name: 'Assets', parentId: 'inaccessible' },
];

describe('Drive folder navigation', () => {
  it('builds nested folders and keeps folders whose parents are inaccessible', () => {
    const tree = buildFolderTree(folders);
    expect(tree.map((node) => node.id)).toEqual(['orphan', 'root']);
    expect(tree[1].children[0].children[0].id).toBe('nested');
  });
  it('searches descendants without losing their ancestors', () => {
    const matches = filterFolderTree(buildFolderTree(folders), ' dRiVe ');
    expect(matches.map((node) => node.id)).toEqual(['root']);
    expect(matches[0].children[0].children[0].id).toBe('nested');
    expect(filterFolderTree(buildFolderTree(folders), 'absent')).toEqual([]);
  });
  it('keeps a folder still being created, and its ancestors, through a search', () => {
    const creating = [
      ...folders,
      { id: 'optimistic-folder-1', name: 'Q3 plans', parentId: 'child' },
      { id: 'optimistic-folder-2', name: 'Budgets' },
    ];
    const matches = filterFolderTree(buildFolderTree(creating), 'assets');
    expect(matches.map((node) => node.id)).toEqual([
      'orphan',
      'optimistic-folder-2',
      'root',
    ]);
    expect(matches[2].children[0].children.map((node) => node.id)).toEqual([
      'optimistic-folder-1',
    ]);
  });
  it('orders breadcrumb ancestors and tolerates broken/cyclic hierarchies', () => {
    expect(
      folderAncestors(folders, 'nested').map((folder) => folder.id)
    ).toEqual(['root', 'child', 'nested']);
    const cyclic = [
      { id: 'a', name: 'A', parentId: 'b' },
      { id: 'b', name: 'B', parentId: 'a' },
    ];
    expect(buildFolderTree(cyclic)).toHaveLength(2);
    expect(folderAncestors(cyclic, 'a')).toHaveLength(2);
    expect(folderAncestors(folders, 'missing')).toEqual([]);
  });

  it('detects self and descendant folders for cycle prevention', () => {
    expect(isDescendantFolder(folders, 'root', 'root')).toBe(true);
    expect(isDescendantFolder(folders, 'root', 'child')).toBe(true);
    expect(isDescendantFolder(folders, 'root', 'nested')).toBe(true);
    expect(isDescendantFolder(folders, 'child', 'root')).toBe(false);
    expect(isDescendantFolder(folders, 'root', 'orphan')).toBe(false);
    expect(isDescendantFolder(folders, 'root', null)).toBe(false);
    const cyclic = [
      { id: 'a', name: 'A', parentId: 'b' },
      { id: 'b', name: 'B', parentId: 'a' },
    ];
    expect(isDescendantFolder(cyclic, 'a', 'b')).toBe(true);
    expect(isDescendantFolder(cyclic, 'other', 'a')).toBe(false);
  });

  it('hides project-backed folders when enable-project-folders is off', () => {
    const mixed = [
      { id: 'plain', name: 'Clients', initiativeId: null },
      { id: 'proj', name: 'Website Redesign', initiativeId: 'init-1' },
    ];
    expect(filterBackingFolders(mixed, false).map((f) => f.id)).toEqual([
      'plain',
    ]);
    expect(filterBackingFolders(mixed, true).map((f) => f.id)).toEqual([
      'plain',
      'proj',
    ]);
  });
});
