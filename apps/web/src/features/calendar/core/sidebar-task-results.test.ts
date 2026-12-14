import { describe, expect, it } from 'vitest';
import { sidebarTaskResults } from './sidebar-task-results';

const task = (id: string, title: string) => ({ id, title });

describe('sidebarTaskResults', () => {
  const testing = task('a', 'Testing the Northwind import');
  const burger = task('b', 'Order burgers');
  const teammates = task('c', 'test task for the launch');
  const searchOnly = task('d', 'Test plan review');

  it('lists the suggestions, in their order, before typing', () => {
    expect(
      sidebarTaskResults([testing, burger], [searchOnly], ' ', true)
    ).toEqual([testing, burger]);
  });

  it('keeps a suggestion whose title starts with a typed word prefix', () => {
    expect(
      sidebarTaskResults([burger, testing, teammates], [], 'TEST', false)
    ).toEqual([testing, teammates]);
  });

  it('lists matching suggestions first, in place, then other search rows once', () => {
    const typed = sidebarTaskResults(
      [burger, testing, teammates],
      [],
      'test',
      false
    );
    const answered = sidebarTaskResults(
      [burger, testing, teammates],
      [searchOnly, teammates, testing],
      'test',
      true
    );
    expect(answered.slice(0, typed.length)).toEqual(typed);
    expect(answered).toEqual([testing, teammates, searchOnly]);
  });

  it('lists an earlier query’s search rows only while they still match', () => {
    expect(
      sidebarTaskResults([], [burger, searchOnly], 'test p', false)
    ).toEqual([searchOnly]);
    expect(
      sidebarTaskResults([], [burger, searchOnly], 'test p', true)
    ).toEqual([burger, searchOnly]);
  });
});
