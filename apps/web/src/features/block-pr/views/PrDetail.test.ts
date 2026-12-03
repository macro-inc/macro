import type { GithubPullRequestEntity } from '@entity/types/entity';
import { describe, expect, it } from 'vitest';
import { prForeignEntityDataFromSoup } from '../data/queries';

const pr: GithubPullRequestEntity = {
  id: 'pr-id',
  name: 'Update',
  ownerId: 'viewer',
  type: 'foreign',
  foreignId: 'owner/repo/pull/7',
  foreignSource: 'github_pull_request',
  storedForId: 'team',
  storedForAuthEntity: 'team',
  metadata: {
    owner: 'owner',
    repo: 'repo',
    number: 7,
    name: 'Update',
    url: 'https://github.com/owner/repo/pull/7',
    comments: [],
    checks: [],
    labels: [],
    status: 'open',
    githubCreatedAt: '2026-11-01T12:00:00Z',
    authorGithubUserId: '1',
    headBranch: 'feature',
    baseBranch: 'main',
    defaultBranch: 'main',
    additions: 12,
    deletions: 3,
    assignees: [{ githubUserId: '1', login: 'reviewer' }],
    requestedReviewers: [
      { githubUserId: '1', login: 'Zed' },
      { githubUserId: '2', login: 'Alice' },
      { githubUserId: '3', login: 'Bob' },
      { githubUserId: '9', login: 'Stale' },
    ],
    requestedReviewerGithubUserIds: ['1', '2', '3', '4'],
    reviews: [
      {
        reviewerGithubUserId: '1',
        state: 'approved',
        submittedAt: '2026-11-03T00:00:00Z',
      },
      {
        reviewerGithubUserId: '5',
        reviewerLogin: 'Bea',
        state: 'changes_requested',
      },
      {
        reviewerGithubUserId: '6',
        reviewerLogin: 'Ann',
        state: 'changes_requested',
      },
      { reviewerGithubUserId: '7', reviewerLogin: 'Cara', state: 'commented' },
      { reviewerGithubUserId: '8', reviewerLogin: 'Dan', state: 'dismissed' },
      { reviewerGithubUserId: '2', reviewerLogin: null, state: 'approved' },
    ],
  },
};

describe('Soup PR detail mapping', () => {
  it('reconciles requested reviewers with submitted reviews and discards stale requests', () => {
    const result = prForeignEntityDataFromSoup(pr);
    expect(result.requestedReviewers).toEqual([
      { githubUserId: '1', login: 'Zed' },
      { githubUserId: '2', login: 'Alice' },
      { githubUserId: '3', login: 'Bob' },
      { githubUserId: '4', login: undefined },
    ]);
    expect(result.reviewers?.map(({ githubUserId }) => githubUserId)).toEqual([
      '6',
      '5',
      '2',
      '1',
      '7',
      '4',
      '3',
      '8',
    ]);
    expect(
      result.reviewers?.find(({ githubUserId }) => githubUserId === '1')
    ).toEqual({
      githubUserId: '1',
      login: 'Zed',
      state: 'approved',
      submittedAt: '2026-11-03T00:00:00Z',
    });
    expect(result.baseIsDefault).toBe(true);
  });

  it('keeps omitted reviewer and branch collections unknown instead of asserting empty state', () => {
    const result = prForeignEntityDataFromSoup({
      ...pr,
      metadata: {
        ...pr.metadata,
        reviews: undefined,
        requestedReviewerGithubUserIds: undefined,
        defaultBranch: undefined,
      },
    });
    expect(result.reviewers).toBeUndefined();
    expect(result.requestedReviewers).toBeUndefined();
    expect(result.pullRequest.reviews).toBeUndefined();
    expect(result.baseIsDefault).toBeUndefined();
  });
});
