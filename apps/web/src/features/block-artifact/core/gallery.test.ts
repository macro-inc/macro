import { describe, expect, it } from 'vitest';
import {
  type ArtifactDocument,
  type ArtifactItem,
  inTab,
  mergeArtifacts,
  searchArtifacts,
} from './gallery';

const ME = 'user-me';

function document(
  id: string,
  ownerId: string,
  updatedAt: string
): ArtifactDocument {
  return { documentId: id, name: `Artifact ${id}`, ownerId, updatedAt };
}

function names(items: ArtifactItem[]) {
  return items.map((item) => item.documentId);
}

describe('mergeArtifacts', () => {
  const ownerName = (ownerId: string) => (ownerId === ME ? 'You' : ownerId);

  it('lists each artifact once, newest saved first, with the gallery’s counts', () => {
    const items = mergeArtifacts({
      documents: [
        document('a', ME, '2026-11-01T00:00:00.000Z'),
        document('b', 'ava', '2026-11-03T00:00:00.000Z'),
      ],
      gallery: [
        {
          ...document('b', 'ava', '2026-11-04T00:00:00.000Z'),
          currentVersion: 3,
          remixCount: 2,
        },
        {
          ...document('c', 'ben', '2026-11-02T00:00:00.000Z'),
          currentVersion: 1,
          remixCount: 0,
        },
      ],
      userId: ME,
      ownerName,
    });

    expect(names(items)).toEqual(['b', 'c', 'a']);
    expect(items[0]).toMatchObject({
      ownerName: 'ava',
      mine: false,
      updatedAt: '2026-11-04T00:00:00.000Z',
      gallery: { currentVersion: 3, remixCount: 2 },
    });
    expect(items[2]).toMatchObject({ ownerName: 'You', mine: true });
    expect(items[2]?.gallery).toBeUndefined();
  });

  it('owns nothing before the person is known', () => {
    const items = mergeArtifacts({
      documents: [document('a', ME, '2026-11-01T00:00:00.000Z')],
      gallery: [],
      userId: undefined,
      ownerName,
    });
    expect(items[0]?.mine).toBe(false);
  });
});

describe('inTab', () => {
  const mine: ArtifactItem = {
    documentId: 'a',
    name: 'Mine',
    ownerId: ME,
    ownerName: 'You',
    updatedAt: '2026-11-01T00:00:00.000Z',
    mine: true,
  };
  const listed: ArtifactItem = {
    ...mine,
    documentId: 'b',
    ownerId: 'ava',
    mine: false,
    gallery: { currentVersion: 1, remixCount: 0 },
  };

  it('splits the person’s own, the shared and the gallery’s', () => {
    expect([mine, listed].filter((item) => inTab(item, 'all'))).toHaveLength(2);
    expect(
      names([mine, listed].filter((item) => inTab(item, 'yours')))
    ).toEqual(['a']);
    expect(
      names([mine, listed].filter((item) => inTab(item, 'shared')))
    ).toEqual(['b']);
    expect(names([mine, listed].filter((item) => inTab(item, 'team')))).toEqual(
      ['b']
    );
  });
});

describe('searchArtifacts', () => {
  const items: ArtifactItem[] = [
    ['Pipeline board', 'Ava Lee'],
    ['Burndown', 'Ben Ito'],
    ['Quota tracker', 'Ava Lee'],
  ].map(([name, ownerName]) => ({
    documentId: name ?? '',
    name: name ?? '',
    ownerId: ownerName ?? '',
    ownerName: ownerName ?? '',
    updatedAt: '2026-12-01T09:00:00Z',
    mine: false,
  }));

  it('keeps every entry for an empty search', () => {
    expect(searchArtifacts(items, '  ')).toEqual(items);
  });

  it('matches every word against the name or the owner, ignoring case', () => {
    expect(
      searchArtifacts(items, 'ava TRACK').map((entry) => entry.name)
    ).toEqual(['Quota tracker']);
    expect(searchArtifacts(items, 'ben').map((entry) => entry.name)).toEqual([
      'Burndown',
    ]);
    expect(searchArtifacts(items, 'nothing')).toEqual([]);
  });
});
