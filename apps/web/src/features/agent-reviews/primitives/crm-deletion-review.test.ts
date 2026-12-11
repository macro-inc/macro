/** @vitest-environment jsdom */
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Review, ReviewDecision } from '../core/review';
import {
  type CrmDeletionReview,
  createCrmDeletionReview,
} from './crm-deletion-review';

type Item = CrmDeletionReview['items'][number];

const preview = {
  companies: 1,
  contacts: 2,
  pipelines: 0,
  discussions: 0,
  domains: ['acme.example'],
  syncedCompanies: 1,
  revision: 'r1',
};
const initial: CrmDeletionReview = {
  id: 'review',
  sessionId: 'session',
  actingUser: 'macro|owner@macro.local',
  executionId: null,
  presentedAt: 1,
  decision: null,
  kind: 'crm_deletion',
  title: 'Delete Acme',
  revision: 0,
  updatedAt: 0,
  items: [
    {
      id: 'one',
      draft: {
        records: [{ type: 'company', id: 'acme' }],
        preview,
        blockDomains: null,
        requestKey: 'key-1',
        unconfirmed: false,
      },
      status: 'pending',
      error: null,
      result: null,
    },
  ],
};
const result = {
  removalId: 'removal',
  companies: ['acme'],
  contacts: ['ada', 'bo'],
  blockedDomains: ['acme.example'],
};

const cleanups: Array<() => void> = [];
afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
});

function setup(options: { canAct?: boolean; review?: CrmDeletionReview } = {}) {
  const [source, update] = createSignal<CrmDeletionReview>(
    options.review ?? initial
  );
  const decisions: ReviewDecision[] = [];
  const revise = (item: Partial<Item>) => {
    const current = source();
    update({
      ...current,
      revision: current.revision + 1,
      items: [{ ...current.items[0], ...item }],
    });
    return source();
  };
  const actions = {
    reload: async (): Promise<Review> => source(),
    decide: vi.fn(async (decision: ReviewDecision): Promise<Review> => {
      decisions.push(decision);
      if (decision.action !== 'edit')
        return revise({
          status: decision.action === 'submit' ? 'submitting' : 'dismissed',
          error: null,
        });
      if (decision.draft.kind !== 'crm_deletion') throw new Error('kind');
      return revise({
        draft: {
          ...source().items[0].draft,
          blockDomains: decision.draft.draft.blockDomains,
        },
      });
    }),
  };
  const deleted = vi.fn();
  const review = createRoot((dispose) => {
    cleanups.push(dispose);
    return createCrmDeletionReview({
      review: source,
      actions,
      canAct: () => options.canAct ?? true,
      deleted,
    });
  });
  /** The server settles the approved item. */
  const settle = async (item: Partial<Item>) => {
    revise(item);
    await Promise.resolve();
  };
  return { review, decisions, deleted, settle };
}

describe('an agent’s CRM deletion review', () => {
  it('blocks mail by default only when mail sync added a company, and saves the choice before Delete', async () => {
    const { review, decisions, deleted, settle } = setup();
    expect(review.block()).toBe(true);
    review.setBlock(false);
    expect(review.block()).toBe(false);
    expect(await review.approve()).toBe(true);
    expect(decisions).toEqual([
      {
        action: 'edit',
        revision: 0,
        item: 'one',
        draft: { kind: 'crm_deletion', draft: { blockDomains: false } },
      },
      { action: 'submit', revision: 1, items: ['one'] },
    ]);
    await settle({ status: 'completed', result });
    expect(deleted.mock.calls).toEqual([[result]]);

    const manual = setup({
      review: {
        ...initial,
        items: [
          {
            ...initial.items[0],
            draft: {
              ...initial.items[0].draft,
              preview: { ...preview, syncedCompanies: 0 },
            },
          },
        ],
      },
    });
    expect(manual.review.block()).toBe(false);
  });

  it('runs the follow-up once, for the deletion approved here', async () => {
    const { review, deleted, settle } = setup();
    await review.approve();
    await settle({ status: 'completed', result });
    await settle({ status: 'completed', result });
    expect(deleted.mock.calls).toEqual([[result]]);
  });

  it('runs no follow-up for a deletion approved elsewhere, or one counted again until it is approved', async () => {
    const elsewhere = setup();
    await elsewhere.settle({ status: 'completed', result });
    expect(elsewhere.deleted).not.toHaveBeenCalled();

    const { review, deleted, settle } = setup();
    await review.approve();
    await settle({
      status: 'pending',
      error: 'changed',
      draft: {
        ...initial.items[0].draft,
        preview: { ...preview, contacts: 3, revision: 'r2' },
        requestKey: 'key-2',
      },
    });
    expect(review.pending()).toBe(true);
    expect(review.preview()?.contacts).toBe(3);
    await settle({ status: 'completed', result });
    expect(deleted).not.toHaveBeenCalled();

    await settle({ status: 'pending', error: null, result: null });
    await review.approve();
    await settle({ status: 'completed', result });
    expect(deleted.mock.calls).toEqual([[result]]);
  });

  it('holds the mail-block choice while Delete retries an unanswered deletion', async () => {
    const { review, decisions, settle } = setup();
    await review.approve();
    await settle({
      status: 'pending',
      error: 'unanswered',
      draft: { ...initial.items[0].draft, unconfirmed: true },
    });
    expect(review.pending()).toBe(true);
    expect(review.blockLocked()).toBe(true);
    review.setBlock(false);
    expect(review.block()).toBe(true);
    expect(decisions.map((decision) => decision.action)).toEqual(['submit']);
    expect(await review.approve()).toBe(true);
  });

  it('decides nothing for someone else, or before the review is presented', async () => {
    const other = setup({ canAct: false });
    expect(await other.review.approve()).toBe(false);
    other.review.setBlock(false);
    expect(other.review.block()).toBe(true);
    expect(other.decisions).toEqual([]);

    const unpresented = setup({ review: { ...initial, presentedAt: null } });
    expect(await unpresented.review.dismiss()).toBe(false);
    expect(unpresented.decisions).toEqual([]);
  });

  it('names the deletion in the Trash only once the records went', async () => {
    const { review, settle } = setup();
    expect(review.removalId()).toBeUndefined();
    await settle({ status: 'submitting' });
    expect(review.removalId()).toBeUndefined();
    await settle({ status: 'completed', result });
    expect(review.removalId()).toBe('removal');
  });
});
