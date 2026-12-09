import { describe, expect, it } from 'vitest';
import { treeRows } from './rows';
import { visibleTreeRows } from './visible';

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

describe('visibleTreeRows', () => {
  const entries = tree([
    node('root'),
    node('child', 'root'),
    node('grandchild', 'child'),
    node('sibling'),
  ]);
  const visible = (collapsed: string[]) =>
    visibleTreeRows(entries, (id) => collapsed.includes(id)).map(
      (entry) => entry.id
    );

  it('hides every descendant of a collapsed parent and keeps the parent', () => {
    expect(visible(['root'])).toEqual(['root', 'sibling']);
  });

  it('hides only the rows under a collapsed row deeper in the tree', () => {
    expect(visible(['child'])).toEqual(['root', 'child', 'sibling']);
  });

  it('shows every row when nothing is collapsed, and ignores a collapsed leaf', () => {
    expect(visible([])).toEqual(['root', 'child', 'grandchild', 'sibling']);
    expect(visible(['grandchild'])).toHaveLength(4);
  });
});
