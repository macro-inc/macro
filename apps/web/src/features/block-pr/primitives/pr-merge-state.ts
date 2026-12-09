import type {
  PrPageReadModel,
  PrPageReviewer,
} from '../context/pr-page-read-model';
import { groupChecks } from '../data/checks';

export type PrMergeBlocker =
  | 'draft'
  | 'conflicts'
  | 'checks-failed'
  | 'changes-requested'
  | 'review-requested'
  | 'checks-running'
  | 'ready';

/** Read only observed reviewer data; absence stays distinct from an empty list. */
export function prPageReviewers(
  page: Pick<PrPageReadModel, 'reviewers' | 'requestedReviewers'>
): PrPageReviewer[] | undefined {
  return (
    page.reviewers ??
    page.requestedReviewers?.map((person) => ({
      ...person,
      state: 'requested' as const,
    }))
  );
}

/** One headline wins even when several independently known requirements block. */
export function prMergeState(page: PrPageReadModel) {
  const reviewers = prPageReviewers(page);
  const requested =
    reviewers?.filter((reviewer) => reviewer.state === 'requested') ?? [];
  const changesRequested =
    reviewers?.filter((reviewer) => reviewer.state === 'changes_requested') ??
    [];
  const checks = groupChecks(page.pullRequest.checks ?? []);
  const approved =
    reviewers?.filter((reviewer) => reviewer.state === 'approved').length ?? 0;
  const missingApprovals =
    page.requiredApprovals !== undefined && approved < page.requiredApprovals;
  const viewer = reviewers?.find(
    (reviewer) => reviewer.githubUserId === page.viewerGithubUserId
  );
  const viewerRequested =
    !page.viewerIsAuthor &&
    (viewer?.state === 'requested' ||
      page.requestedReviewers?.some(
        (reviewer) => reviewer.githubUserId === page.viewerGithubUserId
      ) === true);
  const viewerRequestedChanges =
    !page.viewerIsAuthor && viewer?.state === 'changes_requested';
  let blocker: PrMergeBlocker = 'ready';
  if (page.pullRequest.draft) blocker = 'draft';
  else if (page.mergeState === 'conflicting') blocker = 'conflicts';
  else if (checks.failed.length) blocker = 'checks-failed';
  else if (
    changesRequested.length ||
    page.pullRequest.reviewDecision === 'changes_requested'
  )
    blocker = 'changes-requested';
  else if (
    requested.length ||
    missingApprovals ||
    page.pullRequest.reviewDecision === 'review_required'
  )
    blocker = 'review-requested';
  else if (checks.pending.length) blocker = 'checks-running';

  const requester = viewerRequestedChanges ? viewer : changesRequested[0];
  // A review's comment count and link require its actual stored review identity.
  const reviews = requester
    ? page.comments.filter((comment) => {
        if (
          comment.source !== 'review' ||
          comment.reviewState !== 'changes_requested'
        )
          return false;
        const sameReviewer =
          comment.authorId != null
            ? comment.authorId.toString() === requester.githubUserId
            : !!requester.login &&
              comment.authorLogin?.toLowerCase() ===
                requester.login.toLowerCase();
        if (!sameReviewer) return false;
        return (
          !requester.submittedAt ||
          (!!comment.createdAt &&
            Date.parse(comment.createdAt) === Date.parse(requester.submittedAt))
        );
      })
    : [];
  let review = reviews.length === 1 ? reviews[0] : undefined;
  if (
    reviews.length > 1 &&
    reviews.every(
      (comment) =>
        comment.createdAt && Number.isFinite(Date.parse(comment.createdAt))
    )
  ) {
    const sorted = [...reviews].sort(
      (a, b) => Date.parse(b.createdAt ?? '') - Date.parse(a.createdAt ?? '')
    );
    if (
      Date.parse(sorted[0].createdAt ?? '') !==
      Date.parse(sorted[1].createdAt ?? '')
    )
      review = sorted[0];
  }
  return {
    blocker,
    reviewers,
    requested,
    requester,
    viewer,
    viewerRequested,
    viewerRequestedChanges,
    viewerReviewer:
      !page.viewerIsAuthor &&
      (page.viewerIsReviewer === true ||
        viewerRequested ||
        viewerRequestedChanges),
    checks,
    approved,
    review,
    reviewComments: review
      ? page.comments.filter(
          (comment) =>
            comment.source === 'review_comment' &&
            comment.pullRequestReviewId === review.id
        ).length
      : undefined,
  };
}
