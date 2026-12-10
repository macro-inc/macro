import { moveBeside } from '@app/components/list/columns/move-beside';
import { describe, expect, it } from 'vitest';
import {
  mergeDatabaseColumnOrder,
  reorderDatabaseColumns,
} from './column-order';
import { convertedColumnName } from './column-schema';

describe('column insertion edges', () => {
  const order = ['name', 'status', 'owner', 'due'];

  it.each([
    ['name', 'owner', 'before', ['status', 'name', 'owner', 'due']],
    ['name', 'owner', 'after', ['status', 'owner', 'name', 'due']],
    ['due', 'status', 'before', ['name', 'due', 'status', 'owner']],
    ['due', 'status', 'after', ['name', 'status', 'due', 'owner']],
    ['name', 'due', 'after', ['status', 'owner', 'due', 'name']],
    ['due', 'name', 'before', ['due', 'name', 'status', 'owner']],
  ] as const)(
    'inserts %s %s at its %s edge',
    (columnId, targetId, edge, expected) => {
      expect(reorderDatabaseColumns(order, columnId, targetId, edge)).toEqual(
        expected
      );
      expect(order).toEqual(['name', 'status', 'owner', 'due']);
    }
  );

  it.each([
    ['name', 'status', 'before'],
    ['status', 'name', 'after'],
    ['owner', 'owner', 'before'],
    ['owner', 'owner', 'after'],
    ['missing', 'name', 'before'],
    ['name', 'missing', 'after'],
  ] as const)(
    'skips unchanged or invalid drops: %s / %s / %s',
    (columnId, targetId, edge) => {
      expect(
        reorderDatabaseColumns(order, columnId, targetId, edge)
      ).toBeUndefined();
    }
  );
});

describe('complete schema column order', () => {
  it('keeps every omitted schema column once in its saved slot', () => {
    const schema = [
      'omitted-first',
      'name',
      'omitted-middle',
      'status',
      'owner',
      'omitted-last',
    ];
    const result = mergeDatabaseColumnOrder(schema, [
      'owner',
      'name',
      'status',
    ]);
    expect(result).toEqual([
      'omitted-first',
      'owner',
      'omitted-middle',
      'name',
      'status',
      'omitted-last',
    ]);
    expect(new Set(result)).toEqual(new Set(schema));
    expect(result).toHaveLength(schema.length);
  });

  it('preserves newly added placements and ignores columns removed before a queued save', () => {
    expect(
      mergeDatabaseColumnOrder(
        ['name', 'new-column', 'status', 'owner'],
        ['owner', 'removed', 'status', 'name']
      )
    ).toEqual(['owner', 'new-column', 'status', 'name']);
  });
});

describe('converted column names', () => {
  it('names the new column after the original and the type it converts to', () => {
    expect(convertedColumnName('Score', 'Number', ['Name', 'Score'])).toBe(
      'Score (Number)'
    );
  });

  it('numbers the name from 2 while the table has it, ignoring case and spaces around', () => {
    expect(
      convertedColumnName('Score', 'Number', [
        'Score',
        ' score (number) ',
        'SCORE (NUMBER) 2',
      ])
    ).toBe('Score (Number) 3');
  });
});

describe('moving an id beside another', () => {
  it('puts it on the side asked, whichever way it travels', () => {
    expect(moveBeside(['a', 'b', 'c'], 'c', 'a', 'before')).toEqual([
      'c',
      'a',
      'b',
    ]);
    expect(moveBeside(['a', 'b', 'c'], 'a', 'b', 'after')).toEqual([
      'b',
      'a',
      'c',
    ]);
    expect(moveBeside(['a', 'b', 'c'], 'a', 'c', 'before')).toEqual([
      'b',
      'a',
      'c',
    ]);
  });

  it('moves nothing onto itself or beside an id the order lacks', () => {
    expect(moveBeside(['a', 'b'], 'a', 'a', 'after')).toBeUndefined();
    expect(moveBeside(['a', 'b'], 'a', 'gone', 'after')).toBeUndefined();
    expect(moveBeside(['a', 'b'], 'gone', 'a', 'after')).toBeUndefined();
  });
});
