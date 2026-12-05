import { describe, expect, it } from 'vitest';
import { searchFoldersFlat } from './drive-folder-search';

describe('flat folder search', () => {
  const tree = [
    { id: 'product', name: 'Product' },
    { id: 'specs', name: 'Specs', parentId: 'product' },
    { id: 'q3', name: 'Q3 Launch', parentId: 'specs' },
    { id: 'eng', name: 'Engineering' },
    { id: 'eng-specs', name: 'specs', parentId: 'eng' },
    { id: 'shared-orphan', name: 'Partner Specs', parentId: 'not-visible' },
  ];
  const ids = (query: string, boost?: (folder: { id: string }) => number) =>
    searchFoldersFlat(tree, query, { boost }).map(({ folder }) => folder.id);

  it('lists every folder by name while nothing is typed', () => {
    expect(ids('  ')).toEqual([
      'eng',
      'shared-orphan',
      'product',
      'q3',
      'specs',
      'eng-specs',
    ]);
  });

  it('puts the closest name match first, nested folders included', () => {
    expect(ids('specs')).toEqual(['specs', 'eng-specs', 'shared-orphan']);
    expect(ids('laun')).toEqual(['q3']);
    expect(ids('absent')).toEqual([]);
  });

  it("keeps each match's path and same-name mark from the whole list", () => {
    const rows = searchFoldersFlat(tree, 'specs');
    expect(
      rows.map((row) => [
        row.folder.id,
        row.ancestors.map((folder) => folder.id),
        row.sharesName,
      ])
    ).toEqual([
      ['specs', ['product'], true],
      ['eng-specs', ['eng'], true],
      ['shared-orphan', [], false],
    ]);
  });

  it('orders rows within a name-match group by boost, never past a better match', () => {
    const boostEngineering = (folder: { id: string }) =>
      folder.id === 'eng-specs' || folder.id === 'shared-orphan' ? 1 : 0;
    expect(ids('specs', boostEngineering)).toEqual([
      'eng-specs',
      'specs',
      'shared-orphan',
    ]);
  });
});
