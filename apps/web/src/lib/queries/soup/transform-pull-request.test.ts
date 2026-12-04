import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { expect, it, vi } from 'vitest';
import { graphqlSoupEntity } from './graphql/soup-entity';

vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: {},
  itemToSafeName: vi.fn(),
}));
vi.mock('@core/context/channels', () => ({ useChannelsContext: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));

it('retains review requests, latest reviews, and closing details on Reviews rows', () => {
  const metadata = {
    githubKey: 'owner/repo/pull/7',
    owner: 'owner',
    repo: 'repo',
    number: 7,
    url: 'https://github.com/owner/repo/pull/7',
    displayName: 'owner/repo#7',
    status: 'merged',
    draft: false,
    requestedReviewerGithubUserIds: ['42'],
    reviews: [
      {
        reviewerGithubUserId: '43',
        state: 'approved',
        submittedAt: '2026-11-01T10:00:00Z',
      },
    ],
    reviewDecision: 'approved',
    mergedBy: { githubUserId: '7', login: 'merger' },
    closedBy: { githubUserId: '8', login: 'closer' },
    mergedAt: '2026-11-01T12:00:00Z',
    closedAt: '2026-11-01T12:00:00Z',
  };
  const item: GraphqlSoupItem = {
    __typename: 'GraphqlSoupForeignEntity',
    id: 'pr',
    foreignEntityId: metadata.githubKey,
    foreignEntitySource: 'github_pull_request',
    storedForId: 'viewer',
    storedForAuthEntity: 'user',
    createdAt: '2026-11-01T10:00:00Z',
    updatedAt: '2026-11-01T12:00:00Z',
    sourceMetadata: metadata,
    cacheProjection: null,
    frecencyScore: 0,
    entityType: 'FOREIGN_ENTITY',
    displayName: metadata.displayName,
    isFavorited: false,
  };
  expect(graphqlSoupEntity(item)).toMatchObject({
    metadata: {
      requestedReviewerGithubUserIds: ['42'],
      reviews: metadata.reviews,
      reviewDecision: 'approved',
      draft: false,
      mergedBy: metadata.mergedBy,
      closedBy: metadata.closedBy,
      mergedAt: metadata.mergedAt,
      closedAt: metadata.closedAt,
    },
  });
});

// Null review collections mean unknown, not a confirmed empty review state.
it.each([undefined, null])('preserves unknown PR details (%s)', (unknown) => {
  const item: GraphqlSoupItem = {
    __typename: 'GraphqlSoupForeignEntity',
    id: 'unknown-pr',
    foreignEntityId: 'owner/repo/pull/8',
    foreignEntitySource: 'github_pull_request',
    storedForId: 'viewer',
    storedForAuthEntity: 'user',
    createdAt: '2026-11-01T10:00:00Z',
    updatedAt: '2026-11-01T12:00:00Z',
    sourceMetadata: {
      draft: unknown,
      requestedReviewerGithubUserIds: unknown,
      reviews: unknown,
      reviewDecision: unknown,
      mergedBy: unknown,
      closedBy: unknown,
      mergedAt: unknown,
      closedAt: unknown,
    },
    cacheProjection: null,
    frecencyScore: 0,
    entityType: 'FOREIGN_ENTITY',
    displayName: 'PR',
    isFavorited: false,
  };
  expect(graphqlSoupEntity(item)).toMatchObject({
    metadata: {
      draft: undefined,
      requestedReviewerGithubUserIds: undefined,
      reviews: undefined,
      reviewDecision: undefined,
      mergedBy: undefined,
      closedBy: undefined,
      mergedAt: undefined,
      closedAt: undefined,
    },
  });
});
