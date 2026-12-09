import { describe, expect, it } from 'vitest';
import { homeWorkFeedPageState, homeWorkFeedScope } from './home-scope';

describe('homeWorkFeedScope', () => {
  it('asks for every kind when no type filter is selected', () => {
    expect(homeWorkFeedScope(undefined)).toEqual({
      mode: 'work',
      types: [],
      includeSnippets: true,
    });
  });

  it('maps type filters to item kinds', () => {
    expect(homeWorkFeedScope(['tasks', 'channels'])?.types).toEqual([
      'task',
      'channel',
      'channel_thread',
    ]);
    expect(homeWorkFeedScope(['documents'])?.types).toEqual(['document']);
    expect(homeWorkFeedScope(['folders', 'initiatives'])?.types).toEqual([
      'project',
      'initiative',
    ]);
    expect(homeWorkFeedScope(['github'])?.types).toEqual(['pull_request']);
  });

  it('leaves documents out when only the Documents filter is off', () => {
    const allButDocuments = [
      'tasks',
      'email',
      'channels',
      'agents',
      'folders',
      'initiatives',
      'github',
      'calendar',
    ];
    expect(homeWorkFeedScope(allButDocuments)?.types).not.toEqual([]);
    expect(homeWorkFeedScope(allButDocuments)?.types).not.toContain('document');
  });

  it('narrows pages by the read filter', () => {
    expect(homeWorkFeedPageState(['unread'])).toBe('unseen');
    expect(homeWorkFeedPageState(['read'])).toBe('seen');
    expect(homeWorkFeedPageState(undefined)).toBeUndefined();
  });

  it('has no scope when the filters leave nothing to show', () => {
    expect(homeWorkFeedScope(['none'])).toBeUndefined();
  });
});
