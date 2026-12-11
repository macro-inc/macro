import type { EntityData } from '@entity';
import type { WithSearch } from '@entity/types/search';
import { expect, it } from 'vitest';
import {
  featureSearchResults,
  foldedChats,
  rankBestMatches,
  withFeaturedRowData,
} from './featured-search-results';

const localSearch = {
  nameHighlight: '<macro_em>budget</macro_em> review',
  senderHighlightTerms: null,
  contentHitData: null,
  source: 'local',
} as const;

const localTask = {
  id: 'task-1',
  type: 'document',
  name: 'budget review',
  subType: { type: 'task', is_completed: false },
  search: localSearch,
} as unknown as WithSearch<EntityData>;

const localChannel = {
  id: 'channel-1',
  type: 'channel',
  name: 'budget',
  search: localSearch,
} as unknown as WithSearch<EntityData>;

const soupTask = {
  id: 'task-1',
  type: 'document',
  name: 'budget review',
  subType: { type: 'task', is_completed: false },
  properties: [{ id: 'p1', definition: { id: 'status' } }],
} as unknown as EntityData;

it('gives a featured task its Soup properties and keeps its name highlight', () => {
  const [channel, task] = withFeaturedRowData(
    [localChannel, localTask],
    [soupTask]
  );
  expect(channel).toBe(localChannel);
  expect(task).toMatchObject({
    id: 'task-1',
    properties: [{ id: 'p1' }],
    search: localSearch,
  });
});

it('gives a featured channel its Soup row, as a featured task gets its', () => {
  const soupChannel = {
    id: 'channel-1',
    type: 'channel',
    name: 'budget',
    updatedAt: 1_700_000_000_000,
  } as unknown as EntityData;
  const [channel] = withFeaturedRowData([localChannel], [soupChannel]);
  expect(channel).toMatchObject({
    id: 'channel-1',
    updatedAt: 1_700_000_000_000,
    search: localSearch,
  });
});

it('leaves a featured row as it is until its Soup row loads', () => {
  expect(withFeaturedRowData([localTask], [])).toEqual([localTask]);
});

it('features only the rows the list still shows, in featured order', () => {
  const rows = [{ id: 'a' }, { id: 'b' }, { id: 'c' }];
  expect(featureSearchResults(rows, ['c', 'filtered-out', 'a'])).toEqual({
    entities: [{ id: 'c' }, { id: 'a' }, { id: 'b' }],
    featuredIds: ['c', 'a'],
  });
});

it('features nothing when every featured row is filtered out', () => {
  const rows = [{ id: 'a' }];
  expect(featureSearchResults(rows, ['filtered-out'])).toEqual({
    entities: rows,
    featuredIds: [],
  });
});

const chat = (
  id: string,
  name: string,
  channelType: 'direct_message' | 'private' | 'public' | 'team'
) => ({ id, type: 'channel', name, channelType }) as unknown as EntityData;

const doc = (id: string, name: string) =>
  ({ id, type: 'document', name }) as unknown as EntityData;

it('lists the people, then at most three best matches, and folds the other chats', () => {
  const local = [
    chat('g1', 'Ana Silva, Ben Okafor', 'private'),
    chat('g2', 'Chloe Park, Ana Silva', 'private'),
    chat('support', 'Macro Support x hanako', 'private'),
    chat('dm-anabel', 'Anabel Ruiz', 'direct_message'),
    chat('g3', 'Ana Silva, Dev Rao, Ben Okafor', 'private'),
    chat('dm-ana', 'Ana Silva', 'direct_message'),
    doc('notes', 'Ana’s onboarding notes'),
  ];

  const { best, moreChats } = rankBestMatches(local, 'ana');

  expect(best).toEqual(['dm-ana', 'dm-anabel', 'notes']);
  expect(moreChats).toEqual(['g1', 'g3', 'g2', 'support']);
});

it('ranks the exact name, then the start of a name, then a later word, then letters inside a word', () => {
  const local = [
    chat('inside', 'Macro Support x relaunch.co', 'public'),
    doc('plan', 'Q3 launch plan'),
    chat('ops', 'launch-ops', 'public'),
    chat('launch', 'launch', 'public'),
  ];

  const { best, moreChats } = rankBestMatches(local, 'launch');

  expect(best).toEqual(['launch', 'ops', 'plan']);
  expect(moreChats).toEqual(['inside']);
});

it('keeps a channel with the letters inside a word, after the better matches', () => {
  const { best } = rankBestMatches(
    [
      chat('inside', 'banana-bread', 'public'),
      doc('loose', 'A narrow agenda'),
      doc('word', 'Q3 ana review'),
    ],
    'ana'
  );

  expect(best).toEqual(['word', 'inside', 'loose']);
});

it('does not lead with a DM whose person only has the letters inside a word', () => {
  const { best } = rankBestMatches(
    [chat('diana', 'Diana Kerr', 'direct_message'), doc('plan', 'Ana’s plan')],
    'ana'
  );

  expect(best).toEqual(['plan', 'diana']);
});

it('reads curly and straight apostrophes alike', () => {
  const { best } = rankBestMatches(
    [doc('other', 'Notes on o’brien'), chat('dm', 'O’Brien', 'direct_message')],
    "o'brien"
  );

  expect(best).toEqual(['dm', 'other']);
});

it('starts the rest with the other name matches that are not chats', () => {
  const local = [
    chat('dm-1', 'Ana Silva', 'direct_message'),
    chat('dm-2', 'Ana Lima', 'direct_message'),
    chat('dm-3', 'Ana Souza', 'direct_message'),
    doc('notes', 'Ana’s notes'),
    chat('group', 'Ana Silva, Ben Okafor', 'private'),
  ];

  const { best, moreChats, others } = rankBestMatches(local, 'ana');

  expect(best).toEqual(['dm-1', 'dm-2', 'dm-3']);
  expect(moreChats).toEqual(['group']);
  expect(others).toEqual(['notes']);
});

it('puts smaller group chats first among equal matches', () => {
  const { best } = rankBestMatches(
    [
      chat('big', 'Ana Silva, Ben Okafor, Chloe Park, Dev Rao', 'private'),
      chat('small', 'Ana Silva, Ben Okafor', 'private'),
    ],
    'ana'
  );

  expect(best).toEqual(['small', 'big']);
});

it('leaves folded chats out of the list below', () => {
  const rows = [{ id: 'a' }, { id: 'b' }, { id: 'c' }, { id: 'd' }];

  expect(featureSearchResults(rows, ['c'], ['b'])).toEqual({
    entities: [{ id: 'c' }, { id: 'a' }, { id: 'd' }],
    featuredIds: ['c'],
  });
});

it('puts the leading rows right after the featured ones', () => {
  const rows = [{ id: 'a' }, { id: 'b' }, { id: 'c' }, { id: 'd' }];

  expect(featureSearchResults(rows, ['c'], ['b'], ['d'])).toEqual({
    entities: [{ id: 'c' }, { id: 'd' }, { id: 'a' }],
    featuredIds: ['c'],
  });
});

it('folds the chats among the other results that the name search matched past the ones it lists', () => {
  const rows = [
    { id: 'best' },
    { id: 'kept' },
    { id: 'notes' },
    { id: 'past-the-page' },
    { id: 'by-message' },
  ];

  expect(
    foldedChats(rows, { best: ['best'], moreChats: ['kept'] }, [
      'best',
      'kept',
      'past-the-page',
    ])
  ).toEqual(['kept', 'past-the-page']);
});
