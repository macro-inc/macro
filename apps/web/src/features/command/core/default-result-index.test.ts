import { describe, expect, it } from 'vitest';
import { defaultCommandResultIndex } from './default-result-index';

const search = (query: string) => ({ kind: 'search', searchText: query });
const row = (searchText: string, kind = 'entity') => ({ kind, searchText });
const LONG_CHAT =
  'Help me plan the design sprint, summarize the meeting notes and list the tasks for next week';

describe('defaultCommandResultIndex', () => {
  it('keeps Search for on a row that holds the typed letters only scattered', () => {
    expect(defaultCommandResultIndex([search('hdsmt'), row(LONG_CHAT)])).toBe(
      0
    );
    expect(
      defaultCommandResultIndex([
        search('qzx'),
        row('Quentin Zaxby | quentin@example.com', 'user'),
      ])
    ).toBe(0);
  });

  it('keeps Search for whenever the text uses search operators', () => {
    for (const query of [
      'type:task',
      'assignee:me',
      'from:me',
      'status:completed',
      'type:doc frogs',
      'status:in_pr',
      'is:unread',
    ]) {
      expect(
        defaultCommandResultIndex([search(query), row(`${query} ${LONG_CHAT}`)])
      ).toBe(0);
    }
  });

  it('selects a row that holds every typed word, anywhere in its names', () => {
    expect(defaultCommandResultIndex([search('frogs'), row('Frogs')])).toBe(1);
    expect(
      defaultCommandResultIndex([search('meeting notes'), row(LONG_CHAT)])
    ).toBe(1);
    expect(
      defaultCommandResultIndex([search('irds'), row('Birds Folder')])
    ).toBe(1);
    expect(
      defaultCommandResultIndex([
        search('jose'),
        row('José Ruiz | jose@example.com', 'user'),
      ])
    ).toBe(1);
  });

  it('reads a quoted phrase as one phrase', () => {
    expect(
      defaultCommandResultIndex([search('"q3 plan"'), row('Q3 plan')])
    ).toBe(1);
    expect(
      defaultCommandResultIndex([search('"plan q3"'), row('Q3 plan')])
    ).toBe(0);
    expect(
      defaultCommandResultIndex([search('"q3,plan"'), row('q3 draft plan')])
    ).toBe(0);
    expect(
      defaultCommandResultIndex([search('pine,teo'), row('Teo, Pine')])
    ).toBe(1);
  });

  it('reads #name as the channel name it asks for', () => {
    expect(
      defaultCommandResultIndex([search('#battle'), row('battlefield')])
    ).toBe(1);
  });

  it('keeps Search for when only fallbacks follow', () => {
    expect(
      defaultCommandResultIndex([search('xyzzy'), row('xyzzy', 'ask-ai')])
    ).toBe(0);
    expect(defaultCommandResultIndex([row('Frogs')])).toBe(0);
  });
});
