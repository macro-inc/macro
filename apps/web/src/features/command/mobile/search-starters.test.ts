import { describe, expect, it, vi } from 'vitest';

vi.mock('@app/lib/i18n', () => ({
  t: (key: string, values?: Record<string, string>) =>
    values ? `${key} ${JSON.stringify(values)}` : key,
}));

import {
  searchStarterApplies,
  searchStarterLabel,
  searchStarterValue,
  startSearchOperator,
} from './search-starters';

describe('startSearchOperator', () => {
  it('writes the operator at the end, for its suggestions to open', () => {
    expect(startSearchOperator('', 'from')).toBe('from:');
    expect(startSearchOperator('launch', 'tag')).toBe('launch tag:');
    expect(startSearchOperator('launch', 'date')).toBe('launch newer_than:');
  });

  it('takes the set operator out to edit it', () => {
    expect(startSearchOperator('type:task launch', 'type')).toBe(
      'launch type:'
    );
    expect(startSearchOperator('tag:a OR tag:b launch', 'tag')).toBe(
      'launch tag:'
    );
    expect(startSearchOperator('after:2026/06/01 launch', 'date')).toBe(
      'launch newer_than:'
    );
  });

  it('toggles Unread', () => {
    expect(startSearchOperator('launch', 'unread')).toBe('launch is:unread ');
    expect(startSearchOperator('is:unread launch', 'unread')).toBe('launch ');
    expect(startSearchOperator('is:unread', 'unread')).toBe('');
  });

  it('reads curly quotes and takes an OR with the operator it joined', () => {
    expect(startSearchOperator('tag:“Q3 launch” hello', 'tag')).toBe(
      'hello tag:'
    );
    expect(
      startSearchOperator('hello type:task OR type:doc world', 'type')
    ).toBe('hello world type:');
    // A token the search reads as a word stays.
    expect(startSearchOperator('type:banana launch', 'type')).toBe(
      'type:banana launch type:'
    );
    expect(startSearchOperator('“type:task” hello', 'type')).toBe(
      'hello type:'
    );
    expect(startSearchOperator('"type:task" hello', 'type')).toBe(
      'hello type:'
    );
  });
});

describe('searchStarterApplies', () => {
  it('offers Mail’s starters only where email is searched', () => {
    expect(searchStarterApplies('launch', 'unread')).toBe(true);
    expect(searchStarterApplies('type:task launch', 'unread')).toBe(false);
    expect(searchStarterApplies('type:task launch', 'date')).toBe(false);
    expect(searchStarterApplies('type:task launch', 'from')).toBe(false);
    expect(searchStarterApplies('type:channel', 'from')).toBe(true);
    expect(searchStarterApplies('type:task', 'tag')).toBe(true);
  });
});

describe('searchStarterLabel', () => {
  const label = (
    text: string,
    starter: Parameters<typeof startSearchOperator>[1]
  ) => searchStarterLabel(starter, searchStarterValue(text, starter));

  it('names the starter until the text sets a value', () => {
    expect(label('launch', 'from')).toBe('searchOperators.starterFrom');
    expect(label('launch from:', 'from')).toBe('searchOperators.starterFrom');
    // Beside type:task, Mail's from: is a word and sets nothing.
    expect(label('type:task from:me', 'from')).toBe(
      'searchOperators.starterFrom'
    );
  });

  it('shows the value the text sets', () => {
    expect(label('from:me', 'from')).toBe('searchOperators.you');
    expect(label('from:ana@example.com', 'from')).toBe('ana@example.com');
    expect(label('type:task', 'type')).toBe('searchOperators.typeTask');
    // Any name `type:` takes reads as its kind; a file type as written.
    expect(label('type:meetings', 'type')).toBe('searchOperators.typeCalendar');
    expect(label('type:Mail', 'type')).toBe('searchOperators.typeEmail');
    expect(label('type:pdf', 'type')).toBe('pdf');
    expect(label('tag:"Q3 launch"', 'tag')).toBe('Q3 launch');
    expect(label('tag:“Q3 launch” hello', 'tag')).toBe('Q3 launch');
    expect(label('newer_than:7d', 'date')).toBe('searchOperators.lastWeek');
    expect(label('after:2026/06/01', 'date')).toBe(
      'searchOperators.after {"date":"2026/06/01"}'
    );
  });
});

it("reads a bound tag as the Tag starter's value, and takes it out", () => {
  const binding = {
    token: 'tag:"🎉"',
    tags: [{ propertyId: 'prop-1', optionId: 'opt-1' }],
  };
  expect(searchStarterValue('tag:"🎉" launch', 'tag', [binding])?.value).toBe(
    '🎉'
  );
  expect(startSearchOperator('tag:"🎉" launch', 'tag', [binding])).toBe(
    'launch tag:'
  );
});

it('reads a bound token as its operator however it is quoted, and for which starters apply', () => {
  const tag = {
    token: 'tag:🎉',
    tags: [{ propertyId: 'prop-1', optionId: 'opt-1' }],
  };
  expect(startSearchOperator('tag:"🎉" launch', 'tag', [tag])).toBe(
    'launch tag:'
  );
  const channel = { token: 'in:#🎉', channelIds: ['channel-1'] };
  // A bound channel leaves channels and calls, which Date can't narrow.
  expect(searchStarterApplies('in:#🎉', 'date', [channel])).toBe(false);
  expect(searchStarterApplies('in:#🎉', 'from', [channel])).toBe(true);
});
