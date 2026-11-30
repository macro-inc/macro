import { describe, expect, it } from 'vitest';
import { reviewSuggestion } from '../tests/fixtures';
import type { FeedEntry, RowState } from './lists';
import type { Topic } from './suggestion';
import { groupByTopic, shownTopics } from './topics';

function row(id: string, topic?: string, state: RowState = 'open'): FeedEntry {
  return {
    suggestion: {
      ...reviewSuggestion,
      id,
      ...(topic ? { topic: { key: topic, name: `${topic} as read` } } : {}),
    },
    state,
    isNew: false,
    busy: false,
    failed: false,
    changed: false,
    canUndo: false,
  };
}

function topic(key: string): Topic {
  return { key, name: key.toUpperCase() };
}

const ids = (groups: ReturnType<typeof groupByTopic>) =>
  groups.map((group) => [
    group.topic?.key,
    group.entries.map((entry) => entry.suggestion.id),
  ]);

describe('topics', () => {
  it('puts the rows in no section first, then each section in the order of its first row, one row or more', () => {
    const rows = [
      row('1', 'area:offsite'),
      row('2'),
      row('3', 'area:acme'),
      row('4', 'area:lone'),
      row('5', 'area:offsite'),
      row('6', 'area:acme'),
    ];
    const topics = shownTopics(rows, [
      topic('area:acme'),
      topic('area:offsite'),
      topic('area:lone'),
    ]);

    expect(topics.map(({ key, name }) => [key, name])).toEqual([
      ['area:offsite', 'AREA:OFFSITE'],
      ['area:acme', 'AREA:ACME'],
      ['area:lone', 'AREA:LONE'],
    ]);
    expect(ids(groupByTopic(rows, topics))).toEqual([
      [undefined, ['2']],
      ['area:offsite', ['1', '5']],
      ['area:acme', ['3', '6']],
      ['area:lone', ['4']],
    ]);
  });

  it('has one group without topics, and none without rows', () => {
    const rows = [row('1'), row('2')];
    expect(
      ids(groupByTopic(rows, shownTopics(rows, [topic('area:lone')])))
    ).toEqual([[undefined, ['1', '2']]]);
    expect(groupByTopic([], [])).toEqual([]);
  });

  it('keeps a topic together while its rows settle, counting the ones that wait', () => {
    const rows = [
      row('1', 'area:offsite', 'markedDone'),
      row('2', 'area:offsite', 'dismissed'),
      row('3', 'area:acme', 'failed'),
      row('4', 'area:acme', 'running'),
      row('5', 'area:acme', 'finished'),
    ];
    // The feed no longer lists a topic none of whose suggestions are open.
    const topics = shownTopics(rows, [topic('area:acme')]);

    expect(
      topics.map(({ key, name, waiting }) => [key, name, waiting])
    ).toEqual([
      ['area:offsite', 'area:offsite as read', 0],
      ['area:acme', 'AREA:ACME', 2],
    ]);
  });

  it('groups only areas of work, not the senders or events earlier generations sorted by', () => {
    const rows = [
      row('1', 'customer:acme'),
      row('2', 'customer:acme'),
      row('3', 'area:sales'),
    ];
    expect(ids(groupByTopic(rows, shownTopics(rows, [])))).toEqual([
      [undefined, ['1', '2']],
      ['area:sales', ['3']],
    ]);
  });

  it('gives topics shown together different colours, whatever order their rows are in', () => {
    const keys = ['a', 'b', 'c', 'd', 'e', 'f', 'g'].map(
      (key) => `area:${key}`
    );
    const rows = keys.map((key) => row(key, key));
    const hues = (entries: FeedEntry[]) =>
      Object.fromEntries(
        shownTopics(entries, []).map(({ key, hue }) => [key, hue])
      );

    expect(new Set(Object.values(hues(rows.slice(0, 6)))).size).toBe(6);
    expect(hues(rows)).toEqual(hues(rows.toReversed()));
  });
});
