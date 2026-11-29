import type { PrPageReviewer } from '../context/pr-page-read-model';

const REVIEWER_ORDER: Record<PrPageReviewer['state'], number> = {
  changes_requested: 0,
  approved: 1,
  commented: 2,
  requested: 3,
  dismissed: 4,
};

export function orderPrReviewers(
  reviewers: readonly PrPageReviewer[]
): PrPageReviewer[] {
  return [...reviewers].sort(
    (a, b) =>
      REVIEWER_ORDER[a.state] - REVIEWER_ORDER[b.state] ||
      (a.login ?? a.githubUserId).localeCompare(b.login ?? b.githubUserId)
  );
}
