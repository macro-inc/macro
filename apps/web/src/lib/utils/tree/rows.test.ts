import { describe, expect, it } from 'vitest';
import { treeRows } from './rows';

type Node = [id: string, parentId: string | undefined];

function node(id: string, parentId?: string): Node {
  return [id, parentId];
}

function tree(nodes: Node[]) {
  const parentIds = new Map(nodes);
  return treeRows(
    nodes.map(([id]) => id),
    (id) => parentIds.get(id)
  );
}

/** Each row as `id` indented two spaces per level, to read the tree at a glance. */
function outline(nodes: Node[]): string[] {
  return tree(nodes).map((entry) => `${'  '.repeat(entry.depth)}${entry.id}`);
}

describe('treeRows', () => {
  it('nests a child under its parent wherever the child sits in the list', () => {
    const entries = tree([
      node('child', 'parent'),
      node('other'),
      node('parent'),
    ]);
    expect(entries.map((entry) => entry.id)).toEqual([
      'other',
      'parent',
      'child',
    ]);
    expect(entries[1]).toMatchObject({
      depth: 0,
      childCount: 1,
      ancestorIds: [],
    });
    expect(entries[2]).toMatchObject({
      depth: 1,
      childCount: 0,
      ancestorIds: ['parent'],
    });
    expect(entries.every((entry) => !('detachedParentId' in entry))).toBe(true);
  });

  it('nests a three-level chain with the nearest ancestor last', () => {
    const entries = tree([
      node('grandchild', 'child'),
      node('child', 'root'),
      node('root'),
    ]);
    expect(entries.map((entry) => [entry.id, entry.depth])).toEqual([
      ['root', 0],
      ['child', 1],
      ['grandchild', 2],
    ]);
    expect(entries[2].ancestorIds).toEqual(['root', 'child']);
  });

  it('keeps an id top-level, with the parent named, when the parent is not in the tree', () => {
    const [entry] = tree([node('child', 'filtered-out')]);
    expect(entry).toMatchObject({
      depth: 0,
      ancestorIds: [],
      detachedParentId: 'filtered-out',
    });
  });

  it('keeps the input order for top-level rows and for siblings', () => {
    expect(
      outline([
        node('b-2', 'b'),
        node('b'),
        node('a-2', 'a'),
        node('b-1', 'b'),
        node('a'),
        node('a-1', 'a'),
        node('b-2-1', 'b-2'),
      ])
    ).toEqual(['b', '  b-2', '    b-2-1', '  b-1', 'a', '  a-2', '  a-1']);
  });

  it('counts only direct children', () => {
    const entries = tree([
      node('root'),
      node('child-1', 'root'),
      node('child-2', 'root'),
      node('grandchild', 'child-1'),
    ]);
    expect(entries.map((entry) => entry.childCount)).toEqual([2, 1, 0, 0]);
  });

  it.each([
    ['two', [node('a', 'b'), node('b', 'a')], ['a', 'b']],
    [
      'three',
      [node('a', 'c'), node('b', 'a'), node('c', 'b')],
      ['a', 'b', 'c'],
    ],
    ['one', [node('a', 'a')], ['a']],
  ])('lists every id of a %s-id cycle once, top-level', (_size, nodes, ids) => {
    expect(outline(nodes)).toEqual(ids);
  });

  it('still nests an id under a parent that is in a cycle', () => {
    expect(
      outline([node('leaf', 'a'), node('a', 'b'), node('b', 'a')])
    ).toEqual(['a', '  leaf', 'b']);
  });

  it('lists an id once, at its first place, when the input repeats it', () => {
    expect(outline([node('a'), node('b', 'a'), node('a')])).toEqual([
      'a',
      '  b',
    ]);
  });
});
