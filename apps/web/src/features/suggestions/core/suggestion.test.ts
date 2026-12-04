import { describe, expect, it } from 'vitest';
import { doneSuggestion, replySuggestion } from '../tests/fixtures';
import {
  type DraftChangeEffect,
  draftChangeEffect,
  draftOrigin,
  waitingFor,
} from './suggestion';

describe('waitingFor', () => {
  const now = new Date('2026-11-09T09:30:00Z');

  it('counts whole days, then hours, and nothing under an hour', () => {
    expect(waitingFor('2026-11-07T09:00:00Z', now)).toEqual({
      unit: 'days',
      count: 2,
    });
    expect(waitingFor('2026-11-09T04:00:00Z', now)).toEqual({
      unit: 'hours',
      count: 5,
    });
    expect(waitingFor('2026-11-09T09:00:00Z', now)).toBeUndefined();
    expect(waitingFor('not a date', now)).toBeUndefined();
  });
});

describe('draftOrigin', () => {
  const drafted = {
    ...replySuggestion,
    status: 'done' as const,
    draft: {
      entityType: 'email_thread',
      entityId: 'thread-1',
      partId: 'draft-1',
    },
    about: [
      { entityType: 'email_thread', entityId: 'thread-1' },
      { entityType: 'document', entityId: 'document-9' },
    ],
  };
  const feed = {
    suggestions: [doneSuggestion, drafted],
    counts: { open: 0, running: 0, failed: 0, done: 2 },
    topics: [],
  };

  it('finds the suggestion that wrote a draft and leaves its thread out of the sources', () => {
    expect(draftOrigin(feed, 'draft-1')).toEqual({
      suggestion: { id: 'suggestion-reply', status: 'done' },
      thread: { entityType: 'email_thread', entityId: 'thread-1' },
      sources: [{ entityType: 'document', entityId: 'document-9' }],
    });
  });

  it('has nothing to say about a draft no suggestion wrote', () => {
    expect(draftOrigin(feed, 'draft-2')).toBeUndefined();
  });
});

describe('draftChangeEffect', () => {
  const drafted = {
    ...replySuggestion,
    draft: {
      entityType: 'email_thread',
      entityId: 'thread-1',
      partId: 'draft-1',
    },
  };
  const feed = {
    suggestions: [doneSuggestion, drafted],
    counts: { open: 1, running: 0, failed: 0, done: 1 },
    topics: [],
  };
  const dropped = (
    read: 'now' | 'not-yet' | 'until-answered'
  ): DraftChangeEffect => ({
    kind: 'drop',
    feed: { ...feed, suggestions: [doneSuggestion, replySuggestion] },
    read,
    suggestionId: 'suggestion-reply',
  });

  it('drops a deleted draft from its card and reads the feed', () => {
    expect(
      draftChangeEffect(feed, { draftId: 'draft-1', deleted: true })
    ).toEqual(dropped('now'));
  });

  it('drops a queued delete without a read, which would still find the draft', () => {
    expect(
      draftChangeEffect(feed, {
        draftId: 'draft-1',
        deleted: true,
        queued: true,
      })
    ).toEqual(dropped('not-yet'));
  });

  it('drops a sent draft and follows its suggestion until it closes', () => {
    expect(draftChangeEffect(feed, { draftId: 'draft-1', sent: true })).toEqual(
      dropped('until-answered')
    );
  });

  it('leaves a scheduled or unscheduled draft on its card', () => {
    expect(draftChangeEffect(feed, { draftId: 'draft-1' })).toEqual({
      kind: 'none',
    });
  });

  it('ignores a draft no card links', () => {
    for (const change of [
      { draftId: 'draft-2', deleted: true },
      { draftId: 'draft-2', sent: true },
      { draftId: 'draft-2', restoration: { originalDraftId: 'draft-3' } },
    ])
      expect(draftChangeEffect(feed, change)).toEqual({ kind: 'none' });
  });

  it('reads the feed when an Undo of a send restores a draft a card links', () => {
    expect(
      draftChangeEffect(feed, {
        draftId: 'draft-2',
        restoration: { originalDraftId: 'draft-1' },
      })
    ).toEqual({ kind: 'read' });
  });
});
