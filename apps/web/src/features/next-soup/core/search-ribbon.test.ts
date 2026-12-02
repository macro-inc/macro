import { describe, expect, it, vi } from 'vitest';

vi.mock('@app/lib/i18n', () => ({
  t: (key: string) => key,
  formatLocale: () => 'en',
}));

import {
  isAssignedToMe,
  pickSearchRibbonTab,
  searchRibbonFilters,
  searchRibbonTab,
  toggleAssignedToMe,
} from './search-ribbon';

describe('searchRibbonTab', () => {
  it('reads the tab from the text’s types', () => {
    expect(searchRibbonTab('launch')).toBe('all');
    expect(searchRibbonTab('type:email launch')).toBe('email');
    // Any name for a kind picks its tab.
    expect(searchRibbonTab('type:Tasks')).toBe('task');
    expect(searchRibbonTab('type:documents')).toBe('doc');
  });

  it('picks none for several kinds, a kind without a tab, or a file type', () => {
    expect(searchRibbonTab('type:task OR type:doc')).toBeUndefined();
    expect(searchRibbonTab('type:agent')).toBeUndefined();
    expect(searchRibbonTab('type:pdf')).toBeUndefined();
  });
});

describe('pickSearchRibbonTab', () => {
  it('writes the kind first, in place of the types the text set', () => {
    expect(pickSearchRibbonTab('launch', 'email')).toBe('type:email launch ');
    expect(pickSearchRibbonTab('type:task launch', 'doc')).toBe(
      'type:doc launch '
    );
    expect(pickSearchRibbonTab('', 'task')).toBe('type:task ');
  });

  it('takes out filters the kind can’t be searched by', () => {
    expect(
      pickSearchRibbonTab('type:email is:unread newer_than:7d launch', 'task')
    ).toBe('type:task launch ');
    expect(
      pickSearchRibbonTab('type:task assignee:me status:completed', 'call')
    ).toBe('type:call status:completed ');
    // A kind that offers them keeps them.
    expect(pickSearchRibbonTab('is:unread launch', 'email')).toBe(
      'type:email is:unread launch '
    );
  });

  it('keeps filters the kind can use though its tab doesn’t offer them', () => {
    expect(pickSearchRibbonTab('launch tag:finance author:me', 'task')).toBe(
      'type:task launch tag:finance author:me '
    );
    expect(pickSearchRibbonTab('launch in:#launch', 'call')).toBe(
      'type:call launch in:#launch '
    );
  });

  it('keeps every filter for All, taking out only the types', () => {
    expect(pickSearchRibbonTab('type:task assignee:me launch', 'all')).toBe(
      'assignee:me launch '
    );
    expect(pickSearchRibbonTab('launch', 'all')).toBe('launch ');
  });
});

describe('Assigned to me', () => {
  it('toggles assignee:me and reads it in any case', () => {
    expect(isAssignedToMe('type:task')).toBe(false);
    expect(toggleAssignedToMe('type:task')).toBe('type:task assignee:me ');
    expect(isAssignedToMe('type:task assignee:Me')).toBe(true);
    expect(toggleAssignedToMe('type:task assignee:me')).toBe('type:task ');
  });
});

describe('searchRibbonFilters', () => {
  it('shows the tab’s filters that apply, then any other the text sets', () => {
    expect(searchRibbonFilters('launch', 'all')).toEqual([
      'from',
      'date',
      'unread',
    ]);
    // `assignee:` leaves tasks alone, which From, Date and Unread can't meet.
    expect(searchRibbonFilters('assignee:me launch', 'all')).toEqual([
      'assignee',
    ]);
    expect(searchRibbonFilters('type:email tag:a', 'email')).toEqual([
      'from',
      'date',
      'inbox',
      'unread',
      'tag',
    ]);
  });

  it('leaves out a tab’s filter the kinds left can’t meet', () => {
    expect(searchRibbonFilters('type:task', 'all')).toEqual([]);
  });
});
