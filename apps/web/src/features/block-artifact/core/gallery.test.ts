import { describe, expect, it } from 'vitest';
import { type GalleryItem, searchGallery } from './gallery';

function item(name: string, ownerName: string): GalleryItem {
  return {
    documentId: name,
    name,
    ownerName,
    currentVersion: 1,
    updatedAt: '2026-12-01T09:00:00Z',
    remixCount: 0,
  };
}

const ITEMS = [
  item('Pipeline board', 'Ava Lee'),
  item('Burndown', 'Ben Ito'),
  item('Quota tracker', 'Ava Lee'),
];

describe('searchGallery', () => {
  it('keeps every entry for an empty search', () => {
    expect(searchGallery(ITEMS, '  ')).toEqual(ITEMS);
  });

  it('matches every word against the name or the owner, ignoring case', () => {
    expect(
      searchGallery(ITEMS, 'ava TRACK').map((entry) => entry.name)
    ).toEqual(['Quota tracker']);
    expect(searchGallery(ITEMS, 'ben').map((entry) => entry.name)).toEqual([
      'Burndown',
    ]);
    expect(searchGallery(ITEMS, 'nothing')).toEqual([]);
  });
});
