import {
  CrmDeletionReviewSummary,
  crmDeletionReviewTitle,
  useCrmDeletionReview,
} from '@app/features/crm/crm-deletion-review';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button } from '@ui/components/Button';
import { Card } from '@ui/components/Card';
import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';
import { match } from 'ts-pattern';
import type { ReviewActions } from '../core/review';
import {
  createCrmDeletionReview,
  type CrmDeletionReview as Review,
} from '../primitives/crm-deletion-review';

/**
 * An agent's request to delete CRM companies and people. It shows what the
 * deletion takes, counted as the person it is for, and only Delete here
 * deletes them, as that person.
 */
export function CrmDeletionReview(props: {
  review: Review;
  canAct: boolean;
  actions: ReviewActions;
}) {
  const crm = useCrmDeletionReview();
  const review = createCrmDeletionReview({
    review: () => props.review,
    actions: props.actions,
    canAct: () => props.canAct,
    deleted: (result) =>
      fireAndForget(
        crm.deleted({ companies: result.companies, contacts: result.contacts }),
        'agent-reviews'
      ),
  });
  const deleted = crm.deletedNames(review.removalId);
  // The agent's title is its own words; the heading states what goes.
  const heading = () => crmDeletionReviewTitle(review.records());
  let section: HTMLElement | undefined;
  // The buttons are disabled while deciding and go once it's decided, so
  // focus comes back to the card unless the person moved it elsewhere.
  const decide = async (decision: () => Promise<boolean>) => {
    await decision();
    const focused = document.activeElement;
    if (focused === document.body || section?.contains(focused))
      section?.focus({ preventScroll: true });
  };
  // The flag can still be loading when the card first shows.
  const view = () =>
    match(crm.availability())
      .with('loading', () => (
        <Skeleton.Root
          label="Loading review"
          class="my-3 flex flex-col gap-2 rounded-xl border border-edge-muted p-3"
        >
          <Skeleton.Line size="sm" width="1/3" />
          <Skeleton.Text lines={2} size="sm" />
        </Skeleton.Root>
      ))
      .with('off', () => (
        <div class="my-3 flex flex-wrap items-center justify-between gap-2">
          <p class="text-sm text-ink-muted">
            Deleting companies and people isn’t turned on.
          </p>
          <Show when={props.canAct && review.pending()}>
            <Button
              variant="ghost"
              size="sm"
              disabled={review.locked()}
              onClick={() =>
                fireAndForget(decide(review.dismiss), 'agent-reviews')
              }
            >
              Dismiss
            </Button>
          </Show>
        </div>
      ))
      .with('on', () => (
        <Card variant="filled" depth={3} class="my-3 p-3">
          <section
            ref={section}
            tabIndex={-1}
            aria-label={heading()}
            class="flex min-w-0 flex-col gap-3 outline-none"
          >
            <h3 class="text-sm font-semibold text-ink">{heading()}</h3>
            <Show
              when={review.preview()}
              fallback={
                <p class="text-sm text-ink-muted">
                  Counting what this deletes…
                </p>
              }
            >
              {(preview) => (
                <CrmDeletionReviewSummary
                  preview={{ ...preview(), records: review.records() }}
                  deleted={deleted}
                  block={review.block()}
                  onBlockChange={review.setBlock}
                  blockLocked={review.blockLocked()}
                />
              )}
            </Show>
            <Show when={review.alert()}>
              {(alert) => (
                <p role="alert" class="text-sm text-failure">
                  {alert()}
                </p>
              )}
            </Show>
            <Show when={review.status()}>
              {(status) => (
                <p role="status" class="text-xs text-ink-muted">
                  {status()}
                </p>
              )}
            </Show>
            <Show when={review.stale()}>
              <div>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() =>
                    fireAndForget(review.reload(), 'agent-reviews')
                  }
                >
                  Reload saved review
                </Button>
              </div>
            </Show>
            <Show when={props.canAct && review.pending()}>
              <footer class="flex flex-wrap items-center justify-end gap-2">
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={review.locked()}
                  onClick={() =>
                    fireAndForget(decide(review.dismiss), 'agent-reviews')
                  }
                >
                  Dismiss
                </Button>
                <Button
                  variant="danger"
                  size="sm"
                  disabled={review.locked() || !review.preview()}
                  onClick={() =>
                    fireAndForget(decide(review.approve), 'agent-reviews')
                  }
                >
                  Delete
                </Button>
              </footer>
            </Show>
          </section>
        </Card>
      ))
      .exhaustive();
  return <>{view()}</>;
}
