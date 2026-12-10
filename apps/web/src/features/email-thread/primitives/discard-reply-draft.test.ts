import { describe, expect, it } from 'vitest';
import {
  type DeleteEmailDraft,
  DraftDiscardChangedElsewhere,
  DraftPersistRejected,
} from '../../email-compose/context/compose-capabilities';
import { message } from '../tests/fixtures';
import {
  type DiscardReplyDraftDeps,
  discardReplyDraft,
} from './discard-reply-draft';

const DRAFT = message('draft', {
  is_draft: true,
  replying_to_id: 'parent',
  thread_db_id: 'thread',
  link_id: 'inbox',
  draft_generation: 3,
});

/** Records what the card's delete asked for and what it showed. */
function deps(deleteDraft: (input: DeleteEmailDraft) => Promise<void>) {
  const deleted: DeleteEmailDraft[] = [];
  const forgotten: [messageId: string, draftId: string][] = [];
  const shown: string[] = [];
  const reported: unknown[] = [];
  let refreshes = 0;
  const notice = (kind: string) => () => {
    shown.push(kind);
    return undefined;
  };
  const value: DiscardReplyDraftDeps = {
    drafts: {
      deleteDraft: async (input) => {
        deleted.push(input);
        await deleteDraft(input);
      },
    },
    notices: {
      feedback: {
        success: notice('success'),
        failure: notice('failure'),
        alert: notice('alert'),
        loading: notice('loading'),
        dismiss: () => {},
      },
      reportError: (error) => reported.push(error),
    },
    forget: (messageId, draftId) => forgotten.push([messageId, draftId]),
    refresh: async () => {
      refreshes += 1;
    },
  };
  return {
    value,
    deleted,
    forgotten,
    shown,
    reported,
    refreshes: () => refreshes,
  };
}

describe('deleting a reply draft from its card', () => {
  it('deletes the draft the way the composer does, then forgets that draft', async () => {
    const card = deps(async () => {});
    expect(await discardReplyDraft(card.value, 'parent', DRAFT)).toBe(true);
    expect(card.deleted).toEqual([
      {
        draftId: 'draft',
        draftGeneration: 3,
        threadId: 'thread',
        inboxId: 'inbox',
      },
    ]);
    expect(card.forgotten).toEqual([['parent', 'draft']]);
    expect(card.shown).toEqual([]);
  });

  it('discards only the version of the working copy the card shows', async () => {
    const card = deps(async () => {});
    const shown = { generation: 'generation', revision: 4 };
    await discardReplyDraft(card.value, 'parent', DRAFT, shown);
    expect(card.deleted).toMatchObject([{ expectedLocalVersion: shown }]);
  });

  it('keeps the draft and says so when another tab changed it past what the card shows', async () => {
    const card = deps(async () => {
      throw new DraftDiscardChangedElsewhere();
    });
    expect(
      await discardReplyDraft(card.value, 'parent', DRAFT, {
        generation: 'generation',
        revision: 4,
      })
    ).toBe(false);
    expect(card.forgotten).toEqual([]);
    expect(card.shown).toEqual(['alert']);
    expect(card.reported).toEqual([]);
    expect(card.refreshes()).toBe(0);
  });

  it('forgets a draft that was sent meanwhile, as the composer does', async () => {
    const card = deps(async () => {
      throw new DraftPersistRejected('DRAFT_ALREADY_SENT');
    });
    expect(await discardReplyDraft(card.value, 'parent', DRAFT)).toBe(true);
    expect(card.forgotten).toEqual([['parent', 'draft']]);
  });

  it('keeps the draft, says so and reads the thread again when the delete fails', async () => {
    const failure = new Error('offline');
    const card = deps(async () => {
      throw failure;
    });
    expect(await discardReplyDraft(card.value, 'parent', DRAFT)).toBe(false);
    expect(card.forgotten).toEqual([]);
    expect(card.shown).toEqual(['failure']);
    expect(card.reported).toEqual([failure]);
    expect(card.refreshes()).toBe(1);
  });

  it('leaves a scheduled draft until its schedule is cancelled', async () => {
    const card = deps(async () => {});
    const scheduled = {
      ...DRAFT,
      scheduled_send_time: '2026-12-05T09:00:00Z',
    };
    expect(await discardReplyDraft(card.value, 'parent', scheduled)).toBe(
      false
    );
    expect(card.deleted).toEqual([]);
    expect(card.forgotten).toEqual([]);
    expect(card.shown).toEqual(['alert']);
  });
});
