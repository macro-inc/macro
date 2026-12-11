import type {
  CrmDeletionDraft,
  CrmDeletionResult,
} from '@service-agent-reviews/generated/types';
import { type Accessor, createEffect, createSignal, on } from 'solid-js';
import { match } from 'ts-pattern';
import type { Review, ReviewActions } from '../core/review';
import { createReviewController } from './review-controller';

export type CrmDeletionReview = Extract<Review, { kind: 'crm_deletion' }>;

/** Mail sync added one of the companies, so its mail would add it again. */
function blocksByDefault(draft: CrmDeletionDraft) {
  return Boolean(
    draft.preview &&
      draft.preview.syncedCompanies > 0 &&
      draft.preview.domains.length > 0
  );
}

/**
 * An agent's request to delete CRM companies and people, approved in its
 * card: the mail-block choice saves as it changes, Delete approves the
 * counts shown, and once a deletion approved here goes through, `deleted`
 * runs once with what went.
 */
export function createCrmDeletionReview(options: {
  review: Accessor<CrmDeletionReview>;
  actions: ReviewActions;
  canAct: Accessor<boolean>;
  deleted: (result: CrmDeletionResult) => void;
}) {
  const controller = createReviewController(options.review, options.actions);
  const record = () => controller.record() as CrmDeletionReview;
  const item = () => record().items[0];
  // The choice shows at once; the saved draft catches up after the save.
  const [chosen, setChosen] = createSignal<boolean>();
  createEffect(on(controller.generation, () => setChosen(undefined)));
  let approved = false;
  // Approving first saves a pending mail-block edit, which comes back still
  // pending: only a decided item, or one sent back from Deleting…, settles it.
  createEffect(
    on(item, (current, previous) => {
      if (!approved || current === previous) return;
      if (current.status === 'submitting') return;
      if (current.status === 'pending' && previous?.status !== 'submitting')
        return;
      approved = false;
      if (current.status === 'completed' && current.result)
        options.deleted(current.result);
    })
  );
  const pending = () => item()?.status === 'pending';
  const locked = () =>
    !options.canAct() ||
    !pending() ||
    controller.busy() ||
    Boolean(controller.error()) ||
    controller.stale() ||
    record().presentedAt == null;
  const block = () =>
    chosen() ?? item()?.draft.blockDomains ?? blocksByDefault(item().draft);
  // Delete again replays the unanswered one, so its choice holds.
  const blockLocked = () => locked() || Boolean(item()?.draft.unconfirmed);
  return {
    records: () => item()?.draft.records ?? [],
    /** The deletion in the CRM Trash, once the records went. */
    removalId: () =>
      item()?.status === 'completed'
        ? (item().result?.removalId ?? undefined)
        : undefined,
    preview: () => item()?.draft.preview ?? undefined,
    block,
    pending,
    locked,
    blockLocked,
    /** Why the last approval deleted nothing, or what went wrong here. */
    alert: () =>
      controller.error() ??
      controller.validation() ??
      item()?.error ??
      undefined,
    status: () =>
      match(item()?.status)
        .with('submitting', () => 'Deleting…')
        .with('completed', () => 'Deleted')
        .with('dismissed', () => 'Dismissed')
        .with(
          'unknown',
          () => 'Outcome unknown — check the CRM Trash before asking again.'
        )
        .with('pending', () => undefined)
        .exhaustive(),
    stale: () => controller.stale() || Boolean(controller.error()),
    setBlock(next: boolean) {
      if (blockLocked() || next === block()) return;
      setChosen(next);
      controller.edit(item().id, {
        kind: 'crm_deletion',
        draft: { blockDomains: next },
      });
    },
    async approve() {
      if (locked()) return false;
      approved = true;
      const done = await controller.decide('submit', [item().id]);
      if (!done) approved = false;
      return done;
    },
    async dismiss() {
      if (locked()) return false;
      return controller.decide('dismiss', [item().id]);
    },
    reload: () => controller.reload(),
  };
}
