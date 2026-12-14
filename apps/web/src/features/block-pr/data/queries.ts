import {
  type GithubPullRequestEntity,
  isGithubPrEntity,
} from '@entity/types/entity';
import { buildGraphqlNonEmailEntitySoupInput } from '@queries/soup/graphql/entity-input';
import { useSoupItemsQuery } from '@queries/soup/items';
import type { GithubPullRequestWithDetails } from '@queries/storage/github-pull-requests';
import type { GithubPullRequestReview } from '@service-storage/generated/schemas/githubPullRequestReview';
import type { Accessor } from 'solid-js';

import type { PrRef } from '../util/prKey';
import { prDisplayName } from '../util/prKey';

const PR_STALE_TIME = 60 * 1000;

export type PrGithubUser = { githubUserId: string; login?: string };

export type PrReviewer = PrGithubUser & {
  state: 'requested' | GithubPullRequestReview['state'];
  submittedAt?: string;
};

const REVIEW_STATE_ORDER: PrReviewer['state'][] = [
  'changes_requested',
  'approved',
  'commented',
  'requested',
  'dismissed',
];

export type PrForeignEntityData = {
  id: string;
  prRef: PrRef;
  pullRequest: GithubPullRequestWithDetails;
  headBranch?: string;
  githubCreatedAt?: string;
  authorGithubUserId?: string;
  assignees?: PrGithubUser[];
  requestedReviewers?: PrGithubUser[];
  reviewers?: PrReviewer[];
  baseBranch?: string;
  defaultBranch?: string;
  baseIsDefault?: boolean;
  /** Native stack shares the Soup record's sync-owned lifetime, without another read. */
  stack?: GithubPullRequestEntity['metadata']['stack'];
  /** Source-only identity links are not part of the Soup record. */
  linkedMacroUsers?: Record<string, string>;
};

function prReviewersFromMetadata(
  metadata: GithubPullRequestEntity['metadata']
): PrReviewer[] | undefined {
  const requestedIds = metadata.requestedReviewerGithubUserIds;
  const reviews = metadata.reviews;
  if (requestedIds === undefined || reviews === undefined) return undefined;

  const reviewers = new Map<string, PrReviewer>();
  for (const user of metadata.requestedReviewers ?? []) {
    if (!requestedIds?.includes(user.githubUserId)) continue;
    reviewers.set(user.githubUserId, {
      githubUserId: user.githubUserId,
      login: user.login ?? undefined,
      state: 'requested',
    });
  }
  for (const githubUserId of requestedIds ?? []) {
    if (!reviewers.has(githubUserId)) {
      reviewers.set(githubUserId, { githubUserId, state: 'requested' });
    }
  }
  for (const review of reviews ?? []) {
    const previous = reviewers.get(review.reviewerGithubUserId);
    reviewers.set(review.reviewerGithubUserId, {
      githubUserId: review.reviewerGithubUserId,
      login: review.reviewerLogin ?? previous?.login,
      state: review.state,
      submittedAt: review.submittedAt ?? undefined,
    });
  }
  return [...reviewers.values()].sort(
    (a, b) =>
      REVIEW_STATE_ORDER.indexOf(a.state) -
        REVIEW_STATE_ORDER.indexOf(b.state) ||
      (a.login ?? a.githubUserId).localeCompare(
        b.login ?? b.githubUserId,
        undefined,
        { sensitivity: 'base' }
      ) ||
      a.githubUserId.localeCompare(b.githubUserId)
  );
}

export function prForeignEntityDataFromSoup(
  entity: GithubPullRequestEntity
): PrForeignEntityData {
  const metadata = entity.metadata;
  const prRef: PrRef = {
    owner: metadata.owner,
    repo: metadata.repo,
    number: metadata.number,
  };
  const baseBranch = metadata.baseBranch;
  const defaultBranch = metadata.defaultBranch;

  return {
    id: entity.id,
    prRef,
    stack: metadata.stack,
    headBranch: metadata.headBranch,
    githubCreatedAt: metadata.githubCreatedAt,
    authorGithubUserId: metadata.authorGithubUserId,
    assignees: metadata.assignees?.map((user) => ({
      githubUserId: user.githubUserId,
      login: user.login ?? undefined,
    })),
    requestedReviewers: metadata.requestedReviewerGithubUserIds?.map(
      (githubUserId) => {
        const user = metadata.requestedReviewers?.find(
          (candidate) => candidate.githubUserId === githubUserId
        );
        return { githubUserId, login: user?.login ?? undefined };
      }
    ),
    reviewers: prReviewersFromMetadata(metadata),
    baseBranch,
    defaultBranch,
    baseIsDefault:
      baseBranch !== undefined && defaultBranch !== undefined
        ? baseBranch === defaultBranch
        : undefined,
    pullRequest: {
      additions: metadata.additions,
      authorLogin: metadata.authorLogin,
      description: metadata.description,
      checks: metadata.checks,
      comments: metadata.comments,
      draft: metadata.draft,
      deletions: metadata.deletions,
      displayName: prDisplayName(prRef),
      foreignEntityId: entity.id,
      githubKey: entity.foreignId,
      labels: metadata.labels,
      name: metadata.name,
      number: metadata.number,
      owner: metadata.owner,
      repo: metadata.repo,
      status: metadata.status,
      url: metadata.url,
      reviews: metadata.reviews,
      requestedReviewerGithubUserIds: metadata.requestedReviewerGithubUserIds,
      reviewDecision: metadata.reviewDecision,
      mergedBy: metadata.mergedBy,
      closedBy: metadata.closedBy,
      mergedAt: metadata.mergedAt,
      closedAt: metadata.closedAt,
    },
  };
}

/** Read one internal foreign-entity record through Soup's cache-first identity. */
export function usePrForeignEntityQuery(id: Accessor<string>) {
  const query = useSoupItemsQuery(
    // No mail view, which would evaluate the lookup on the Mail path.
    () => buildGraphqlNonEmailEntitySoupInput('FOREIGN_ENTITY', id())?.initial,
    () => ({
      enabled: Boolean(id()),
      staleTime: PR_STALE_TIME,
      keepPreviousData: false,
      showSupportedForeignEntities: true,
      graphqlCacheFirstEntities: [
        { entityType: 'FOREIGN_ENTITY', entityId: id() },
      ],
    })
  );
  return {
    get data(): PrForeignEntityData | undefined {
      const entity = query.isPending
        ? undefined
        : query.data?.entities.find(
            (candidate) => candidate.id === id() && isGithubPrEntity(candidate)
          );
      return entity && isGithubPrEntity(entity)
        ? prForeignEntityDataFromSoup(entity)
        : undefined;
    },
    get status(): 'pending' | 'error' | 'success' {
      if (query.error) return 'error';
      if (query.isPending) return 'pending';
      return query.data?.entities.some(
        (entity) => entity.id === id() && isGithubPrEntity(entity)
      )
        ? 'success'
        : 'error';
    },
    get isPending() {
      return query.isPending;
    },
    get isLoading() {
      return query.isLoading;
    },
    refetch: () => query.refetch(),
  };
}
