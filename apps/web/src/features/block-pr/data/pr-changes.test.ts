import { parsePatch } from '@app/components/diff-view/model/patch';
import { ChangesProvider, useChanges } from '@app/features/changes/changes';
import { changesState } from '@app/features/changes/core/changeset';
import { mockChangeset } from '@app/features/changes/tests/mock-context';
import { fireAndForget } from '@core/util/fireAndForget';
import { getAllowedHttpUrl } from '@core/util/url';
import { fireEvent, within } from '@solidjs/testing-library';
import { Tabs } from '@ui';
import { createComponent, createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { PrPageProvider } from '../context/pr-page-context';
import { prDiffFileUrl, prDiffTooLarge } from '../primitives/pr-diff-state';
import { prPageTimeline } from '../primitives/pr-page-timeline';
import { PrChangesView } from '../views/shared/pr-changes';
import { PrChangesSkeleton } from '../views/shared/pr-changes-skeleton';
import { PrCheckRunRow } from '../views/shared/pr-check-run-row';
import { PrDiffUnavailable } from '../views/shared/pr-diff-unavailable';
import { PrPhoneReviewIslandContent } from '../views/shared/pr-file-navigation';
import { PrGithubLinkPill } from '../views/shared/pr-header';
import {
  createPrMobilePager,
  type PrMobilePager,
  PrPagePager,
  type PrPageTab,
  type PrTabSelectionSource,
} from '../views/shared/pr-page-pager';
import { decodePrChanges } from './pr-changes';
import {
  createSamplePrPage,
  prSampleScenario,
  samplePrPage,
} from './pr-page-samples';

describe('decodePrChanges', () => {
  it('shows the changeset GitHub provided', () => {
    const decoded = decodePrChanges({
      changeset: {
        id: 'cs',
        source: 'github_pull_request',
        repository: 'https://github.com/o/r',
        base: { name: 'main', sha: 'aaa' },
        head: { name: 'work', sha: 'bbb' },
        files: [
          {
            path: 'a.ts',
            previousPath: null,
            kind: 'modified',
            additions: 1,
            deletions: 2,
            binary: false,
            patchOmitted: false,
          },
        ],
        additions: 1,
        deletions: 2,
        patchBytes: 10,
        truncated: false,
        capturedAt: 't1',
      },
    });
    expect(changesState(decoded).kind).toBe('ready');
    expect(decoded.changeset?.head).toEqual({ name: 'work', sha: 'bbb' });
  });

  it('shows why there are no changes', () => {
    const decoded = decodePrChanges(
      { error: 'This pull request is too large to load here.' },
      't0'
    );
    expect(changesState(decoded)).toEqual({
      kind: 'not_ready',
      message: 'This pull request is too large to load here.',
    });
  });
});

describe('phone Changes accessory', () => {
  beforeEach(() => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
  });
  afterEach(() => vi.unstubAllGlobals());

  it('moves collapse and refresh into one accessible More menu without a toolbar', async () => {
    const sample = createSamplePrPage();
    const refresh = vi.fn(async () => {
      throw new Error('Refresh failed');
    });
    const source = { ...sample.changesSource, refresh };
    const container = document.createElement('div');
    document.body.append(container);
    let changes!: ReturnType<typeof useChanges>;
    const dispose = render(
      () =>
        createComponent(PrPageProvider, {
          value: { ...sample, changesSource: source },
          get children() {
            return createComponent(ChangesProvider, {
              context: {
                source,
                host: {
                  scopeKey: () => undefined,
                  pullRequestUrl: () => undefined,
                  copyText: async () => true,
                  openExternal: () => {},
                  notify: () => {},
                },
              },
              get children() {
                changes = useChanges();
                changes.layout.open();
                return [
                  createComponent(PrChangesView, {
                    showControls: false,
                    showTree: false,
                    showDiffStyle: false,
                  }),
                  createComponent(PrPhoneReviewIslandContent, {
                    onFiles: () => {},
                    onReview: () => {},
                  }),
                ];
              },
            });
          },
        }),
      container
    );
    try {
      expect(changes.model.files().length).toBeGreaterThan(0);
      expect(changes.model.patch()).toBeDefined();
      const header = await vi.waitFor(() => {
        const element = container.querySelector('[data-path] header');
        expect(element).toBeTruthy();
        return element;
      });
      expect(header?.getAttribute('style')).toContain(
        'top: var(--pr-tabs-offset, var(--pr-tabs-height, 0px))'
      );
      expect(
        container.querySelector('[data-path]')?.getAttribute('style')
      ).toContain(
        'scroll-margin-top: calc(var(--pr-tabs-offset, var(--pr-tabs-height, 0px)) + 0.75rem)'
      );
      const menu = within(container).getByRole('button', {
        name: 'Diff controls',
      });
      fireEvent.keyDown(menu, { key: 'Enter' });
      const collapse = within(document.body).getByRole('menuitem', {
        name: 'Collapse all files',
      });
      collapse.focus();
      fireEvent.keyDown(collapse, { key: 'Enter' });
      expect(changes.review.anyExpanded()).toBe(false);
      fireEvent.keyDown(menu, { key: 'Enter' });
      const expand = within(document.body).getByRole('menuitem', {
        name: 'Expand all files',
      });
      expand.focus();
      fireEvent.keyDown(expand, { key: 'Enter' });
      expect(changes.review.anyExpanded()).toBe(true);
      fireEvent.keyDown(menu, { key: 'Enter' });
      const refreshItem = within(document.body).getByRole('menuitem', {
        name: 'Refresh changes',
      });
      refreshItem.focus();
      fireEvent.keyDown(refreshItem, { key: 'Enter' });
      expect(refresh).toHaveBeenCalledTimes(1);
      await vi.waitFor(() => {
        expect(within(container).getByRole('status').textContent).toContain(
          'could not be refreshed'
        );
      });
    } finally {
      dispose();
      container.remove();
    }
  });

  it('retains the wide-touch toolbar and its 48px file-header inset', async () => {
    const sample = createSamplePrPage();
    const container = document.createElement('div');
    document.body.append(container);
    const dispose = render(
      () =>
        createComponent(PrPageProvider, {
          value: sample,
          get children() {
            return createComponent(ChangesProvider, {
              context: {
                source: sample.changesSource,
                host: {
                  scopeKey: () => undefined,
                  pullRequestUrl: () => undefined,
                  copyText: async () => true,
                  openExternal: () => {},
                  notify: () => {},
                },
              },
              get children() {
                useChanges().layout.open();
                return createComponent(PrChangesView, { showControls: true });
              },
            });
          },
        }),
      container
    );
    try {
      expect(
        within(container)
          .getByRole('button', { name: 'Refresh changes' })
          .closest('.sticky')
      ).toBeTruthy();
      await vi.waitFor(() =>
        expect(container.querySelector('[data-path]')).toBeTruthy()
      );
      expect(
        container.querySelector('[data-path] header')?.getAttribute('style')
      ).toContain(
        'calc(var(--pr-tabs-offset, var(--pr-tabs-height, 0px)) + 3rem)'
      );
    } finally {
      dispose();
      container.remove();
    }
  });
});

describe('PR diff thread placement', () => {
  it('renders a missing-row thread once in the file footer while retaining inline threads', async () => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    const sample = createSamplePrPage();
    const page = sample.page();
    if (!page) throw new Error('Missing sample page');
    const missing = {
      ...page.comments.find((comment) => comment.source === 'review_comment'),
      id: 987654,
      source: 'review_comment' as const,
      path: 'src/example.ts',
      diffSide: 'additions' as const,
      line: 1000,
      body: 'Missing endpoint row',
      createdAt: '2026-01-02T00:00:00Z',
    };
    const comments = [...page.comments, missing];
    const container = document.createElement('div');
    document.body.append(container);
    const dispose = render(
      () =>
        createComponent(PrPageProvider, {
          value: {
            ...sample,
            page: () => ({
              ...page,
              comments,
              timeline: prPageTimeline(comments),
            }),
          },
          get children() {
            return createComponent(ChangesProvider, {
              context: {
                source: sample.changesSource,
                host: {
                  scopeKey: () => undefined,
                  pullRequestUrl: () => undefined,
                  copyText: async () => true,
                  openExternal: () => {},
                  notify: () => {},
                },
              },
              get children() {
                useChanges().layout.open();
                return createComponent(PrChangesView, { showTree: false });
              },
            });
          },
        }),
      container
    );
    try {
      await vi.waitFor(() =>
        expect(
          container.querySelector('[data-path="src/example.ts"]')
        ).toBeTruthy()
      );
      expect(
        container.textContent?.split('Missing endpoint row').length - 1
      ).toBe(1);
      expect(
        container.querySelector('[data-path="src/example.ts"]')?.textContent
      ).toContain('Missing endpoint row');
    } finally {
      dispose();
      container.remove();
      vi.unstubAllGlobals();
    }
  });
});
describe('saved PR destinations and check clock', () => {
  it('keeps only absolute HTTP(S) saved links and the generated PR fallback', () => {
    expect(getAllowedHttpUrl('https://example.com/check')).toBe(
      'https://example.com/check'
    );
    expect(getAllowedHttpUrl('http://example.com/check')).toBe(
      'http://example.com/check'
    );
    for (const unsafe of [
      'javascript:alert(1)',
      'data:text/html,hi',
      '/relative',
      'mailto:one@example.com',
    ]) {
      expect(getAllowedHttpUrl(unsafe)).toBeUndefined();
    }
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    const page = createSamplePrPage().page();
    if (!page) throw new Error('Missing sample page');
    const container = document.createElement('div');
    const dispose = render(
      () =>
        createComponent(PrGithubLinkPill, {
          page: {
            ...page,
            pullRequest: { ...page.pullRequest, url: 'javascript:alert(1)' },
          },
          row: () => container,
        }),
      container
    );
    try {
      expect(container.querySelector('a')?.getAttribute('href')).toBe(
        `https://github.com/${page.prRef.owner}/${page.prRef.repo}/pull/${page.prRef.number}`
      );
    } finally {
      dispose();
      vi.unstubAllGlobals();
    }
  });

  it('hides invalid diff links and leaves unsafe check rows noninteractive', () => {
    const container = document.createElement('div');
    const dispose = render(
      () => [
        createComponent(PrDiffUnavailable, {
          reason: 'Unavailable',
          url: 'data:text/html,hi',
        }),
        createComponent(PrCheckRunRow, {
          check: {
            id: 1,
            name: 'build',
            status: 'completed',
            url: 'javascript:alert(1)',
          },
          density: 'merge',
        }),
      ],
      container
    );
    try {
      expect(container.querySelector('a')).toBeNull();
      expect(
        container.querySelector('[tabindex]')?.getAttribute('tabindex')
      ).toBe('-1');
    } finally {
      dispose();
    }
  });

  it('ticks only while a check runs and clears its clock when it completes', () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-01-01T00:00:10Z'));
    const [check, setCheck] = createSignal({
      id: 1,
      name: 'build',
      status: 'in_progress',
      startedAt: '2026-01-01T00:00:00Z',
      completedAt: undefined as string | undefined,
    });
    const container = document.createElement('div');
    const dispose = render(
      () =>
        createComponent(PrCheckRunRow, {
          get check() {
            return check();
          },
          density: 'merge',
        }),
      container
    );
    try {
      expect(container.textContent).toContain('10s');
      vi.advanceTimersByTime(1000);
      expect(container.textContent).toContain('11s');
      setCheck({
        ...check(),
        status: 'completed',
        completedAt: '2026-01-01T00:00:05Z',
      });
      expect(container.textContent).toContain('5s');
      expect(vi.getTimerCount()).toBe(0);
      vi.advanceTimersByTime(1000);
      expect(container.textContent).toContain('5s');
    } finally {
      dispose();
      vi.useRealTimers();
    }
  });
});
describe('PR size-budget omissions', () => {
  it('uses explicit omission metadata rather than byte size, a missing patch, or binary content', () => {
    const capture = mockChangeset();
    expect(prDiffTooLarge(undefined)).toBe(false);
    expect(
      prDiffTooLarge({ ...capture, patchBytes: Number.MAX_SAFE_INTEGER })
    ).toBe(false);
    expect(prDiffTooLarge({ ...capture, patchBytes: 0, truncated: true })).toBe(
      false
    );
    const omitted = capture.files.map((file) => ({
      ...file,
      patchOmitted: true,
    }));
    expect(prDiffTooLarge({ ...capture, files: omitted })).toBe(false);
    expect(
      prDiffTooLarge({ ...capture, truncated: true, files: omitted })
    ).toBe(true);
    expect(
      prDiffTooLarge({
        ...capture,
        truncated: true,
        files: [omitted[0], capture.files[1]],
      })
    ).toBe(false);
    expect(
      prDiffTooLarge({
        ...capture,
        truncated: true,
        files: [{ ...omitted[0], binary: true }],
      })
    ).toBe(false);
    expect(
      prDiffTooLarge({
        ...capture,
        truncated: true,
        files: [omitted[0], { ...omitted[1], binary: true }],
      })
    ).toBe(false);
    expect(prDiffTooLarge({ ...capture, truncated: true, files: [] })).toBe(
      true
    );
  });

  it('keeps retry and loading before displaying a known whole-capture omission', () => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    const source = createSamplePrPage();
    const sample = source.changesSource.summary();
    if (!sample?.changeset) throw new Error('Missing sample capture');
    const capture = sample.changeset;
    const [status, setStatus] = createSignal<'error' | 'pending' | 'success'>(
      'error'
    );
    const retry = vi.fn(() => {
      setStatus('pending');
    });
    const changesSource = {
      ...source.changesSource,
      summary: () => ({
        ...sample,
        changeset: {
          ...capture,
          truncated: true,
          files: capture.files.map((file) => ({ ...file, patchOmitted: true })),
        },
      }),
      patch: () => ({
        text: () => (status() === 'success' ? '' : undefined),
        status,
        retry,
      }),
    };
    const container = document.createElement('div');
    document.body.append(container);
    const dispose = render(
      () =>
        createComponent(PrPageProvider, {
          value: { ...source, changesSource },
          get children() {
            return createComponent(ChangesProvider, {
              context: {
                source: changesSource,
                host: {
                  scopeKey: () => undefined,
                  pullRequestUrl: () => undefined,
                  copyText: async () => true,
                  openExternal: () => {},
                  notify: () => {},
                },
              },
              get children() {
                useChanges().layout.open();
                return createComponent(PrChangesView, {});
              },
            });
          },
        }),
      container
    );
    try {
      const retryButton = within(container).getByRole('button', {
        name: 'Retry',
      });
      retryButton.click();
      expect(retry).toHaveBeenCalledTimes(1);
      expect(within(container).getByRole('status')).toBeTruthy();
      expect(
        within(container).queryByText('Diff too large to show')
      ).toBeNull();
      setStatus('success');
      expect(
        within(container).getByText('Diff too large to show')
      ).toBeTruthy();
      expect(
        within(container).queryByRole('button', { name: 'Retry' })
      ).toBeNull();
    } finally {
      dispose();
      container.remove();
      vi.unstubAllGlobals();
    }
  });

  it('opens the captured head or deleted-file base and preserves encoded paths', () => {
    const capture = mockChangeset({
      repository: 'https://github.com/example-org/example-repo',
      head: { sha: 'head123' },
      base: { sha: 'base123' },
    });
    const file = { ...capture.files[0], path: 'src/new name#.ts' };
    expect(prDiffFileUrl(capture, file)).toBe(
      'https://github.com/example-org/example-repo/blob/head123/src/new%20name%23.ts'
    );
    expect(prDiffFileUrl(capture, { ...file, kind: 'deleted' })).toBe(
      'https://github.com/example-org/example-repo/blob/base123/src/new%20name%23.ts'
    );
    const url = 'https://github.com/example-org/example-repo/pull/1';
    expect(prDiffFileUrl(undefined, file, url)).toBe(url);
    expect(prDiffFileUrl({ ...capture, head: {} }, file, url)).toBe(url);
    expect(
      prDiffFileUrl({ ...capture, repository: undefined }, file)
    ).toBeUndefined();
  });
});

describe('PR page samples', () => {
  it('provides lifecycle, review, checks and file progress fixtures without a network source', () => {
    expect(samplePrPage('draft').pullRequest.draft).toBe(true);
    expect(samplePrPage('merged').pullRequest.status).toBe('merged');
    expect(samplePrPage('closed').pullRequest.status).toBe('closed');
    expect(samplePrPage('changes-requested').reviewers?.[0].state).toBe(
      'changes_requested'
    );
    expect(samplePrPage('failing-checks').checks.failed).toBe(1);
    expect(samplePrPage('author-merge').viewerIsAuthor).toBe(true);
    expect(samplePrPage('reviewer-merge').viewerIsAuthor).toBe(false);
    expect(samplePrPage('review-draft').pendingComments.length).toBe(1);
    expect(samplePrPage('file-progress').viewedFiles).toEqual([
      'src/example.ts',
      'src/config.ts',
      'src/components/panel.ts',
    ]);
    expect(
      samplePrPage('open').changes.summary()?.changeset?.files.length
    ).toBe(12);
    expect(prSampleScenario('?pr-scenario=file-progress')).toBe(
      'file-progress'
    );
    expect(prSampleScenario('?pr-scenario=unknown')).toBe('open');
  });

  it('keeps sample writes local and updates review and viewed state', async () => {
    const sample = createSamplePrPage('open');
    await sample.actions.markViewed.run?.('src/example.ts', true);
    await sample.actions.addToReview.run?.({
      id: 2,
      source: 'review_comment',
      body: 'Note',
    });
    expect(sample.page()?.viewedFiles).toEqual(['src/example.ts']);
    expect(sample.page()?.pendingComments).toHaveLength(1);
    await sample.actions.submitReview.run?.('approved', 'Looks good');
    expect(sample.page()?.pendingComments).toHaveLength(0);
    expect(sample.page()?.reviewers?.[0].state).toBe('approved');
    await sample.actions.changeState.run?.('merge');
    expect(sample.page()?.pullRequest.status).toBe('merged');
  });

  it('retains submitted pending comments with their review state', async () => {
    const sample = createSamplePrPage('open');
    await sample.actions.addToReview.run?.({
      id: 10,
      source: 'review_comment',
      path: 'src/example.ts',
      body: 'Keep this file comment',
    });
    await sample.actions.submitReview.run?.(
      'changes_requested',
      'Please update the example.'
    );
    expect(sample.page()?.pendingComments).toEqual([]);
    expect(
      sample.page()?.comments.find((comment) => comment.id === 10)
    ).toMatchObject({
      path: 'src/example.ts',
      body: 'Keep this file comment',
      reviewState: 'changes_requested',
    });
    const review = sample
      .page()
      ?.comments.find((comment) => comment.source === 'review');
    expect(review?.reviewState).toBe('changes_requested');
    expect(
      sample.page()?.comments.find((comment) => comment.id === 10)
        ?.pullRequestReviewId
    ).toBe(review?.id);
  });

  it('allocates unique local comment ids even when the clock does not advance', async () => {
    const clock = vi.spyOn(Date, 'now').mockReturnValue(1);
    try {
      const sample = createSamplePrPage();
      await sample.actions.comment.run?.('First comment');
      await sample.actions.comment.run?.('Second comment');
      const comments = sample.page()?.comments ?? [];
      expect(new Set(comments.map((comment) => comment.id)).size).toBe(
        comments.length
      );
      expect(
        comments.filter((comment) => comment.source === 'issue_comment')
      ).toHaveLength(3);
    } finally {
      clock.mockRestore();
    }
  });

  it('keeps replies anchored and removes the complete resolved thread', async () => {
    const sample = createSamplePrPage();
    await sample.actions.reply.run?.(1, 'A reply');
    const reply = sample.page()?.comments.at(-1);
    expect(reply).toMatchObject({
      source: 'review_comment',
      inReplyToId: 1,
      path: 'src/example.ts',
      line: 2,
    });
    await sample.actions.resolveThread.run?.(1);
    expect(
      sample
        .page()
        ?.comments.some((comment) => comment.source === 'review_comment')
    ).toBe(false);
    expect(
      sample
        .page()
        ?.comments.some((comment) => comment.source === 'issue_comment')
    ).toBe(true);
    expect(sample.page()?.pullRequest.comments).toEqual(
      sample.page()?.comments
    );
  });

  it('keeps a review draft private until submission and links its bodyless review', async () => {
    const sample = createSamplePrPage('review-draft');
    const draft = sample.page()?.pendingComments[0];
    expect(
      sample.page()?.comments.some((comment) => comment.id === draft?.id)
    ).toBe(false);
    await sample.actions.submitReview.run?.('commented', '');
    const review = sample
      .page()
      ?.comments.find((comment) => comment.source === 'review');
    expect(review).toBeDefined();
    expect(sample.page()?.pendingComments).toEqual([]);
    expect(
      sample.page()?.comments.find((comment) => comment.id === draft?.id)
        ?.pullRequestReviewId
    ).toBe(review?.id);
    const entries = sample.page()?.timeline ?? [];
    const reviewIndex = entries.findIndex(
      (entry) =>
        entry.kind === 'github-comment' && entry.item.source === 'review'
    );
    const threadIndex = entries.findIndex(
      (entry) => entry.kind === 'github-comment' && entry.item.id === draft?.id
    );
    expect(reviewIndex).toBeGreaterThanOrEqual(0);
    expect(threadIndex).toBeGreaterThan(reviewIndex);
  });

  it('retains an immediate file comment anchor and reruns only the chosen check', async () => {
    const sample = createSamplePrPage();
    await sample.actions.comment.run?.('File comment', {
      path: 'src/example.ts',
      line: 2,
      diffSide: 'additions',
    });
    expect(sample.page()?.comments.at(-1)).toMatchObject({
      source: 'review_comment',
      path: 'src/example.ts',
      line: 2,
      diffSide: 'additions',
    });
    await sample.actions.rerunChecks.run?.(2);
    expect(sample.page()?.checks).toEqual({ failed: 0, pending: 1, passed: 5 });
    expect(
      sample.page()?.pullRequest.checks?.find((check) => check.id === 2)?.status
    ).toBe('in_progress');
    expect(
      sample.page()?.pullRequest.checks?.find((check) => check.id === 1)?.status
    ).toBe('completed');
  });

  it('keeps author comments separate from another reviewer decision', async () => {
    const sample = createSamplePrPage('author-waiting');
    const initial = sample.page()?.comments.length;
    await sample.actions.submitReview.run?.('approved', 'Self approval');
    expect(sample.page()?.comments.length).toBe(initial);
    await sample.actions.submitReview.run?.('commented', 'An author comment');
    expect(sample.page()?.comments.at(-1)).toMatchObject({
      authorId: 100,
      reviewState: 'commented',
    });
    expect(sample.page()?.reviewers).toMatchObject([
      { githubUserId: '101', state: 'requested' },
      { githubUserId: '102', state: 'approved' },
    ]);
  });

  it('provides a parseable patch for every sample file', () => {
    const changes = samplePrPage().changes;
    const patch = changes
      .patch(
        () => 'sample-changes',
        () => true
      )
      .text();
    const files = changes.summary()?.changeset?.files ?? [];
    const parsed = parsePatch(patch ?? '');
    expect(parsed.size).toBe(files.length);
    expect(files.every((file) => parsed.has(file.path))).toBe(true);
  });

  it('rejects invalid sample lifecycle transitions', async () => {
    const merged = createSamplePrPage('merged');
    expect(merged.actions.changeState.availableFor('convert-to-draft')).toBe(
      false
    );
    await merged.actions.changeState.run?.('convert-to-draft');
    expect(merged.page()?.pullRequest.status).toBe('merged');
    const failing = createSamplePrPage('failing-checks');
    expect(failing.actions.changeState.availableFor('merge')).toBe(false);
    await failing.actions.changeState.run?.('merge');
    expect(failing.page()?.pullRequest.status).toBe('open');
    const closed = createSamplePrPage('closed');
    await closed.actions.changeState.run?.('reopen');
    expect(closed.page()?.pullRequest.status).toBe('open');
  });
});

function phonePagerFixture(
  enabled: () => boolean = () => true,
  overviewInsetInside = false
) {
  const container = document.createElement('div');
  document.body.append(container);
  const overview = document.createElement('div');
  overview.className = 'flex flex-1 flex-col';
  const merge = document.createElement('button');
  merge.textContent = 'Merge';
  merge.className = 'mt-auto';
  overview.append('Overview body', merge);
  const header = document.createElement('button');
  header.textContent = 'Shared header action';
  const commits: Array<{ tab: PrPageTab; source: PrTabSelectionSource }> = [];
  let phone!: PrMobilePager;
  let externalSelect!: (tab: PrPageTab) => void;
  const dispose = render(() => {
    const [active, setActive] = createSignal<PrPageTab>('overview');
    externalSelect = setActive;
    phone = createPrMobilePager({
      active,
      enabled,
      select: (tab, source) => {
        commits.push({ tab, source });
        setActive(tab);
      },
    });
    return createComponent(PrPagePager, {
      controller: phone,
      blocked: () => false,
      overviewInsetInside: () => overviewInsetInside,
      header,
      tabs: () =>
        createComponent(Tabs<PrPageTab>, {
          'aria-label': 'PR sections',
          options: [
            { value: 'overview', label: 'Overview' },
            { value: 'changes', label: 'Changes' },
          ],
          get value() {
            return active();
          },
          onChange: (tab) => fireAndForget(phone.select(tab), 'pr-test-pager'),
        }),
      overview: overviewInsetInside ? overview : 'Overview body',
      changes: createComponent(PrChangesSkeleton, { contentClass: 'pb-6' }),
    });
  }, container);
  const scroller = phone.scroller()!;
  const viewport = phone.pager.viewport()!;
  Object.defineProperty(viewport, 'clientWidth', { value: 390 });
  viewport.getBoundingClientRect = () => new DOMRect(0, 0, 390, 800);
  Object.defineProperties(scroller, {
    clientHeight: { get: () => phone.geometry.viewport },
    scrollHeight: { get: () => phone.geometry.band + phone.pagerHeight() },
  });
  phone.measureLayout({ header: 120, tabs: 56, band: 240, viewport: 800 });
  phone.measureBody('overview', 1800);
  phone.measureBody('changes', 2400);
  return {
    phone,
    container,
    header,
    commits,
    viewport,
    externalSelect,
    scroll: (top: number) => {
      scroller.scrollTop = top;
      scroller.dispatchEvent(new Event('scroll'));
    },
    dispose: () => {
      dispose();
      container.remove();
    },
  };
}

function pagerTouch(target: HTMLElement, type: string, x: number, y: number) {
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperties(event, {
    touches: { value: type === 'touchend' ? [] : [{ clientX: x, clientY: y }] },
    changedTouches: { value: [{ clientX: x, clientY: y }] },
  });
  target.dispatchEvent(event);
  return event;
}

describe('phone PR paging', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    vi.stubGlobal('matchMedia', () => ({ matches: false }));
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('animates a tab tap, commits its source, and synchronizes a return swipe', async () => {
    const fixture = phonePagerFixture();
    try {
      fireEvent.click(
        within(fixture.container).getByRole('radio', { name: 'Changes' })
      );
      expect(fixture.phone.pager.phase()).toBe('settling');
      const loadingPage = fixture.container.querySelector(
        '[aria-hidden="true"].pager-page'
      );
      expect(loadingPage?.querySelector('[role="status"]')).toBeTruthy();
      expect(loadingPage?.querySelectorAll('[data-slot="card"]')).toHaveLength(
        3
      );
      expect(fixture.commits).toEqual([]);
      await vi.advanceTimersByTimeAsync(200);
      expect(fixture.commits).toEqual([{ tab: 'changes', source: 'tap' }]);
      expect(
        within(fixture.container).getByRole('radio', {
          name: 'Changes',
          checked: true,
        })
      ).toBeTruthy();
      expect(
        fixture.container.querySelectorAll('[aria-hidden="false"].pager-page')
      ).toHaveLength(1);
      expect(
        fixture.container.querySelector<HTMLElement>(
          '[aria-hidden="true"].pager-page'
        )?.inert
      ).toBe(true);
      pagerTouch(fixture.viewport, 'touchstart', 100, 300);
      pagerTouch(fixture.viewport, 'touchmove', 280, 300);
      pagerTouch(fixture.viewport, 'touchend', 280, 300);
      await vi.advanceTimersByTimeAsync(200);
      expect(fixture.commits.at(-1)).toEqual({
        tab: 'overview',
        source: 'gesture',
      });
      expect(
        within(fixture.container).getByRole('radio', {
          name: 'Overview',
          checked: true,
        })
      ).toBeTruthy();
    } finally {
      fixture.dispose();
    }
  });

  it('leaves non-phone touch navigation instant and cancels paging when phone mode ends', async () => {
    const [enabled, setEnabled] = createSignal(false);
    const fixture = phonePagerFixture(enabled);
    try {
      pagerTouch(fixture.viewport, 'touchstart', 300, 300);
      pagerTouch(fixture.viewport, 'touchmove', 100, 300);
      pagerTouch(fixture.viewport, 'touchend', 100, 300);
      expect(fixture.phone.pager.phase()).toBe('idle');
      expect(fixture.commits).toEqual([]);
      await fixture.phone.select('changes');
      expect(fixture.phone.pager.phase()).toBe('idle');
      expect(fixture.commits).toEqual([{ tab: 'changes', source: 'tap' }]);
      setEnabled(true);
      pagerTouch(fixture.viewport, 'touchstart', 100, 300);
      pagerTouch(fixture.viewport, 'touchmove', 280, 300);
      expect(fixture.phone.pager.phase()).toBe('dragging');
      setEnabled(false);
      pagerTouch(fixture.viewport, 'touchend', 280, 300);
      await vi.advanceTimersByTimeAsync(200);
      expect(fixture.phone.pager.phase()).toBe('idle');
      expect(fixture.commits).toHaveLength(1);
    } finally {
      fixture.dispose();
    }
  });
  it('keeps one header and each content depth without restoring a different band position', async () => {
    const fixture = phonePagerFixture();
    const mutations = new MutationObserver(() => {});
    try {
      const scroller = fixture.phone.scroller()!;
      const tint = scroller.querySelector<HTMLElement>(
        '[data-pr-status-fade="page"]'
      );
      if (!tint) throw new Error('Missing scrolling page tint');
      const bounds = scroller.firstElementChild;
      expect(bounds?.firstElementChild).toBe(tint);
      expect(tint.parentElement).toBe(bounds);
      expect(bounds?.classList.contains('overflow-clip')).toBe(false);
      expect(
        fixture.container.querySelectorAll('[data-pr-status-fade]')
      ).toHaveLength(1);
      expect(scroller.dataset.prStatus).toBe('draft');
      expect(scroller.classList.contains('pr-status-tint--phone')).toBe(true);
      mutations.observe(tint, { attributes: true });
      fixture.scroll(420);
      expect(fixture.phone.collapse()).toBe(120);
      expect(fixture.phone.depth('overview')).toBe(300);
      expect(
        fixture.container.querySelectorAll('[data-pr-status-fade="strip"]')
      ).toHaveLength(1);
      const pending = fixture.phone.select('changes');
      expect(fixture.phone.bodyOffset('changes')).toBe(300);
      await vi.advanceTimersByTimeAsync(200);
      await pending;
      expect(fixture.phone.scroller()?.scrollTop).toBe(120);
      expect(fixture.phone.collapse()).toBe(120);
      expect(fixture.container.querySelectorAll('button')).toHaveLength(1);
      expect(fixture.header.isConnected).toBe(true);
      await Promise.resolve();
      fixture.scroll(720);
      expect(scroller.style.getPropertyValue('--pr-tint-pin-offset')).toBe(
        '120px'
      );
      expect(fixture.phone.contentScrolled()).toBe(true);
      expect(fixture.phone.depth('changes')).toBe(600);
      const returning = fixture.phone.select('overview');
      await vi.advanceTimersByTimeAsync(200);
      await returning;
      expect(fixture.phone.scroller()?.scrollTop).toBe(420);
      expect(fixture.phone.collapse()).toBe(120);
      expect(fixture.phone.depth('changes')).toBe(600);
      expect(fixture.phone.depth('overview')).toBe(300);
      fixture.phone.measureLayout({
        header: 160,
        tabs: 56,
        band: 280,
        viewport: 800,
      });
      expect(scroller.style.getPropertyValue('--pr-tint-pin-offset')).toBe(
        '160px'
      );
      fixture.scroll(0);
      expect(fixture.phone.contentScrolled()).toBe(false);
      expect(scroller.querySelector('[data-pr-status-fade="page"]')).toBe(tint);
      expect(
        fixture.container.querySelectorAll('[data-pr-status-fade]')
      ).toHaveLength(1);
      expect(mutations.takeRecords()).toHaveLength(0);
    } finally {
      mutations.disconnect();
      fixture.dispose();
    }
  });

  it('attaches a short in-flow Overview Card at the bottom through header collapse', () => {
    const fixture = phonePagerFixture(() => true, true);
    try {
      const merge = within(fixture.container).getByRole('button', {
        name: 'Merge',
      });
      const body = merge.closest<HTMLElement>('[style*="min-height"]');
      if (!body) throw new Error('Missing Overview flex body');
      fixture.phone.measureBody('overview', 0);

      for (const top of [0, 60, 120]) {
        fixture.scroll(top);
        const height = Number.parseFloat(body.style.minHeight);
        expect(height).toBe(
          fixture.phone.geometry.viewport - fixture.phone.visibleHeaderHeight()
        );
        expect(fixture.phone.geometry.band + height - top).toBe(
          fixture.phone.geometry.viewport
        );
        expect(fixture.phone.pagerHeight()).toBe(680);
        expect(fixture.phone.depth('overview')).toBe(0);
        expect(merge.parentElement?.classList.contains('flex')).toBe(true);
      }
    } finally {
      fixture.dispose();
    }
  });

  it('retains expanded-header geometry when returning to a remembered deep body', async () => {
    const fixture = phonePagerFixture();
    try {
      fixture.scroll(420);
      const toChanges = fixture.phone.select('changes');
      await vi.advanceTimersByTimeAsync(200);
      await toChanges;
      fixture.scroll(0);
      expect(fixture.phone.collapse()).toBe(0);
      const toOverview = fixture.phone.select('overview');
      await vi.advanceTimersByTimeAsync(200);
      await toOverview;
      expect(fixture.phone.scroller()?.scrollTop).toBe(300);
      expect(fixture.phone.collapse()).toBe(0);
      expect(fixture.phone.depth('overview')).toBe(300);
      expect(fixture.phone.visibleHeaderHeight()).toBe(240);
      const scroller = fixture.phone.scroller()!;
      expect(fixture.phone.contentScrolled()).toBe(true);
      expect(scroller.style.getPropertyValue('--pr-tint-pin-offset')).toBe(
        '120px'
      );
      fixture.scroll(340);
      expect(fixture.phone.collapse()).toBe(40);
      expect(scroller.style.getPropertyValue('--pr-tint-pin-offset')).toBe(
        '120px'
      );
    } finally {
      fixture.dispose();
    }
  });

  it('rebases rotation and clamps shrinking content without resurrecting an old depth', () => {
    const fixture = phonePagerFixture();
    try {
      fixture.scroll(420);
      fixture.phone.measureLayout({
        header: 160,
        tabs: 56,
        band: 280,
        viewport: 800,
      });
      expect(fixture.phone.collapse()).toBe(160);
      expect(fixture.phone.depth('overview')).toBe(300);
      expect(fixture.phone.scroller()?.scrollTop).toBe(460);
      fixture.phone.measureBody('overview', 680);
      expect(fixture.phone.depth('overview')).toBe(0);
      fixture.phone.measureBody('overview', 1800);
      expect(fixture.phone.depth('overview')).toBe(0);
      expect(fixture.phone.scroller()?.scrollTop).toBe(160);
    } finally {
      fixture.dispose();
    }
  });

  it('does not claim vertical scrolling or the system edge-back region', async () => {
    const fixture = phonePagerFixture();
    try {
      pagerTouch(fixture.viewport, 'touchstart', 150, 300);
      const move = pagerTouch(fixture.viewport, 'touchmove', 155, 100);
      pagerTouch(fixture.viewport, 'touchend', 155, 100);
      expect(move.defaultPrevented).toBe(false);
      pagerTouch(fixture.viewport, 'touchstart', 10, 300);
      pagerTouch(fixture.viewport, 'touchmove', 180, 300);
      pagerTouch(fixture.viewport, 'touchend', 180, 300);
      await vi.advanceTimersByTimeAsync(200);
      expect(fixture.phone.pager.phase()).toBe('idle');
      expect(fixture.commits).toEqual([]);
    } finally {
      fixture.dispose();
    }
  });

  it('keeps cancelled gestures at the same page and skips settling motion when reduced', async () => {
    const fixture = phonePagerFixture();
    try {
      fixture.scroll(60);
      fixture.phone.pager.beginDrag();
      fixture.phone.pager.updateDrag(-20);
      fixture.phone.pager.cancelDrag();
      await vi.advanceTimersByTimeAsync(200);
      expect(fixture.commits).toEqual([]);
      expect(fixture.phone.collapse()).toBe(60);
      vi.stubGlobal('matchMedia', () => ({ matches: true }));
      await fixture.phone.select('changes');
      expect(fixture.phone.pager.phase()).toBe('idle');
      expect(fixture.phone.collapse()).toBe(60);
      expect(fixture.phone.scroller()?.scrollTop).toBe(60);
      expect(fixture.commits).toEqual([{ tab: 'changes', source: 'tap' }]);
    } finally {
      fixture.dispose();
    }
  });

  it('reconciles an external selection during settling without a second commit', async () => {
    const fixture = phonePagerFixture();
    try {
      const pending = fixture.phone.select('changes');
      fixture.externalSelect('changes');
      expect(await pending).toBe(false);
      expect(fixture.phone.pager.phase()).toBe('idle');
      expect(fixture.commits).toEqual([]);
      expect(
        within(fixture.container).getByRole('radio', {
          name: 'Changes',
          checked: true,
        })
      ).toBeTruthy();
    } finally {
      fixture.dispose();
    }
  });

  it('cancels a pending tab transition when its view leaves without committing', async () => {
    const fixture = phonePagerFixture();
    const pending = fixture.phone.select('changes');
    fixture.dispose();
    expect(await pending).toBe(false);
    expect(fixture.commits).toEqual([]);
  });
});
