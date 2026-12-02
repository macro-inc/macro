import { usePending } from '@app/observability/flow';
import type {
  GithubPullRequestEntity,
  UnknownForeignEntity,
} from '@entity/types/entity';
import type {
  SoupItemsData,
  SoupItemsInput,
  SoupItemsQuery,
} from '@queries/soup/items';
import { storageServiceClient } from '@service-storage/client';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { usePrDetail } from '../data/pr-detail';
import { usePrForeignEntityQuery } from '../data/queries';

const mocks = vi.hoisted(() => ({
  soupQuery: undefined as SoupItemsQuery | undefined,
  soupInput: undefined as (() => SoupItemsInput | undefined) | undefined,
}));

vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: (input: () => SoupItemsInput | undefined) => {
    mocks.soupInput = input;
    return mocks.soupQuery;
  },
}));
vi.mock('@app/observability/flow', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/observability/flow')>()),
  usePending: vi.fn(),
}));
vi.mock('../data/prDiscussionSource', () => ({
  createPrDiscussionSource: () => ({}),
}));
vi.mock('@app/components/view-shell', () => ({ ViewShell: {} }));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: vi.fn(),
}));
vi.mock('@components/app/side-panel', () => ({ SidePanel: {} }));
vi.mock('@components/app/split-panel', () => ({ SplitPanel: {} }));
vi.mock(
  '@core/component/LexicalMarkdown/component/core/StaticMarkdown',
  () => ({ StaticMarkdown: () => null, StaticMarkdownContext: {} })
);
vi.mock('@entity/components/GithubLabelPill', () => ({
  GithubLabelPills: () => null,
}));
vi.mock('@notifications', () => ({ NotificationReadMarker: () => null }));
vi.mock('@service-storage/client', () => ({
  storageServiceClient: { getGithubPullRequest: vi.fn() },
}));
vi.mock('../data/mergeability', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../data/mergeability')>()),
  usePrMergeabilityQuery: () => ({ isPending: true, isLoading: false }),
}));
vi.mock('@app/features/changes/changes', () => ({
  ChangesSplit: () => null,
  ChangesToggle: () => null,
}));
vi.mock('../component/PrChanges', () => ({ PrChangesProvider: () => null }));
vi.mock('../component/PrTimeline', () => ({ PrTimeline: () => null }));
vi.mock('../component/sidepanel/PrSidePanelSections', () => ({
  PrSidePanelSections: () => null,
}));
vi.mock('../hooks/usePrShare', () => ({
  usePrShare: () => ({
    openShare: () => undefined,
    ShareModal: () => null,
    isOpen: () => false,
  }),
}));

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

function fakeSoupSource() {
  const [state, setState] = createSignal<{
    data: SoupItemsData | undefined;
    error: Error | null;
    isPending: boolean;
    isLoading: boolean;
  }>({ data: undefined, error: null, isPending: true, isLoading: true });
  const refetch = vi.fn(async () => {});
  mocks.soupQuery = {
    get data() {
      return state().data;
    },
    get error() {
      return state().error;
    },
    get isPending() {
      return state().isPending;
    },
    get isLoading() {
      return state().isLoading;
    },
    isFetching: false,
    isPlaceholderData: false,
    isFetchingNextPage: false,
    isFetchNextPageError: false,
    isEnabled: true,
    hasNextPage: false,
    hasPageData: false,
    fetchNextPage: async () => {},
    refetch,
    resetToInitialPage: () => {},
    refresh: async () => {},
  } satisfies SoupItemsQuery;
  return { setState, refetch };
}

beforeEach(() => {
  vi.mocked(storageServiceClient.getGithubPullRequest).mockClear();
});

describe('PR detail Soup reader', () => {
  it('projects metadata, branches, and reviewers from the shared source', () => {
    createRoot((dispose) => {
      const { setState } = fakeSoupSource();
      setState({
        data: { entities: [pr], groups: undefined },
        error: null,
        isPending: false,
        isLoading: false,
      });
      const query = usePrForeignEntityQuery(() => 'pr-id');
      expect(query.status).toBe('success');
      expect(query.data?.prRef).toEqual({
        owner: 'owner',
        repo: 'repo',
        number: 7,
      });
      expect(query.data?.githubCreatedAt).toBe('2026-11-01T12:00:00Z');
      expect(query.data?.headBranch).toBe('feature');
      expect(query.data?.baseIsDefault).toBe(true);
      expect(query.data?.assignees).toEqual([
        { githubUserId: '1', login: 'reviewer' },
      ]);
      expect(query.data?.requestedReviewers).toEqual([
        { githubUserId: '1', login: 'Zed' },
        { githubUserId: '2', login: 'Alice' },
        { githubUserId: '3', login: 'Bob' },
        { githubUserId: '4', login: undefined },
      ]);
      expect(
        query.data?.reviewers?.map(({ githubUserId }) => githubUserId)
      ).toEqual(['6', '5', '2', '1', '7', '4', '3', '8']);
      expect(
        query.data?.reviewers?.find(({ githubUserId }) => githubUserId === '1')
      ).toEqual({
        githubUserId: '1',
        login: 'Zed',
        state: 'approved',
        submittedAt: '2026-11-03T00:00:00Z',
      });
      expect(query.data?.pullRequest).toMatchObject({
        foreignEntityId: 'pr-id',
        name: 'Update',
        status: 'open',
        displayName: 'owner/repo#7',
        additions: 12,
        deletions: 3,
      });
      expect(query.data?.linkedMacroUsers).toBeUndefined();
      expect(storageServiceClient.getGithubPullRequest).not.toHaveBeenCalled();
      dispose();
    });
  });

  it('ignores unrelated and unknown foreign collections, and missing PRs', () => {
    createRoot((dispose) => {
      const { setState } = fakeSoupSource();
      const unknown: UnknownForeignEntity = {
        ...pr,
        foreignSource: 'unknown',
        rawForeignSource: 'other',
        metadata: {},
      };
      setState({
        data: {
          entities: [unknown, { ...pr, id: 'other' }],
          groups: undefined,
        },
        error: null,
        isPending: false,
        isLoading: false,
      });
      const query = usePrForeignEntityQuery(() => 'pr-id');
      expect(query.status).toBe('error');
      expect(query.data).toBeUndefined();
      setState({
        data: { entities: [], groups: undefined },
        error: null,
        isPending: false,
        isLoading: false,
      });
      expect(query.data).toBeUndefined();
      expect(query.status).toBe('error');
      dispose();
    });
  });

  it('keeps missing reviewer collections unknown', () => {
    createRoot((dispose) => {
      const { setState } = fakeSoupSource();
      setState({
        data: {
          entities: [
            {
              ...pr,
              metadata: {
                ...pr.metadata,
                reviews: undefined,
                requestedReviewerGithubUserIds: undefined,
              },
            },
          ],
          groups: undefined,
        },
        error: null,
        isPending: false,
        isLoading: false,
      });
      const query = usePrForeignEntityQuery(() => 'pr-id');
      expect(query.data?.reviewers).toBeUndefined();
      expect(query.data?.requestedReviewers).toBeUndefined();
      expect(query.data?.pullRequest.reviews).toBeUndefined();
      dispose();
    });
  });

  it('exposes pending, error, and success without stale data', () => {
    createRoot((dispose) => {
      const { setState } = fakeSoupSource();
      const query = usePrForeignEntityQuery(() => 'pr-id');
      expect(query.status).toBe('pending');
      expect(query.isLoading).toBe(true);
      expect(query.data).toBeUndefined();
      setState({
        data: undefined,
        error: new Error('offline'),
        isPending: false,
        isLoading: false,
      });
      expect(query.status).toBe('error');
      setState({
        data: { entities: [pr], groups: undefined },
        error: null,
        isPending: false,
        isLoading: false,
      });
      expect(query.status).toBe('success');
      expect(query.data?.id).toBe('pr-id');
      expect(query.refetch).toBeDefined();
      dispose();
    });
  });

  it('follows reactive IDs and source updates without fetching the stored PR', () => {
    createRoot((dispose) => {
      const { setState } = fakeSoupSource();
      const [id, setId] = createSignal('pr-id');
      setState({
        data: {
          entities: [
            pr,
            {
              ...pr,
              id: 'second',
              metadata: { ...pr.metadata, name: 'Second', baseBranch: 'dev' },
            },
          ],
          groups: undefined,
        },
        error: null,
        isPending: false,
        isLoading: false,
      });
      const query = usePrForeignEntityQuery(id);
      expect(mocks.soupInput?.()?.limit).toBe(1);
      expect(mocks.soupInput?.()?.filters?.foreignEntityFilter).toEqual({
        literal: { id: 'pr-id' },
      });
      expect(query.data?.pullRequest.name).toBe('Update');
      setId('second');
      expect(mocks.soupInput?.()?.filters?.foreignEntityFilter).toEqual({
        literal: { id: 'second' },
      });
      expect(query.data?.pullRequest.name).toBe('Second');
      expect(query.data?.baseIsDefault).toBe(false);
      setState({
        data: {
          entities: [
            {
              ...pr,
              id: 'second',
              metadata: { ...pr.metadata, name: 'Live update' },
            },
          ],
          groups: undefined,
        },
        error: null,
        isPending: false,
        isLoading: false,
      });
      expect(query.data?.pullRequest.name).toBe('Live update');
      expect(storageServiceClient.getGithubPullRequest).not.toHaveBeenCalled();
      dispose();
    });
  });

  it('holds the Soup detail phase while no live mergeability reference exists', () => {
    vi.mocked(usePending).mockClear();
    createRoot((dispose) => {
      fakeSoupSource();
      const detail = usePrDetail(() => 'pr-id');
      const phase = vi
        .mocked(usePending)
        .mock.calls.find(([name]) => name === 'pr.detail');
      expect(phase?.[1]()).toBe(true);
      expect(
        vi
          .mocked(usePending)
          .mock.calls.some(([name]) => name === 'pr.mergeability')
      ).toBe(false);
      expect(detail.data()).toBeUndefined();
      dispose();
    });
  });
});
