import { describe, expect, it, vi } from 'vitest';

vi.mock('@app/lib/i18n', () => ({
  t: (key: string, values?: Record<string, string>) =>
    values ? `${key} ${JSON.stringify(values)}` : key,
  formatLocale: () => 'en',
}));

import {
  dropSearchOperators,
  replaceSearchOperator,
  searchStarterApplies,
  searchStarterLabel,
  searchStarterValues,
  startSearchOperator,
  toggleSearchOperator,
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
    expect(startSearchOperator('tag:a launch', 'tag')).toBe('launch tag:');
    expect(startSearchOperator('after:2026/06/01 launch', 'date')).toBe(
      'launch newer_than:'
    );
  });

  it('keeps types the search joins as alternatives and starts another', () => {
    expect(
      startSearchOperator('hello type:task OR type:doc world', 'type')
    ).toBe('hello type:task OR type:doc world type:');
    expect(startSearchOperator('type:task type:meeting', 'type')).toBe(
      'type:task type:meeting type:'
    );
    // The type still being typed goes, so the new one is the one at the end.
    expect(startSearchOperator('type:task OR type:doc type:ca', 'type')).toBe(
      'type:task OR type:doc type:'
    );
    // Two names for one kind are one type, edited as one.
    expect(
      startSearchOperator('type:event OR type:meeting launch', 'type')
    ).toBe('launch type:');
  });

  it('keeps several senders or tags and joins the next one to them at the end', () => {
    expect(
      startSearchOperator(
        'from:ana@example.com OR from:pat@example.com budget',
        'from'
      )
    ).toBe('budget from:ana@example.com OR from:pat@example.com OR from:');
    expect(startSearchOperator('tag:a OR tag:b launch', 'tag')).toBe(
      'launch tag:a OR tag:b OR tag:'
    );
    // Tags that must all hold stay so; the next one joins the last.
    expect(startSearchOperator('tag:a launch tag:b', 'tag')).toBe(
      'launch tag:a tag:b OR tag:'
    );
    // The sender still being typed goes, so the new one is the one at the end.
    expect(
      startSearchOperator('from:me OR from:pat@example.com from:', 'from')
    ).toBe('from:me OR from:pat@example.com OR from:');
    // One value written twice is one value, edited as one.
    expect(startSearchOperator('from:me OR from:ME launch', 'from')).toBe(
      'launch from:'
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
  ) => searchStarterLabel(starter, searchStarterValues(text, starter));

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

  it('names every sender and tag the search keeps, as it joins them', () => {
    expect(label('from:ana@example.com OR from:pat@example.com', 'from')).toBe(
      'ana@example.com or pat@example.com'
    );
    expect(label('from:me OR from:pat@example.com', 'from')).toBe(
      'searchOperators.you or pat@example.com'
    );
    expect(label('tag:a OR tag:b launch', 'tag')).toBe('a or b');
    // Without an OR, every tag must hold.
    expect(label('tag:a tag:b', 'tag')).toBe('a and b');
    expect(label('tag:a OR tag:b tag:c', 'tag')).toBe('a or b and c');
    expect(label('tag:a OR tag:a', 'tag')).toBe('a');
  });

  it('names every type the search reads as an alternative, each kind once', () => {
    expect(label('type:task OR type:meeting', 'type')).toBe(
      'searchOperators.typeTask or searchOperators.typeCalendar'
    );
    expect(label('launch type:doc type:task type:pdf', 'type')).toBe(
      'searchOperators.typeDoc, searchOperators.typeTask, or pdf'
    );
    expect(label('type:event OR type:meeting', 'type')).toBe(
      'searchOperators.typeCalendar'
    );
  });
});

it("reads a bound tag as the Tag starter's value, and takes it out", () => {
  const binding = {
    token: 'tag:"🎉"',
    tags: [{ propertyId: 'prop-1', optionId: 'opt-1' }],
  };
  expect(
    searchStarterValues('tag:"🎉" launch', 'tag', [binding]).at(-1)?.value
  ).toBe('🎉');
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

describe('the ribbon’s starters', () => {
  it('starts a task’s operators, joining people as alternatives', () => {
    expect(startSearchOperator('launch', 'assignee')).toBe('launch assignee:');
    expect(startSearchOperator('status:completed launch', 'status')).toBe(
      'launch status:'
    );
    expect(
      startSearchOperator('author:ana@example.com OR author:me', 'author')
    ).toBe('author:ana@example.com OR author:me OR author:');
  });

  it('offers each only where the kinds left can meet it', () => {
    expect(searchStarterApplies('type:task', 'assignee')).toBe(true);
    expect(searchStarterApplies('type:email', 'assignee')).toBe(false);
    expect(searchStarterApplies('type:doc', 'author')).toBe(true);
    expect(searchStarterApplies('type:email', 'inbox')).toBe(true);
    expect(searchStarterApplies('type:task', 'inbox')).toBe(false);
    expect(searchStarterApplies('type:channel', 'in')).toBe(true);
    expect(searchStarterApplies('type:call', 'status')).toBe(true);
  });

  it('labels a person as You and a status by its name', () => {
    const label = (text: string, starter: 'assignee' | 'status') =>
      searchStarterLabel(starter, searchStarterValues(text, starter));
    expect(label('assignee:me', 'assignee')).toBe('searchOperators.you');
    expect(label('status:in_progress', 'status')).toBe(
      'searchOperators.statusInProgress'
    );
    expect(label('type:task status:In progress', 'status')).toBe(
      'searchOperators.statusInProgress'
    );
    // A status the search reads by another word stays as typed.
    expect(label('status:open', 'status')).toBe('open');
    expect(label('launch', 'status')).toBe('searchOperators.starterStatus');
  });
});

describe('replaceSearchOperator', () => {
  it('writes the token in place of the starter’s operators', () => {
    expect(
      replaceSearchOperator('newer_than:7d launch', 'date', 'newer_than:30d')
    ).toBe('launch newer_than:30d ');
    expect(replaceSearchOperator('launch', 'date', 'newer_than:7d')).toBe(
      'launch newer_than:7d '
    );
  });

  it('takes them out without a token, with an OR that joined them', () => {
    expect(
      replaceSearchOperator('newer_than:7d launch', 'date', undefined)
    ).toBe('launch ');
    expect(
      replaceSearchOperator('type:task OR type:doc launch', 'type', undefined)
    ).toBe('launch ');
    expect(replaceSearchOperator('', 'type', undefined)).toBe('');
  });
});

describe('toggleSearchOperator', () => {
  it('writes the value, or takes it out where it is set', () => {
    expect(toggleSearchOperator('launch', 'assignee', 'me')).toBe(
      'launch assignee:me '
    );
    expect(toggleSearchOperator('assignee:ME launch', 'assignee', 'me')).toBe(
      'launch '
    );
    // Another assignee stays.
    expect(
      toggleSearchOperator(
        'assignee:me OR assignee:ana@example.com',
        'assignee',
        'me'
      )
    ).toBe('assignee:ana@example.com ');
  });

  it('joins a new value to the others as an alternative', () => {
    expect(
      toggleSearchOperator('assignee:ana@example.com launch', 'assignee', 'me')
    ).toBe('launch assignee:ana@example.com OR assignee:me ');
  });
});

describe('tokens', () => {
  it('reads a status in two words as one operator', () => {
    const text = 'type:task launch status:in progress';
    expect(
      searchStarterValues(text, 'status').map(({ value }) => value)
    ).toEqual(['in progress']);
    expect(startSearchOperator(text, 'status')).toBe(
      'type:task launch status:'
    );
    expect(dropSearchOperators(text, ['status'])).toBe('type:task launch ');
  });

  it('takes out an OR in any case with the operator it joined', () => {
    expect(dropSearchOperators('launch tag:a or tag:b', ['tag'])).toBe(
      'launch '
    );
    expect(
      replaceSearchOperator('launch from:a or from:b', 'from', undefined)
    ).toBe('launch ');
  });
});

describe('dropSearchOperators', () => {
  it('takes out only the starters’ operators, keeping words', () => {
    expect(
      dropSearchOperators('launch is:unread newer_than:7d tag:a', [
        'unread',
        'date',
      ])
    ).toBe('launch tag:a ');
    expect(dropSearchOperators('launch tag:a', ['unread'])).toBe(
      'launch tag:a'
    );
  });
});
