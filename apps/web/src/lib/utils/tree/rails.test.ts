import { describe, expect, it } from 'vitest';
import { treeRowRails } from './rails';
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

describe('treeRowRails', () => {
  /**
   * The rows that show as a drawing: `│` an ancestor's rail running past the
   * row, `├` the parent's rail bending into the row and running on, `└` the
   * same at the parent's last child, and `▾` a rail starting under the row.
   */
  function drawing(nodes: Node[], collapsed: string[] = []): string[] {
    const rows = visibleTreeRows(tree(nodes), (id) => collapsed.includes(id));
    return treeRowRails(rows).map(({ ancestorRails, startsRail }, index) => {
      const marks = ancestorRails.map((runsOn, level) => {
        const isParentRail = level === ancestorRails.length - 1;
        if (isParentRail) return runsOn ? '├ ' : '└ ';
        return runsOn ? '│ ' : '  ';
      });
      const start = startsRail ? ' ▾' : '';
      return `${marks.join('')}${rows[index].id}${start}`;
    });
  }

  it('bends the parent rail into an only child and ends it there', () => {
    expect(drawing([node('parent'), node('child', 'parent')])).toEqual([
      'parent ▾',
      '└ child',
    ]);
  });

  it('runs the parent rail past every child but the last', () => {
    expect(
      drawing([
        node('parent'),
        node('first', 'parent'),
        node('middle', 'parent'),
        node('last', 'parent'),
        node('next'),
      ])
    ).toEqual(['parent ▾', '├ first', '├ middle', '└ last', 'next']);
  });

  it('draws one rail per ancestor that has a later child, across three levels', () => {
    expect(
      drawing([
        node('root'),
        node('a', 'root'),
        node('a1', 'a'),
        node('a2', 'a'),
        node('b', 'root'),
        node('b1', 'b'),
      ])
    ).toEqual(['root ▾', '├ a ▾', '│ ├ a1', '│ └ a2', '└ b ▾', '  └ b1']);
  });

  it('starts no rail under a collapsed parent and keeps its siblings joined', () => {
    const nodes = [
      node('root'),
      node('a', 'root'),
      node('a1', 'a'),
      node('b', 'root'),
    ];
    expect(drawing(nodes, ['a'])).toEqual(['root ▾', '├ a', '└ b']);
    expect(drawing(nodes, ['root'])).toEqual(['root']);
  });

  it('draws no rail to a row whose parent is not in the list', () => {
    expect(
      drawing([node('orphan', 'missing'), node('child', 'orphan')])
    ).toEqual(['orphan ▾', '└ child']);
    expect(drawing([node('orphan', 'missing'), node('other')])).toEqual([
      'orphan',
      'other',
    ]);
  });
});
