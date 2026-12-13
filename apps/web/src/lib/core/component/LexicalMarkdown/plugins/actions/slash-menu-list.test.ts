import { describe, expect, it } from 'vitest';
import { ACTIONS } from './actions';
import { slashMenuList, sortBySection } from './slash-menu-list';
import { type Action, ActionCategory } from './types';

const names = (query: string) =>
  slashMenuList(ACTIONS, query).items.map((action) => action.id);

describe('slash menu filter', () => {
  it('matches a word start only', () => {
    // "executable" (Prompt) and "editable" (Database) hold "table" mid-word.
    expect(names('table')).toEqual(['table']);
  });

  it('matches the start of a name', () => {
    expect(names('pr')[0]).toBe('prompt');
  });

  it('matches the start of a keyword', () => {
    expect(names('exec')).toEqual(['prompt']);
  });

  it('ranks a name start over a later name word over a keyword', () => {
    // Link starts with "li", "List" is a later word of two list names, and
    // the rest match a keyword ("line", "list", "live") in section order.
    expect(names('li')).toEqual([
      'link',
      'list-bullet',
      'list-number',
      'hr',
      'list-check',
      'database-query',
    ]);
  });

  it('matches a query of several words', () => {
    expect(names('heading 2')).toEqual(['heading2']);
    expect(names('new data')).toEqual(['database']);
  });

  it('puts the matches in one Results group', () => {
    const { groups, items } = slashMenuList(ACTIONS, 'list');
    expect(groups.map((group) => group.heading)).toEqual([{ kind: 'results' }]);
    expect(groups[0].entries.map((entry) => entry.action)).toEqual(items);
  });

  it('has no rows when nothing matches', () => {
    expect(slashMenuList(ACTIONS, 'zzz')).toEqual({ groups: [], items: [] });
  });

  it('matches nothing for separators alone', () => {
    expect(slashMenuList(ACTIONS, '-')).toEqual({ groups: [], items: [] });
    expect(slashMenuList(ACTIONS, '.')).toEqual({ groups: [], items: [] });
  });
});

describe('slash menu sections', () => {
  it('labels each section in order, and indexes only commands', () => {
    const { groups, items } = slashMenuList(ACTIONS, '');
    expect(
      groups.flatMap(({ heading }) =>
        heading.kind === 'section' ? [heading.category] : []
      )
    ).toEqual([
      ActionCategory.TEXT,
      ActionCategory.LISTS,
      ActionCategory.MEDIA,
      ActionCategory.MACRO,
      ActionCategory.DATA,
    ]);
    expect(items).toHaveLength(ACTIONS.length);
    const indexes = groups.flatMap((group) =>
      group.entries.map((entry) => entry.index)
    );
    expect(indexes).toEqual(items.map((_, i) => i));
  });

  it('hides a section with no command', () => {
    const lists = ACTIONS.filter(
      (action) => action.category !== ActionCategory.LISTS
    );
    const { groups } = slashMenuList(lists, '');
    expect(groups.map((group) => group.heading)).not.toContainEqual({
      kind: 'section',
      category: ActionCategory.LISTS,
    });
  });

  it('moves an appended command into its section', () => {
    const poll: Action = {
      id: 'poll',
      name: 'Poll',
      keywords: [],
      category: ActionCategory.MACRO,
      icon: () => null,
      action: () => {},
    };
    const sorted = sortBySection([...ACTIONS, poll]);
    const macro = sorted.filter((a) => a.category === ActionCategory.MACRO);
    const pollAt = sorted.indexOf(poll);
    expect(macro.at(-1)).toBe(poll);
    expect(sorted[pollAt + 1]?.category).toBe(ActionCategory.DATA);
  });
});
