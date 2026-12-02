import type { EntityData } from '@entity';
import { describe, expect, it } from 'vitest';
import { rootsOfRepeatedNames } from './repeated-name-roots';

const ME = 'macro|me@example.com';
const doc = (id: string, name: string, extra: Record<string, unknown> = {}) =>
  ({
    type: 'document',
    id,
    name,
    ownerId: ME,
    ...extra,
  }) as unknown as EntityData;

describe('rootsOfRepeatedNames', () => {
  it('names the root of a row whose name also lives in a folder', () => {
    const roots = rootsOfRepeatedNames(
      [
        doc('a', 'Birds'),
        doc('b', 'birds', { projectId: 'folder-1' }),
        doc('c', 'Birds', { ownerId: 'macro|other@example.com' }),
        doc('d', 'Frogs'),
      ],
      ME
    );
    expect([...roots]).toEqual([
      ['a', 'mine'],
      ['c', 'shared'],
    ]);
  });

  it('names no root until the viewer is known', () => {
    const rows = [
      doc('a', 'Birds'),
      doc('b', 'Birds', { projectId: 'folder-1' }),
    ];
    expect([...rootsOfRepeatedNames(rows, undefined)]).toEqual([]);
  });

  it('leaves same-named rows in one place alone', () => {
    expect(
      rootsOfRepeatedNames(
        [doc('a', 'screenshot.png'), doc('b', 'screenshot.png')],
        ME
      ).size
    ).toBe(0);
  });

  it('counts an item listed twice once', () => {
    expect(
      rootsOfRepeatedNames([doc('a', 'Birds'), doc('a', 'Birds')], ME).size
    ).toBe(0);
  });

  it('leaves kinds that are not filed in folders alone', () => {
    const channel = {
      type: 'channel',
      id: 'c',
      name: 'Birds',
    } as unknown as EntityData;
    expect(
      rootsOfRepeatedNames([channel, doc('b', 'Birds', { projectId: 'f' })], ME)
        .size
    ).toBe(0);
  });
});

it('reads Drive kinds: a task is never filed, a database is', () => {
  const task = doc('t', 'Launch plan', { subType: { type: 'task' } });
  expect(
    rootsOfRepeatedNames(
      [task, doc('d', 'Launch plan', { projectId: 'f' })],
      ME
    ).size
  ).toBe(0);
  const database = {
    type: 'database',
    id: 'db',
    name: 'Q4',
    ownerId: ME,
    projectId: 'f',
  } as unknown as EntityData;
  expect([...rootsOfRepeatedNames([database, doc('d', 'Q4')], ME)]).toEqual([
    ['d', 'mine'],
  ]);
});
