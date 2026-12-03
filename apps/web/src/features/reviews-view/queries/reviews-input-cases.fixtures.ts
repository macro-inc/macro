import {
  DEFAULT_REVIEWS_FILTERS,
  EMPTY_REVIEWS_FILTERS,
  REVIEWS_SCOPES,
  type ReviewsFilterSelection,
  type ReviewsSortId,
} from '../reviews-types';
import type { ReviewsServerFilter } from './use-reviews-query';

const SORTS: ReviewsSortId[] = [
  'priority',
  'recently_updated',
  'least_recently_updated',
  'newest',
  'oldest',
];

const EVERY_FILTER: ReviewsFilterSelection = {
  ...EMPTY_REVIEWS_FILTERS,
  status: ['open', 'merged'],
  repository: ['101', '102'],
  author: ['201'],
  assignee: ['301', '302'],
  label: ['bug'],
  review: ['reviewed_by_me', 'not_reviewed_by_me', 'awaiting_my_review'],
};

/** Reviews list inputs over every scope and sort, by case name. */
export function reviewsInputCases(): Record<
  string,
  { sort: ReviewsSortId; filter: ReviewsServerFilter }
> {
  const cases: Record<
    string,
    { sort: ReviewsSortId; filter: ReviewsServerFilter }
  > = {};
  for (const scope of REVIEWS_SCOPES)
    for (const viewer of ['9001', undefined]) {
      const who = viewer ? 'viewer' : 'no-viewer';
      for (const sort of SORTS)
        cases[`reviews.${scope}.${who}.${sort}`] = {
          sort,
          filter: {
            scope,
            filters: DEFAULT_REVIEWS_FILTERS,
            viewerGithubUserId: viewer,
          },
        };
      cases[`reviews.${scope}.${who}.empty`] = {
        sort: 'priority',
        filter: {
          scope,
          filters: EMPTY_REVIEWS_FILTERS,
          viewerGithubUserId: viewer,
        },
      };
      cases[`reviews.${scope}.${who}.every-filter`] = {
        sort: 'newest',
        filter: { scope, filters: EVERY_FILTER, viewerGithubUserId: viewer },
      };
    }
  return cases;
}
