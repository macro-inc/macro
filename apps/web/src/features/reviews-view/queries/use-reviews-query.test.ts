import type { GithubPullRequestEntity } from '@entity';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { expect, it, vi } from 'vitest';
import { reviewsInputCases } from './reviews-input-cases.fixtures';
import {
  type ReviewsServerFilter,
  reviewsSoupInput,
  useReviewsQuery,
} from './use-reviews-query';

const { query } = vi.hoisted(() => ({
  query: {
    data: { entities: [] as GithubPullRequestEntity[] },
    isEnabled: true,
    isLoading: false,
  },
}));
vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: () => query,
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({}),
}));

it.each(Object.entries(reviewsInputCases()))(
  '%s sends the first page and input key it sent before',
  (name, { sort, filter }) => {
    expect(firstPageRecord(reviewsSoupInput(sort, filter))).toEqual(
      recordedFirstPage(name)
    );
  }
);

it('asks the server for the search alongside the scope and filters', () => {
  const filter: ReviewsServerFilter = {
    scope: 'authored',
    filters: {
      status: ['open'],
      repository: [],
      author: [],
      assignee: [],
      label: [],
      review: [],
      linked: [],
      origin: [],
      priority: [],
    },
    viewerGithubUserId: '9001',
  };
  const searched = reviewsSoupInput('newest', {
    ...filter,
    search: '  fix cache ',
  }).filters?.githubPullRequestFilter;

  expect(JSON.stringify(searched)).toContain(
    '{"literal":{"search":"fix cache"}}'
  );
  expect(JSON.stringify(searched)).toContain('{"literal":{"status":"OPEN"}}');
  expect(JSON.stringify(searched)).toContain('{"literal":{"author":"9001"}}');
  expect(reviewsSoupInput('newest', { ...filter, search: '   ' })).toEqual(
    reviewsSoupInput('newest', filter)
  );
});

it('removes a closed PR before Soup replaces its previous page membership', () => {
  const row: GithubPullRequestEntity = {
    id: 'pr-record',
    name: 'Pull request',
    ownerId: 'viewer',
    type: 'foreign',
    foreignId: 'example/repo/pull/1',
    foreignSource: 'github_pull_request',
    storedForId: 'team',
    storedForAuthEntity: 'team',
    metadata: {
      number: 1,
      name: 'Pull request',
      owner: 'example',
      repo: 'repo',
      url: 'https://github.com/example/repo/pull/1',
      status: 'open',
      additions: 0,
      deletions: 0,
      comments: [],
      checks: [],
      labels: [],
    },
  };
  query.data.entities = [row];
  const filter: ReviewsServerFilter = {
    scope: 'all',
    filters: {
      status: ['open'],
      repository: [],
      author: [],
      assignee: [],
      label: [],
      review: [],
      linked: [],
      origin: [],
      priority: [],
    },
  };
  const reviews = useReviewsQuery(
    () => 'newest',
    () => filter,
    () => true
  );
  expect(reviews.reviews().map((entity) => entity.id)).toEqual(['pr-record']);

  query.data.entities = [
    { ...row, metadata: { ...row.metadata, status: 'merged' } },
  ];
  expect(reviews.reviews()).toEqual([]);

  filter.filters.status = ['merged'];
  expect(reviews.reviews().map((entity) => entity.id)).toEqual(['pr-record']);
});
