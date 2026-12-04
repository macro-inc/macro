import type { GithubPullRequestEntity } from '@entity/types/entity';
import { currentQueryAccount } from '@queries/auth/account-scope';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import {
  claimAcceptedMergeResult,
  rememberMergeOperation,
  updateAcceptedMerge,
} from '@queries/storage/pr-merge-progress';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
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
    stack: {
      id: 'stack-1',
      source: 'provider_native',
      position: 1,
      items: [
        {
          providerId: 'PR_7',
          macroPrId: 'pr-id',
          number: 7,
          title: 'Update',
          status: 'open',
          url: 'https://github.com/owner/repo/pull/7',
        },
      ],
    },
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
    expect(result.stack).toEqual(pr.metadata.stack);
  });

  it('keeps omitted reviewer and branch collections unknown instead of asserting empty state', () => {
    const result = prForeignEntityDataFromSoup({
      ...pr,
      metadata: {
        ...pr.metadata,
        reviews: undefined,
        requestedReviewerGithubUserIds: undefined,
        defaultBranch: undefined,
        stack: undefined,
      },
    });
    expect(result.reviewers).toBeUndefined();
    expect(result.requestedReviewers).toBeUndefined();
    expect(result.pullRequest.reviews).toBeUndefined();
    expect(result.baseIsDefault).toBeUndefined();
    expect(result.stack).toBeUndefined();
  });
});

describe('accepted native merge ownership', () => {
  const target = { owner: 'owner', repo: 'repo', number: 12 };
  const pending = {
    status: 'pending' as const,
    uuid: '00000000-0000-0000-0000-000000000005',
    mergeMethod: 'squash',
    mergeAction: 'direct_merge',
    expectedHeadSha: 'head',
    message: 'Accepted',
  };
  beforeEach(() => {
    queryClient.clear();
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: 'viewer',
      authenticated: true,
    });
  });
  afterEach(() => queryClient.clear());

  it('retains an unobserved handle and rejects progress from a replaced UUID', () => {
    const account = currentQueryAccount();
    rememberMergeOperation(target, pending, 'direct', account);
    const replacement = {
      ...pending,
      uuid: '00000000-0000-0000-0000-000000000006',
    };
    rememberMergeOperation(target, replacement, 'direct', account);
    expect(
      updateAcceptedMerge(
        { ...target, uuid: pending.uuid },
        { status: 'merged', sha: 'commit', message: 'Merged' },
        account
      )
    ).toBeUndefined();
    const stored = queryClient
      .getQueryCache()
      .find({ queryKey: ['pr-accepted-merge'], exact: false });
    expect(stored?.options.gcTime).toBe(24 * 60 * 60 * 1000);
    expect(stored?.state.data).toMatchObject({
      uuid: replacement.uuid,
      response: replacement,
    });
    updateAcceptedMerge(
      { ...target, uuid: replacement.uuid },
      { status: 'merged', sha: 'commit', message: 'Merged' },
      account
    );
    expect(
      claimAcceptedMergeResult(target, replacement.uuid)?.response.status
    ).toBe('merged');
    expect(claimAcceptedMergeResult(target, replacement.uuid)).toBeUndefined();
  });

  it('rejects late acceptance and progress after the account changes', () => {
    const account = currentQueryAccount();
    rememberMergeOperation(target, pending, 'queue', account);
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: 'replacement',
      authenticated: true,
    });
    rememberMergeOperation(
      target,
      { ...pending, uuid: 'late' },
      'direct',
      account
    );
    expect(
      updateAcceptedMerge(
        { ...target, uuid: pending.uuid },
        { status: 'merged', sha: 'commit', message: 'Merged' },
        account
      )
    ).toBeUndefined();
    expect(
      queryClient.getQueriesData({ queryKey: ['pr-accepted-merge'] })
    ).toHaveLength(1);
    expect(
      queryClient.getQueriesData({ queryKey: ['pr-accepted-merge'] })[0]?.[1]
    ).toMatchObject({ uuid: pending.uuid, response: pending });
  });
});
