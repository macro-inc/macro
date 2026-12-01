import type { GithubPullRequestWithDetails } from '@queries/storage/github-pull-requests';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import type { ParentProps } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { GithubSidePanelSection } from './GithubSidePanelSection';

const mocks = vi.hoisted(() => ({
  openWithSplit: vi.fn(),
  openExternalUrl: vi.fn(),
  pullRequests: [] as GithubPullRequestWithDetails[],
}));

vi.mock('@queries/storage/github-pull-requests', () => ({
  useDocumentGithubPullRequestsQuery: () => ({
    isPending: false,
    isError: false,
    data: { pullRequests: mocks.pullRequests },
  }),
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit: mocks.openWithSplit }),
}));
vi.mock('@core/util/url', () => ({
  openExternalUrl: mocks.openExternalUrl,
}));
vi.mock('@components/app/side-panel', () => ({
  GithubPullRequestDetailsRows: () => null,
  SidePanel: {
    Section: (props: ParentProps) => <section>{props.children}</section>,
    CountTitle: () => null,
    Grid: (props: ParentProps) => <div>{props.children}</div>,
  },
}));

const pullRequest: GithubPullRequestWithDetails = {
  additions: 12,
  deletions: 3,
  displayName: 'example-org/example#42',
  githubKey: 'example-org/example/pull/42',
  name: 'fix(tasks): keep the draft',
  number: 42,
  owner: 'example-org',
  repo: 'example',
  status: 'open',
  url: 'https://github.com/example-org/example/pull/42',
};

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

it('opens a synced pull request beside the task, as the header pill does', () => {
  mocks.pullRequests = [{ ...pullRequest, foreignEntityId: 'pr-entity' }];
  render(() => <GithubSidePanelSection documentId="task-1" isTask />);

  const title = screen.getByRole('button', {
    name: 'fix(tasks): keep the draft',
  });
  expect(fireEvent.mouseDown(title)).toBe(false);
  fireEvent.click(title);
  fireEvent.click(title, { shiftKey: true });

  expect(mocks.openWithSplit).toHaveBeenCalledTimes(2);
  expect(mocks.openWithSplit).toHaveBeenNthCalledWith(
    1,
    { type: 'pr', id: 'pr-entity' },
    { preferNewSplit: true }
  );
  expect(mocks.openWithSplit).toHaveBeenNthCalledWith(
    2,
    { type: 'pr', id: 'pr-entity' },
    { preferNewSplit: true }
  );
  expect(mocks.openExternalUrl).not.toHaveBeenCalled();
});

it('opens a pull request Macro has not synced on GitHub', () => {
  mocks.pullRequests = [pullRequest];
  render(() => <GithubSidePanelSection documentId="task-1" isTask />);

  fireEvent.click(
    screen.getByRole('button', { name: 'fix(tasks): keep the draft' })
  );

  expect(mocks.openExternalUrl).toHaveBeenCalledWith(pullRequest.url);
  expect(mocks.openWithSplit).not.toHaveBeenCalled();
});
