import { withEntityNotifications } from '@app/features/soup/entity-notifications';
import {
  clause,
  compileGraphqlClause,
  confine,
  graphqlFiltersFromFacetTrees,
  type TargetExpr,
} from '@app/features/soup/filters';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { isGithubPrEntity } from '@entity';
import { useSoupItemsQuery } from '@queries/soup/items';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import type { Accessor } from 'solid-js';
import type {
  ReviewsFilterSelection,
  ReviewsReviewFilterId,
  ReviewsScope,
  ReviewsSortId,
} from '../reviews-types';

/** What the Reviews list asks the backend for. */
export type ReviewsServerFilter = {
  scope: ReviewsScope;
  /**
   * Repository and author selections are numeric GitHub ids, assignees are
   * numeric GitHub user ids, and labels are label names.
   */
  filters: ReviewsFilterSelection;
  /** The viewer's GitHub user id, which the "me" scopes and filters match. */
  viewerGithubUserId?: string;
  /** Text a pull request's title, `owner/repo`, number, or author login contains. */
  search?: string;
};

const REVIEWS_SORTS: Record<
  ReviewsSortId,
  Pick<SoupInitialInput, 'sortMethod' | 'sortDirection'>
> = {
  // Priority comes from links, so loaded rows are ordered on the client.
  priority: { sortMethod: 'UPDATED_AT', sortDirection: 'DESC' },
  recently_updated: { sortMethod: 'UPDATED_AT', sortDirection: 'DESC' },
  least_recently_updated: { sortMethod: 'UPDATED_AT', sortDirection: 'ASC' },
  newest: { sortMethod: 'CREATED_AT', sortDirection: 'DESC' },
  oldest: { sortMethod: 'CREATED_AT', sortDirection: 'ASC' },
};

const anyOf = (field: string, ids: readonly string[]) =>
  clause.or(...ids.map((id) => clause.eq(field, id)));

function reviewClause(
  id: ReviewsReviewFilterId,
  viewer: string | undefined
): TargetExpr | undefined {
  switch (id) {
    case 'reviewed_by_me':
      return viewer
        ? clause.eq('githubPullRequestReviewedBy', viewer)
        : undefined;
    case 'not_reviewed_by_me':
      return viewer
        ? clause.not(clause.eq('githubPullRequestReviewedBy', viewer))
        : undefined;
    case 'awaiting_my_review':
      return viewer
        ? clause.eq('githubPullRequestReviewRequested', viewer)
        : undefined;
  }
}

const SCOPE_FIELDS: Partial<Record<ReviewsScope, string>> = {
  authored: 'githubPullRequestAuthorId',
  assigned: 'githubPullRequestAssigneeId',
  review_requests: 'githubPullRequestReviewRequested',
};

/**
 * The Reviews list input. Backend participant matching requires the viewer's
 * linked GitHub user ID.
 */
export function reviewsSoupInput(
  sort: ReviewsSortId,
  filter: ReviewsServerFilter
): SoupInitialInput {
  const { filters, viewerGithubUserId: viewer } = filter;
  const pullRequest: TargetExpr[] = [];
  if (filters.status.length > 0)
    pullRequest.push(anyOf('githubPullRequestStatus', filters.status));
  if (filters.repository.length > 0)
    pullRequest.push(
      anyOf('githubPullRequestRepositoryId', filters.repository)
    );
  if (filters.author.length > 0)
    pullRequest.push(anyOf('githubPullRequestAuthorId', filters.author));
  if (filters.assignee.length > 0)
    pullRequest.push(anyOf('githubPullRequestAssigneeId', filters.assignee));
  if (filters.label.length > 0)
    pullRequest.push(anyOf('githubPullRequestLabel', filters.label));
  const reviews = filters.review.flatMap(
    (id) => reviewClause(id as ReviewsReviewFilterId, viewer) ?? []
  );
  if (reviews.length > 0) pullRequest.push(clause.or(...reviews));
  const scopeField = SCOPE_FIELDS[filter.scope];
  if (scopeField && viewer) pullRequest.push(clause.eq(scopeField, viewer));
  const search = filter.search?.trim();
  if (search) pullRequest.push(clause.eq('githubPullRequestSearch', search));

  return {
    limit: 100,
    expand: true,
    ...REVIEWS_SORTS[sort],
    filters: graphqlFiltersFromFacetTrees(
      compileGraphqlClause(
        confine({
          fef:
            filter.scope === 'involving'
              ? clause.and(
                  clause.eq('foreignEntitySource', 'github_pull_request'),
                  clause.eq('foreignEntityIncludesMe', true)
                )
              : clause.eq('foreignEntitySource', 'github_pull_request'),
          ...(pullRequest.length > 0
            ? { ghprf: clause.and(...pullRequest) }
            : {}),
        })
      )
    ),
  };
}

/** GitHub pull requests accessible through Soup, with pagination. */
export function useReviewsQuery(
  sort: Accessor<ReviewsSortId>,
  filter: Accessor<ReviewsServerFilter>,
  enabled: Accessor<boolean>
) {
  const notificationSource = useGlobalNotificationSource();
  const query = useSoupItemsQuery(
    () => reviewsSoupInput(sort(), filter()),
    () => ({ enabled: enabled(), showSupportedForeignEntities: true })
  );

  const reviews = () => {
    if (!query.isEnabled || query.isLoading) return [];
    const statuses = filter().filters.status;
    return (
      (query.data?.entities ?? [])
        .filter(isGithubPrEntity)
        // Gateway metadata can arrive before Soup reconciles page membership.
        .filter(
          (entity) =>
            statuses.length === 0 || statuses.includes(entity.metadata.status)
        )
        .map((entity) => withEntityNotifications(entity, notificationSource))
    );
  };
  return {
    reviews,
    isLoading: () => query.isLoading,
    error: () => (reviews().length === 0 ? query.error : undefined),
    pageError: () => query.error,
    hasMore: () => query.hasNextPage,
    isLoadingMore: () => query.isFetchingNextPage,
    loadMore: () => query.fetchNextPage(),
    retry: () => query.refetch(),
  };
}
