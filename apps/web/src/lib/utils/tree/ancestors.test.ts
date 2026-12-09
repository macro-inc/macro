import { describe, expect, it } from 'vitest';
import { ancestorIds } from './ancestors';

type Node = [id: string, parentId: string | undefined];

function node(id: string, parentId?: string): Node {
  return [id, parentId];
}

describe('ancestorIds', () => {
  const parentOf = (nodes: Node[]) => {
    const parentIds = new Map(nodes);
    return (id: string) => parentIds.get(id);
  };

  it('lists the parent chain nearest first, up to an id without a parent', () => {
    const chain = parentOf([
      node('root'),
      node('child', 'root'),
      node('grandchild', 'child'),
    ]);
    expect(ancestorIds('grandchild', chain)).toEqual(['child', 'root']);
    expect(ancestorIds('root', chain)).toEqual([]);
  });

  it('ends a parent loop before it comes back to the first id or repeats one', () => {
    const loop = parentOf([node('a', 'c'), node('b', 'a'), node('c', 'b')]);
    expect(ancestorIds('a', loop)).toEqual(['c', 'b']);
    const loopAbove = parentOf([
      node('a', 'b'),
      node('b', 'c'),
      node('c', 'b'),
    ]);
    expect(ancestorIds('a', loopAbove)).toEqual(['b', 'c']);
  });
});
