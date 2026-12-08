import type * as NavigationModule from '@app/components/view-shell/ViewNavigationControls';
import type { SplitFileMenuProps } from '@components/app/split-layout/components/SplitFileMenu';
import type { GithubPullRequestEntity } from '@entity/types/entity';
import { currentQueryAccount } from '@queries/auth/account-scope';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import {
  claimAcceptedMergeResult,
  rememberMergeOperation,
  updateAcceptedMerge,
} from '@queries/storage/pr-merge-progress';
import type { JSX } from 'solid-js';
import { createComponent, createRoot, createSignal, Show } from 'solid-js';
import { Dynamic, render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createPrDetailState } from '../data/pr-detail';
import { prForeignEntityDataFromSoup } from '../data/queries';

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

const mocks = vi.hoisted(() => ({
  width: (): number | undefined => undefined,
  copyText: vi.fn(async (_text: string) => true),
  openChanges: vi.fn(),
  notify: vi.fn(),
  resizes: [] as (() => void)[],
  touch: false,
  files: [] as {
    path: string;
    kind: 'added';
    additions: number;
    deletions: number;
  }[],
  fileMenu: vi.fn((props: SplitFileMenuProps) => props),
  sessionUrl: vi.fn(),
  sessionOpen: vi.fn(),
  linkSession: vi.fn(),
  unlinkSession: vi.fn(),
  sessionQuery: {
    isPending: false,
    isSuccess: true,
    isError: false,
    data: ['session-1'],
    refetch: vi.fn(),
  },
  sessionLinks: {
    isSuccess: true,
    data: [{ source: 'user', githubKey: 'org/repo/pull/7' }],
  },
}));

vi.mock('@queries/agent-session/pull-requests', () => ({
  usePullRequestAgentSessionsQuery: (url: () => string | undefined) => {
    mocks.sessionUrl(url());
    return mocks.sessionQuery;
  },
  useAgentSessionPullRequestsQuery: () => mocks.sessionLinks,
  useLinkAgentSessionPullRequestMutation: () => ({
    isPending: false,
    mutate: mocks.linkSession,
  }),
  useUnlinkAgentSessionPullRequestMutation: () => ({
    isPending: false,
    mutate: mocks.unlinkSession,
  }),
}));
vi.mock('@queries/agent-session/mentions', () => ({
  useAgentSessionMentionPreview: () => ({
    isSuccess: true,
    data: { access: 'access', data: { name: 'Session one' } },
  }),
}));
vi.mock('@queries/soup/quick-access-agent-sessions', () => ({
  useQuickAccessAgentSessionsQuery: () => ({
    sessions: () => [{ id: 'session-2', name: 'Session two' }],
  }),
}));
vi.mock('../component/sidepanel/open-from-side-panel', () => ({
  useOpenFromSidePanel: () => mocks.sessionOpen,
}));
vi.mock('@components/app/split-layout/components/SplitFileMenu', () => ({
  SplitFileMenu: (props: SplitFileMenuProps) => {
    mocks.fileMenu(props);
    return null;
  },
}));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => mocks.touch,
}));
vi.mock('@solid-primitives/resize-observer', () => ({
  createResizeObserver: (
    target: HTMLElement | (() => HTMLElement | HTMLElement[] | undefined),
    callback: (box: DOMRectReadOnly, element: HTMLElement) => void
  ) => {
    mocks.resizes.push(() => {
      const value = typeof target === 'function' ? target() : target;
      const elements = Array.isArray(value) ? value : [value];
      for (const element of elements) {
        if (element) callback(element.getBoundingClientRect(), element);
      }
    });
  },
  createElementSize: () => ({
    get width() {
      return mocks.width();
    },
    height: 800,
  }),
}));
vi.mock('../data/prDiscussionSource', () => ({
  createPrDiscussionSource: () => ({}),
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: vi.fn(),
}));
vi.mock(
  '@app/components/view-shell/ViewNavigationControls',
  async (importOriginal) => {
    const actual = await importOriginal<typeof NavigationModule>();
    return {
      ...actual,
      ViewNavigationControls: () => {
        const control = document.createElement('button');
        control.dataset.shellNavigation = '';
        return control;
      },
    };
  }
);
vi.mock('@components/app/split-panel', () => ({ SplitPanel: {} }));
vi.mock(
  '@core/component/LexicalMarkdown/component/core/StaticMarkdown',
  () => ({
    StaticMarkdown: () => null,
    StaticMarkdownContext: (props: { children: JSX.Element }) => props.children,
  })
);
vi.mock('@entity/components/GithubLabelPill', () => ({
  GithubLabelPills: () => null,
}));
vi.mock('@notifications', () => ({
  NotificationReadMarker: () => null,
}));
vi.mock('@app/features/changes/changes', () => ({
  ChangesSplit: () => null,
  ChangesToggle: () => null,
  useChanges: () => ({
    layout: {
      changesVisible: () => false,
      open: mocks.openChanges,
      close: () => {},
    },
    context: { host: { copyText: mocks.copyText, notify: mocks.notify } },
    model: { files: () => mocks.files },
  }),
}));
vi.mock('../component/PrChanges', () => ({ PrChangesProvider: () => null }));
vi.mock('../component/PrTimeline', () => ({ PrTimeline: () => null }));
vi.mock('../component/sidepanel/PrSidePanelSections', () => ({
  PrSidePanelSections: () => null,
}));
// Keeps ForwardToChannel (and its websocket) out of this refresh-wiring unit.
vi.mock('../hooks/usePrShare', () => ({
  usePrShare: () => ({
    openShare: () => undefined,
    ShareModal: () => null,
    isOpen: () => false,
  }),
}));

import { TouchTopBarInsetProvider } from '@app/components/view-shell/touch-top-bar';
import { ViewShellReturnToListContext } from '@app/components/view-shell/view-shell-context';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import { PreviewFrame } from '@components/app/PreviewPanel';
import { SidePanel } from '@components/app/side-panel';
import {
  getSplitFileMenuActionSections,
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { PrAgentSessionsContent } from '../component/sidepanel/PrAgentSessionsSection';
import { PrPageProvider } from '../context/pr-page-context';
import { createSamplePrPage } from '../data/pr-page-samples';
import { PrFileMenu } from '../pr-page';
import type { PrActionKey } from '../primitives/create-pr-actions';
import { createPrPageLayout } from '../primitives/create-pr-page-layout';
import {
  parsePrSuggestion,
  prRowHeight,
  prSlimBarVisible,
  prStatusBand,
} from '../primitives/pr-page-state';
import { PrBranchSheetContent } from './mobile/pr-branch-sheet-content';
import { PrDetailsDrawer } from './mobile/pr-details-drawer';
import { PrPageMobileFrame } from './mobile/pr-page-frame';
import { PrPageTopBar } from './pr-page-top-bar';
import { PrSlimBar } from './pr-slim-bar';
import { PrBranchCopyPill } from './shared/pr-branch';
import {
  PrChecksList,
  PrDetailsSection,
  PrFileList,
} from './shared/pr-details';
import { PrDetailsActions } from './shared/pr-details-actions';
import { PrGithubLinkPill, PrStatusFade } from './shared/pr-header';
import { PrMergeBox } from './shared/pr-merge-box';
import { PrOverviewSkeleton } from './shared/pr-overview-skeleton';
import { PrPageContent } from './shared/pr-page-content';
import { createPrMobilePager, PrPagePager } from './shared/pr-page-pager';
import { PrReviewerSection } from './shared/pr-reviewers';
import { PrTabs } from './shared/pr-tabs';
import { PrTimeline } from './shared/pr-timeline';

describe('phone PR header ownership', () => {
  it('measures a collection-owned header without taking the list header slots', () => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    const container = document.createElement('div');
    document.body.append(container);
    const report = vi.fn();
    const owner = createSignal<symbol>();
    const panel = {
      handle: {
        content: () => ({ type: 'component', id: 'reviews' }),
        displayName: () => 'Reviews',
        setDisplayName: vi.fn(),
      },
      layoutRefs: {},
      mobileHeaderOwner: owner,
    } as unknown as SplitPanelContextType;
    mocks.touch = true;
    const dispose = render(
      () =>
        createComponent(SplitPanelContext.Provider, {
          value: panel,
          get children() {
            return createComponent(ViewShellReturnToListContext.Provider, {
              value: () => () => {},
              get children() {
                return createComponent(TouchTopBarInsetProvider, {
                  value: { report, offset: () => 0 },
                  get children() {
                    return createComponent(PrPageMobileFrame, {
                      get children() {
                        return createComponent(MobileHeader, {
                          get children() {
                            return createComponent(MobileHeader.Title, {
                              label: 'Pull request',
                            });
                          },
                        });
                      },
                    });
                  },
                });
              },
            });
          },
        }),
      container
    );
    try {
      expect(
        container.querySelectorAll('[data-view-shell-top-bar]')
      ).toHaveLength(1);
      expect(
        container.querySelector('[data-view-shell-top-bar]')?.textContent
      ).toContain('Pull request');
      expect(
        report.mock.calls.some(
          ([, element, height]) =>
            element instanceof HTMLElement && height === 800
        )
      ).toBe(true);
      expect(owner[0]()).toBeUndefined();
    } finally {
      dispose();
      container.remove();
      mocks.touch = false;
      vi.unstubAllGlobals();
    }
  });

  it.each([0, 64, 104])(
    'pins tabs when the title clears a %ipx header inset and keeps the boundary stable after inset changes',
    (initialInset) => {
      const container = document.createElement('div');
      document.body.append(container);
      const title = document.createElement('h1');
      title.textContent = 'Pull request';
      let inset = initialInset;
      let scroller: HTMLDivElement | undefined;
      let band: HTMLDivElement | undefined;
      mocks.resizes.length = 0;
      const geometry = vi
        .spyOn(HTMLElement.prototype, 'getBoundingClientRect')
        .mockImplementation(function (this: HTMLElement) {
          if (this === band) {
            return new DOMRect(0, 0, 390, 160 + inset);
          }
          if (this.parentElement === band) {
            return new DOMRect(0, 0, 390, 160);
          }
          return new DOMRect(0, 0, 390, 48);
        });
      const dispose = render(
        () =>
          createComponent(PrPageMobileFrame, {
            get children() {
              return createComponent(PrPageContent, {
                tab: 'overview',
                header: title,
                children: null,
                bandRef: (element) => {
                  band = element;
                },
                scrollerRef: (element) => {
                  scroller = element;
                },
                tabs: (scrolled) =>
                  createComponent(Show, {
                    keyed: true,
                    get when() {
                      return scrolled();
                    },
                    fallback: 'Band tabs',
                    children: 'Pinned tabs',
                  }),
              });
            },
          }),
        container
      );
      try {
        if (!band || !scroller) throw new Error('Missing PR scroller or band');
        // jsdom has no layout engine; supply the measured CSS padding and boxes.
        band.style.paddingTop = `${inset}px`;
        mocks.resizes.forEach((resize) => resize());
        expect(container.textContent).toContain('Band tabs');
        scroller.scrollTop = 159;
        scroller.dispatchEvent(new Event('scroll'));
        expect(container.textContent).toContain('Band tabs');
        scroller.scrollTop = 160;
        scroller.dispatchEvent(new Event('scroll'));
        expect(container.textContent).toContain('Pinned tabs');
        inset += 24;
        band.style.paddingTop = `${inset}px`;
        mocks.resizes.forEach((resize) => resize());
        expect(container.textContent).toContain('Pinned tabs');
        scroller.scrollTop = 159;
        scroller.dispatchEvent(new Event('scroll'));
        expect(container.textContent).toContain('Band tabs');
      } finally {
        dispose();
        container.remove();
        geometry.mockRestore();
        mocks.resizes.length = 0;
      }
    }
  );
});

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

describe('independent PR metadata and discussion reads', () => {
  it('keeps metadata readable during discussion loading and failure, then retries only discussion', async () => {
    const metadata = prForeignEntityDataFromSoup(pr);
    let metadataRefreshes = 0;
    let discussionStatus: 'pending' | 'error' | 'success' = 'pending';
    const discussionData = {
      comments: [
        {
          id: 42,
          source: 'issue_comment' as const,
          body: 'Review discussion',
          createdAt: '2026-01-01T00:00:00Z',
        },
      ],
      reviewThreads: [],
    };
    const state = createPrDetailState(
      {
        data: metadata,
        status: 'success',
        isPending: false,
        isLoading: false,
        refetch: async () => {
          metadataRefreshes += 1;
        },
      },
      {
        get data() {
          if (discussionStatus !== 'success')
            throw new Error('An unsettled discussion read suspends');
          return discussionData;
        },
        get status() {
          return discussionStatus;
        },
        refetch: async () => {
          discussionStatus = 'success';
        },
      }
    );

    expect(state.query.data?.pullRequest.name).toBe('Update');
    expect(state.query.data?.pullRequest.comments).toBeUndefined();
    expect(state.query.status).toBe('success');
    expect(state.query.isPending).toBe(false);
    expect(state.query.isLoading).toBe(false);
    expect(state.discussion.status()).toBe('pending');

    discussionStatus = 'error';
    expect(state.query.data?.prRef).toEqual(metadata.prRef);
    expect(state.query.data?.reviewers).toEqual(metadata.reviewers);
    expect(state.query.data?.pullRequest.reviewThreads).toBeUndefined();
    expect(state.query.status).toBe('success');
    expect(state.discussion.status()).toBe('error');

    await state.discussion.retry();
    expect(state.discussion.status()).toBe('success');
    expect(state.query.data?.pullRequest.comments).toEqual(
      discussionData.comments
    );
    expect(state.query.data?.pullRequest.reviewThreads).toEqual([]);
    expect(state.query.data?.prRef).toEqual(metadata.prRef);
    expect(metadataRefreshes).toBe(0);
  });

  it('preserves metadata failures even when discussion succeeds', () => {
    const state = createPrDetailState(
      {
        data: undefined,
        status: 'error',
        isPending: false,
        isLoading: false,
        refetch: async () => {},
      },
      {
        data: { comments: [], reviewThreads: [] },
        status: 'success',
        refetch: async () => {},
      }
    );
    expect(state.query.data).toBeUndefined();
    expect(state.query.status).toBe('error');
    expect(state.discussion.status()).toBe('success');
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

describe('PR page presentation state', () => {
  it('keeps lifecycle tint ahead of check and review tint', () => {
    expect(
      prStatusBand({
        status: 'merged',
        checks: [
          { id: 1, name: 'check', status: 'completed', conclusion: 'failure' },
        ],
      })
    ).toBe('merged');
    expect(
      prStatusBand({
        status: 'open',
        reviewers: [{ githubUserId: '1', state: 'changes_requested' }],
      })
    ).toBe('changes-requested');
  });

  it('extracts a suggestion without dropping surrounding prose', () => {
    expect(
      parsePrSuggestion('Before\n```suggestion\nnew code\n```\nAfter')
    ).toEqual({ before: 'Before', suggestion: 'new code', after: 'After' });
    expect(prRowHeight('compact')).toBe(30);
    expect(prRowHeight('touch')).toBe(44);
  });
});

describe('PR detail section refs', () => {
  it('accepts an omitted getter-only ref and forwards a supplied callback', () => {
    const container = document.createElement('div');
    const omitted = {
      title: 'Section',
      children: null,
      get sectionRef() {
        return undefined;
      },
    };
    const disposeOmitted = render(
      () => createComponent(PrDetailsSection, omitted),
      container
    );
    disposeOmitted();
    const forwarded = vi.fn();
    const supplied = {
      title: 'Section',
      children: null,
      get sectionRef() {
        return forwarded;
      },
    };
    const disposeSupplied = render(
      () => createComponent(PrDetailsSection, supplied),
      container
    );
    try {
      expect(forwarded).toHaveBeenCalledExactlyOnceWith(
        container.firstElementChild
      );
    } finally {
      disposeSupplied();
    }
  });
});

describe('PR page scroll ownership and top-bar placement', () => {
  it.each([false, true])(
    'contributes PR controls to one preview header (Changes: %s)',
    (changesVisible) => {
      vi.stubGlobal(
        'ResizeObserver',
        class {
          observe() {}
          unobserve() {}
          disconnect() {}
        }
      );
      const container = document.createElement('div');
      document.body.append(container);
      const leading = document.createElement('span');
      leading.dataset.previewLeading = '';
      const menu = document.createElement('button');
      menu.dataset.prMenu = '';
      const dispose = render(
        () =>
          createComponent(PreviewFrame, {
            splitPanelContext: {
              handle: { content: () => ({ type: 'component', id: 'home' }) },
            } as Parameters<typeof PreviewFrame>[0]['splitPanelContext'],
            headerLeading: leading,
            get children() {
              return createComponent(SidePanel.Root, {
                get children() {
                  return createComponent(PrPageTopBar, {
                    changesVisible,
                    floatingDetails: true,
                    detailsOpen: false,
                    checksOpen: true,
                    onDetailsOpenChange: () => {},
                    onChecksOpenChange: () => {},
                    onFile: () => {},
                    share: () => {},
                    onTask: () => {},
                    fileMenu: menu,
                  });
                },
              });
            },
          }),
        container
      );
      try {
        const bars = container.querySelectorAll('[data-view-shell-top-bar]');
        expect(bars).toHaveLength(1);
        expect(bars[0].contains(leading)).toBe(true);
        expect(bars[0].contains(menu)).toBe(true);
        expect(bars[0].querySelectorAll('button').length).toBeGreaterThan(1);
      } finally {
        dispose();
        container.remove();
        vi.unstubAllGlobals();
      }
    }
  );
  it.each([false, true])(
    'keeps shell navigation and right-aligned actions on either tab (Changes: %s)',
    (changesVisible) => {
      const container = document.createElement('div');
      const dispose = render(
        () =>
          createComponent(SidePanel.Root, {
            get children() {
              return createComponent(PrPageTopBar, {
                changesVisible,
                floatingDetails: true,
                detailsOpen: false,
                checksOpen: true,
                onDetailsOpenChange: () => {},
                onChecksOpenChange: () => {},
                onFile: () => {},
                share: () => {},
                onTask: () => {},
              });
            },
          }),
        container
      );
      try {
        const bar = container.querySelector('[data-view-shell-top-bar]');
        expect(bar?.querySelector('[data-shell-navigation]')).not.toBeNull();
        const title = bar?.children[1];
        const actions = bar?.lastElementChild;
        expect(title).toBeInstanceOf(HTMLDivElement);
        expect(actions).toBeInstanceOf(HTMLDivElement);
        if (
          !(title instanceof HTMLElement) ||
          !(actions instanceof HTMLElement)
        )
          throw new Error('Top-bar layout groups are missing');
        expect(getComputedStyle(title).flexGrow).toBe('1');
        expect(getComputedStyle(title).flexBasis).toBe('0%');
        expect(actions.classList.contains('ml-auto')).toBe(true);
        expect(title.nextElementSibling).toBe(actions);
        expect(actions.querySelectorAll('button').length).toBeGreaterThan(0);
      } finally {
        dispose();
      }
    }
  );

  it('closes transient Details when the floating toggle unmounts', () => {
    const container = document.createElement('div');
    const [floating, setFloating] = createSignal(true);
    const [open, setOpen] = createSignal(true);
    const dispose = render(
      () =>
        createComponent(SidePanel.Root, {
          get children() {
            return createComponent(PrPageTopBar, {
              changesVisible: false,
              get floatingDetails() {
                return floating();
              },
              get detailsOpen() {
                return open();
              },
              checksOpen: true,
              onDetailsOpenChange: setOpen,
              onChecksOpenChange: () => {},
              onFile: () => {},
              onTask: () => {},
              share: () => {},
            });
          },
        }),
      container
    );
    try {
      expect(open()).toBe(true);
      setFloating(false);
      expect(open()).toBe(false);
    } finally {
      dispose();
    }
  });

  it.each([false, true])(
    'distinguishes picker duplicates at touch density %s',
    (touch) => {
      const container = document.createElement('div');
      document.body.append(container);
      const onFile = vi.fn();
      mocks.files = [
        { path: 'src/one/index.ts', kind: 'added', additions: 1, deletions: 0 },
        { path: 'src/two/index.ts', kind: 'added', additions: 1, deletions: 0 },
        { path: 'index.ts', kind: 'added', additions: 1, deletions: 0 },
        {
          path: 'src/two/unique.ts',
          kind: 'added',
          additions: 1,
          deletions: 0,
        },
      ];
      const source = createSamplePrPage();
      const page = source.page();
      if (!page) throw new Error('Missing sample page');
      const dispose = render(
        () =>
          createComponent(PrPageProvider, {
            value: source,
            get children() {
              return createComponent(PrFileList, {
                page,
                density: touch ? 'touch' : 'compact',
                showDuplicatePaths: true,
                onFile,
              });
            },
          }),
        container
      );
      try {
        const buttons = [
          ...container.querySelectorAll<HTMLButtonElement>('button[title]'),
        ];
        expect(buttons.map((button) => button.textContent)).toEqual([
          'index.ts src/one',
          'index.ts src/two',
          'index.ts .',
          'unique.ts',
        ]);
        buttons[1].click();
        expect(onFile).toHaveBeenCalledWith('src/two/index.ts');
      } finally {
        dispose();
        container.remove();
        mocks.files = [];
      }
    }
  );

  it('keeps Details rows compact without picker path hints', () => {
    const container = document.createElement('div');
    mocks.files = [
      { path: 'src/one/index.ts', kind: 'added', additions: 1, deletions: 0 },
      { path: 'src/two/index.ts', kind: 'added', additions: 1, deletions: 0 },
    ];
    const source = createSamplePrPage();
    const page = source.page();
    if (!page) throw new Error('Missing sample page');
    const dispose = render(
      () =>
        createComponent(PrPageProvider, {
          value: source,
          get children() {
            return createComponent(PrFileList, { page, onFile: () => {} });
          },
        }),
      container
    );
    try {
      expect(
        [...container.querySelectorAll('button[title]')].map(
          (button) => button.textContent
        )
      ).toEqual(['index.ts', 'index.ts']);
    } finally {
      dispose();
      mocks.files = [];
    }
  });

  it('restores each tab on the same page scroller and ignores nested scrolls', () => {
    const container = document.createElement('div');
    const [tab, setTab] = createSignal<'overview' | 'changes'>('overview');
    const refs: HTMLDivElement[] = [];
    const nested = document.createElement('div');
    const dispose = render(
      () =>
        createComponent(PrPageContent, {
          get tab() {
            return tab();
          },
          header: document.createElement('header'),
          tabs: () => document.createElement('nav'),
          children: nested,
          scrollerRef: (element) => refs.push(element),
        }),
      container
    );
    try {
      const scroller = refs[0];
      scroller.scrollTop = 240;
      scroller.dispatchEvent(new Event('scroll'));
      setTab('changes');
      expect(scroller.scrollTop).toBe(0);
      scroller.scrollTop = 600;
      scroller.dispatchEvent(new Event('scroll'));
      nested.scrollTop = 90;
      nested.dispatchEvent(new Event('scroll', { bubbles: true }));
      setTab('overview');
      expect(scroller.scrollTop).toBe(240);
      setTab('changes');
      expect(scroller.scrollTop).toBe(600);
      expect(refs).toEqual([scroller]);
      expect(scroller.contains(nested)).toBe(true);
    } finally {
      dispose();
    }
  });
});

describe('PR status strip D', () => {
  it('appears only after title and pills leave the page viewport in either direction', () => {
    expect(prSlimBarVisible(0)).toBe(false);
    expect(prSlimBarVisible(85)).toBe(false);
    expect(prSlimBarVisible(86)).toBe(true);
    expect(prSlimBarVisible(240)).toBe(true);
    expect(prSlimBarVisible(85)).toBe(false);
    expect(prSlimBarVisible(86, 160)).toBe(false);
    expect(prSlimBarVisible(159, 160)).toBe(false);
    expect(prSlimBarVisible(160, 160)).toBe(true);
  });

  it.each([
    ['open', 'open'],
    ['changes-requested', 'changes-requested'],
    ['failing-checks', 'checks-failing'],
    ['closed', 'closed'],
    ['merged', 'merged'],
    ['draft', 'draft'],
  ] as const)(
    'sets the %s page status on the tint scope',
    (scenario, status) => {
      const container = document.createElement('div');
      let scroller: HTMLDivElement | undefined;
      const dispose = render(() => {
        const source = createSamplePrPage(scenario);
        return createComponent(PrPageContent, {
          tab: 'overview',
          header: document.createElement('h1'),
          page: source.page(),
          tabs: () => null,
          children: null,
          scrollerRef: (element) => {
            scroller = element;
          },
        });
      }, container);
      try {
        expect(scroller?.getAttribute('data-pr-status')).toBe(status);
      } finally {
        dispose();
      }
    }
  );

  it.each([false, true])(
    'preserves Details preference and exit space (reduced motion: %s)',
    (reduced) => {
      vi.stubGlobal('matchMedia', () => ({
        matches: reduced,
        addEventListener() {},
        removeEventListener() {},
      }));
      const [width, setWidth] = createSignal(1440);
      const [changes, setChanges] = createSignal(false);
      const [overlay, setOverlay] = createSignal(true);
      const [wideOpen, setWideOpen] = createSignal(true);
      mocks.width = width;
      const root = createRoot((dispose) => ({
        dispose,
        layout: createPrPageLayout(changes, {
          isOpen: () => !overlay() && wideOpen(),
          isOverlayMode: overlay,
          setIsOverlayMode: setOverlay,
        }),
      }));
      try {
        expect(overlay()).toBe(false);
        expect(root.layout.dockedDetails()).toBe(true);
        expect(root.layout.animateDetails()).toBe(false);
        setChanges(true);
        expect(overlay()).toBe(true);
        expect(root.layout.dockedDetails()).toBe(false);
        expect(root.layout.animateDetails()).toBe(false);
        setChanges(false);
        expect(root.layout.dockedDetails()).toBe(true);
        expect(root.layout.animateDetails()).toBe(false);
        setWideOpen(false);
        expect(root.layout.animateDetails()).toBe(!reduced);
        expect(root.layout.dockedPresent()).toBe(!reduced);
        root.layout.finishDockedExit();
        expect(root.layout.dockedPresent()).toBe(false);
        setWideOpen(true);
        expect(root.layout.animateDetails()).toBe(!reduced);
        expect(root.layout.dockedPresent()).toBe(true);
        // A stale exit completion cannot remove a panel reopened mid-slide.
        root.layout.finishDockedExit();
        expect(root.layout.dockedPresent()).toBe(true);
        setWideOpen(false);
        setWidth(900);
        expect(overlay()).toBe(true);
        setWidth(1440);
        expect(overlay()).toBe(false);
        expect(root.layout.animateDetails()).toBe(false);
        expect(root.layout.dockedDetails()).toBe(false);
      } finally {
        root.dispose();
        mocks.width = () => undefined;
        vi.unstubAllGlobals();
      }
    }
  );
});

describe('PR band to strip switch', () => {
  it.each([false, true])(
    'retains the same Tabs node when strip chrome takes over (Changes: %s)',
    (changesVisible) => {
      const container = document.createElement('div');
      const [scrolled, setScrolled] = createSignal(false);
      const dispose = render(() => {
        const source = createSamplePrPage();
        return createComponent(PrPageProvider, {
          value: source,
          get children() {
            return createComponent(PrSlimBar, {
              get page() {
                return source.page();
              },
              get scrolled() {
                return scrolled();
              },
              changesVisible,
              onScrollToTop: () => {},
            });
          },
        });
      }, container);
      try {
        const row = container.firstElementChild;
        const tabs = container.querySelector('input[type="radio"]');
        expect(tabs).not.toBeNull();
        expect(row?.classList.contains('bg-panel')).toBe(false);
        expect(row?.classList.contains('border-b')).toBe(false);
        setScrolled(true);
        expect(row?.classList.contains('bg-panel')).toBe(true);
        expect(row?.classList.contains('border-b')).toBe(false);
        expect(container.querySelector('input[type="radio"]')).toBe(tabs);
        setScrolled(false);
        expect(row?.classList.contains('bg-panel')).toBe(false);
        expect(row?.classList.contains('border-b')).toBe(false);
        expect(container.querySelector('input[type="radio"]')).toBe(tabs);
      } finally {
        dispose();
      }
    }
  );

  it('switches instantly with mounted controls and no animation calls', () => {
    const container = document.createElement('div');
    const [scrolled, setScrolled] = createSignal(false);
    const animate = vi.fn();
    const descriptor = Object.getOwnPropertyDescriptor(
      HTMLElement.prototype,
      'animate'
    );
    Object.defineProperty(HTMLElement.prototype, 'animate', {
      configurable: true,
      value: animate,
    });
    const dispose = render(() => {
      const source = createSamplePrPage();
      return createComponent(PrPageProvider, {
        value: source,
        get children() {
          return createComponent(PrSlimBar, {
            page: source.page(),
            get scrolled() {
              return scrolled();
            },
            changesVisible: false,
            onScrollToTop: () => {},
          });
        },
      });
    }, container);
    try {
      const tab = container.querySelector('input[type="radio"]');
      const status = container.querySelector<HTMLElement>(
        '[aria-label="Scroll to top"]'
      );
      const merge = container
        .querySelector('[aria-label="Merge"]')
        ?.closest<HTMLElement>('div[aria-hidden]');
      expect(status?.classList.contains('hidden')).toBe(true);
      expect(merge?.classList.contains('hidden')).toBe(true);
      setScrolled(true);
      expect(status?.classList.contains('hidden')).toBe(false);
      expect(merge?.classList.contains('hidden')).toBe(false);
      expect(status?.style.opacity).toBe('');
      expect(merge?.style.opacity).toBe('');
      expect(container.firstElementChild?.classList.contains('bg-panel')).toBe(
        true
      );
      expect(container.querySelector('input[type="radio"]')).toBe(tab);
      setScrolled(false);
      expect(status?.classList.contains('hidden')).toBe(true);
      expect(merge?.classList.contains('hidden')).toBe(true);
      expect(container.querySelector('input[type="radio"]')).toBe(tab);
      expect(animate).not.toHaveBeenCalled();
    } finally {
      dispose();
      if (descriptor)
        Object.defineProperty(HTMLElement.prototype, 'animate', descriptor);
      else Reflect.deleteProperty(HTMLElement.prototype, 'animate');
    }
  });

  it.each(['desktop', 'phone'] as const)(
    'keeps one scrolling page tint outside header and width clamps on both tabs (%s)',
    (view) => {
      const container = document.createElement('div');
      const title = document.createElement('h1');
      const [tab, setTab] = createSignal<'overview' | 'changes'>('overview');
      let scroller: HTMLDivElement | undefined;
      const firstObserver = mocks.resizes.length;
      const dispose = render(() => {
        const source = createSamplePrPage();
        return createComponent(PrPageProvider, {
          value: source,
          get children() {
            return createComponent(PrPageContent, {
              get tab() {
                return tab();
              },
              page: source.page(),
              header: title,
              tabs: (scrolled) =>
                view === 'phone'
                  ? [
                      createComponent(Show, {
                        keyed: true,
                        get when() {
                          return scrolled();
                        },
                        get children() {
                          return createComponent(PrStatusFade, { strip: true });
                        },
                      }),
                      createComponent(PrTabs, { size: 'lg', fullWidth: true }),
                    ]
                  : createComponent(PrSlimBar, {
                      page: source.page(),
                      get scrolled() {
                        return scrolled();
                      },
                      changesVisible: false,
                      onScrollToTop: () => {},
                    }),
              children: null,
              scrollerRef: (element) => {
                scroller = element;
              },
            });
          },
        });
      }, container);
      try {
        if (!scroller) throw new Error('Missing page scroller');
        const fade = container.querySelector<HTMLElement>(
          '[data-pr-status-fade="page"]'
        );
        if (!fade) throw new Error('Missing page tint');
        const bounds = scroller.firstElementChild;
        expect(fade.parentElement).toBe(bounds);
        expect(bounds?.firstElementChild).toBe(fade);
        expect(bounds?.classList.contains('min-h-full')).toBe(true);
        expect(scroller.dataset.prStatus).toBe('open');
        const mutations = new MutationObserver(() => {});
        mutations.observe(fade, { attributes: true });
        const header = title.parentElement;
        if (!header) throw new Error('Missing header');
        // A wrapped title changes the pinning threshold, never the tint length.
        header.getBoundingClientRect = () => new DOMRect(0, 0, 400, 160);
        for (const measure of mocks.resizes.slice(firstObserver)) measure();
        expect(scroller.style.getPropertyValue('--pr-tint-pin-offset')).toBe(
          '160px'
        );
        expect(fade?.contains(title)).toBe(false);
        expect(title.parentElement?.className).toContain('max-w-[1376px]');
        expect(
          container.querySelectorAll('[data-pr-status-fade]')
        ).toHaveLength(1);
        scroller.scrollTop = 240;
        scroller.dispatchEvent(new Event('scroll'));
        setTab('changes');
        scroller.scrollTop = 240;
        scroller.dispatchEvent(new Event('scroll'));
        expect(
          container.querySelectorAll('[data-pr-status-fade="strip"]')
        ).toHaveLength(1);
        expect(
          container.querySelectorAll('[data-pr-status-fade]')
        ).toHaveLength(2);
        expect(container.querySelector('[data-pr-status-fade]')).toBe(fade);
        scroller.scrollTop = 900;
        scroller.dispatchEvent(new Event('scroll'));
        expect(scroller.style.getPropertyValue('--pr-tint-pin-offset')).toBe(
          '160px'
        );
        expect(
          container.querySelectorAll('[data-pr-status-fade="strip"]')
        ).toHaveLength(1);
        setTab('overview');
        scroller.scrollTop = 0;
        scroller.dispatchEvent(new Event('scroll'));
        expect(container.querySelector('[data-pr-status-fade]')).toBe(fade);
        expect(
          container.querySelector('[data-pr-status-fade="strip"]')
        ).toBeNull();
        expect(mutations.takeRecords()).toHaveLength(0);
        mutations.disconnect();
      } finally {
        dispose();
      }
    }
  );
});

describe('checks expansion row', () => {
  it('opens all checks without expanding Details or submitting its surrounding form', () => {
    const container = document.createElement('form');
    const submit = vi.fn((event: SubmitEvent) => event.preventDefault());
    container.addEventListener('submit', submit);
    document.body.append(container);
    const dispose = render(() => {
      const source = createSamplePrPage();
      const page = source.page();
      if (!page) throw new Error('Missing sample page');
      return createComponent(PrPageProvider, {
        value: source,
        get children() {
          return createComponent(PrChecksList, { page, spacious: true });
        },
      });
    }, container);
    try {
      const list = container.firstElementChild;
      const control = list?.querySelector(':scope > button');
      if (!(control instanceof HTMLButtonElement))
        throw new Error('Missing expansion button');
      expect(control.type).toBe('button');
      expect(control.classList.contains('min-h-9')).toBe(true);
      expect(control.classList.contains('touch:min-h-11')).toBe(true);
      expect(control.hasAttribute('aria-expanded')).toBe(false);
      expect(list?.children.length).toBe(6);
      control.click();
      expect(list?.children.length).toBe(6);
      expect(document.querySelector('[role="dialog"]')).not.toBeNull();
      expect(submit).not.toHaveBeenCalled();
    } finally {
      dispose();
      container.remove();
    }
  });
});

describe('PR discussion and direct branch copying', () => {
  it.each([0, 1, 3])(
    'restores %s bot comments from the empty discussion state',
    (count) => {
      const source = createSamplePrPage();
      const page = source.page();
      if (!page) throw new Error('Missing sample');
      const container = document.createElement('div');
      document.body.append(container);
      const dispose = render(
        () =>
          createComponent(PrPageProvider, {
            value: source,
            get children() {
              return createComponent(PrTimeline, {
                page: {
                  ...page,
                  pushes: [],
                  comments: Array.from({ length: count }, (_, index) => ({
                    id: index + 1,
                    source: 'issue_comment',
                    authorLogin: 'example-bot[bot]',
                    body: `Automated comment ${index + 1}`,
                    createdAt: '2026-01-01T00:00:00Z',
                  })),
                },
                onFile: () => {},
              });
            },
          }),
        container
      );
      try {
        const toggle = container.querySelector<HTMLElement>('[role="switch"]');
        if (!toggle) throw new Error('Missing Hide bots toggle');
        toggle.click();
        expect(container.querySelectorAll('article')).toHaveLength(0);
        if (count === 0) {
          expect(container.textContent).toContain('No comments yet');
          expect(
            [...container.querySelectorAll('button')].some(
              (button) => button.textContent?.trim() === 'Show'
            )
          ).toBe(false);
        } else {
          expect(container.textContent).toContain(
            `${count} bot comment${count === 1 ? '' : 's'} hidden`
          );
          const show = [...container.querySelectorAll('button')].find(
            (button) => button.textContent?.trim() === 'Show'
          );
          if (!show) throw new Error('Missing Show action');
          show.click();
          expect(toggle.getAttribute('aria-checked')).toBe('false');
          expect(container.querySelectorAll('article')).toHaveLength(count);
        }
      } finally {
        dispose();
        container.remove();
      }
    }
  );
  it('collapses Discussion and expands hidden bot context without dropping human replies', () => {
    const container = document.createElement('div');
    document.body.append(container);
    const source = createSamplePrPage();
    const sample = source.page();
    if (!sample) throw new Error('Missing sample');
    const page = {
      ...sample,
      pushes: [],
      comments: [
        {
          id: 21,
          source: 'review_comment' as const,
          body: 'Bot message',
          authorLogin: 'example[bot]',
          createdAt: '2026-01-01T00:00:00Z',
        },
        {
          id: 22,
          source: 'review_comment' as const,
          body: 'Human reply',
          authorLogin: 'example-user',
          inReplyToId: 21,
          createdAt: '2026-01-01T00:01:00Z',
        },
      ],
    };
    const dispose = render(
      () =>
        createComponent(PrPageProvider, {
          value: source,
          get children() {
            return createComponent(PrTimeline, { page, onFile: () => {} });
          },
        }),
      container
    );
    try {
      const discussion = container.querySelector('button[aria-expanded]');
      const hideBots = container.querySelector('[role="switch"]');
      if (
        !(discussion instanceof HTMLButtonElement) ||
        !(hideBots instanceof HTMLElement)
      )
        throw new Error('Missing discussion controls');
      expect(container.querySelectorAll('article')).toHaveLength(2);
      hideBots.click();
      expect(container.querySelectorAll('article')).toHaveLength(1);
      const context = [
        ...container.querySelectorAll('button[aria-expanded]'),
      ].find(
        (button) =>
          button !== discussion && !button.hasAttribute('aria-controls')
      );
      if (!(context instanceof HTMLButtonElement))
        throw new Error('Missing reply context');
      expect(context.getAttribute('aria-expanded')).toBe('false');
      context.click();
      expect(context.getAttribute('aria-expanded')).toBe('true');
      expect(container.querySelectorAll('article')).toHaveLength(1);
      expect(container.querySelectorAll('blockquote')).toHaveLength(1);
      context.click();
      expect(container.querySelector('blockquote')).toBeNull();
      discussion.click();
      expect(discussion.getAttribute('aria-expanded')).toBe('false');
      expect(container.querySelectorAll('article')).toHaveLength(0);
      discussion.click();
      expect(container.querySelectorAll('article')).toHaveLength(1);
    } finally {
      dispose();
      container.remove();
    }
  });

  it('copies a head-only branch and confirms success without opening branch details', async () => {
    const container = document.createElement('div');
    document.body.append(container);
    const source = createSamplePrPage();
    const page = source.page();
    if (!page) throw new Error('Missing sample');
    mocks.copyText.mockClear();
    const dispose = render(
      () => createComponent(PrBranchCopyPill, { page }),
      container
    );
    try {
      const button = container.querySelector('button');
      if (!button) throw new Error('Missing branch pill');
      button.click();
      await vi.waitFor(() =>
        expect(container.querySelector('[data-copy-feedback]')).not.toBeNull()
      );
      expect(mocks.copyText).toHaveBeenCalledExactlyOnceWith(page.headBranch);
      expect(container.querySelector('[role="dialog"]')).toBeNull();
    } finally {
      dispose();
      container.remove();
    }
  });
});

describe('PR semantic pill layout', () => {
  it('measures the real row rather than the display-contents Layer when shortening GitHub paths', () => {
    const container = document.createElement('div');
    let width = 240;
    Object.defineProperty(container, 'clientWidth', { get: () => width });
    const page = createSamplePrPage().page();
    if (!page) throw new Error('Missing sample page');
    mocks.resizes.length = 0;
    const geometry = vi
      .spyOn(HTMLElement.prototype, 'getBoundingClientRect')
      .mockImplementation(function (this: HTMLElement) {
        return new DOMRect(
          0,
          0,
          this.textContent?.includes(`${page.prRef.owner}/`) ? 220 : 100,
          24
        );
      });
    const dispose = render(
      () => createComponent(PrGithubLinkPill, { page, row: () => container }),
      container
    );
    try {
      const value = container.querySelector('a > span:not([aria-hidden])');
      mocks.resizes.forEach((resize) => resize());
      expect(value?.textContent).toBe(
        `${page.prRef.owner}/${page.prRef.repo}#${page.prRef.number}`
      );
      width = 150;
      mocks.resizes.forEach((resize) => resize());
      expect(value?.textContent).toBe(
        `${page.prRef.repo}#${page.prRef.number}`
      );
      width = 80;
      mocks.resizes.forEach((resize) => resize());
      expect(value?.textContent).toBe(`#${page.prRef.number}`);
    } finally {
      dispose();
      geometry.mockRestore();
      mocks.resizes.length = 0;
    }
  });
});

describe('PR lifecycle actions', () => {
  it.each(['author-ready', 'draft', 'closed'] as const)(
    'routes available %s lifecycle actions and Ask Macro through the title drawer',
    async (scenario) => {
      const page = createSamplePrPage(scenario).page();
      if (!page) throw new Error('Missing sample page');
      const onAskMacro = vi.fn();
      const onAction = vi.fn();
      const actions = {
        all: () =>
          scenario === 'closed'
            ? [
                {
                  key: 'reopen' as const,
                  label: 'Reopen',
                  icon: () => null,
                  run: onAction,
                },
              ]
            : scenario === 'draft'
              ? [
                  {
                    key: 'ready-for-review' as const,
                    label: 'Ready',
                    icon: () => null,
                    run: onAction,
                  },
                  {
                    key: 'close' as const,
                    label: 'Close',
                    icon: () => null,
                    run: onAction,
                  },
                ]
              : [
                  {
                    key: 'merge' as const,
                    label: 'Merge',
                    icon: () => null,
                    run: onAction,
                    disabledReason: 'Blocked',
                  },
                  {
                    key: 'convert-to-draft' as const,
                    label: 'Convert',
                    icon: () => null,
                    run: onAction,
                  },
                  {
                    key: 'close' as const,
                    label: 'Close',
                    icon: () => null,
                    run: onAction,
                  },
                ],
        primary: () => undefined,
        secondary: () => [],
        pending: () => false,
        mergeResult: () => undefined,
        mergeWhenReadyResult: () => undefined,
        retryMergeStatus: async () => undefined,
        mergeWithMethod: async () => {},
        setMergeWhenReady: async () => {},
      };
      mocks.fileMenu.mockClear();
      const dispose = createRoot((dispose) => {
        createComponent(PrFileMenu, {
          detail: () => ({
            id: page.id,
            prRef: page.prRef,
            pullRequest: page.pullRequest,
            headBranch: page.headBranch,
          }),
          actions,
          onAskMacro,
        });
        return dispose;
      });
      try {
        const menu = mocks.fileMenu.mock.lastCall?.[0];
        if (!menu) throw new Error('Missing title menu');
        const ops = menu.ops.filter((op) => 'label' in op);
        expect(ops[0].id).toBe('pr-ask-macro');
        const original = {
          entity: [
            ...ops
              .filter(
                (op) =>
                  op.id === 'pr-ask-macro' || op.id?.startsWith('pr-lifecycle-')
              )
              .map((op) => ({ ...op, id: op.id ?? '' })),
            { id: 'unrelated', label: 'Other entity' },
          ],
          sender: [{ id: 'sender', label: 'Sender' }],
          sharing: [{ id: 'sharing', label: 'Sharing' }],
          macro: [{ id: 'favorite', label: 'Favorite' }],
          notifications: [],
          file: [],
          delete: [],
        };
        const groups = menu.mobileActionGroups?.(original);
        if (!groups) throw new Error('Missing mobile groups');
        const sections = getSplitFileMenuActionSections(groups);
        expect(
          sections.map(({ key, actions }) => [key, actions.map((op) => op.id)])
        ).toEqual([
          [
            'entity-0',
            scenario === 'closed'
              ? ['pr-lifecycle-reopen']
              : scenario === 'draft'
                ? ['pr-lifecycle-ready-for-review', 'pr-lifecycle-close']
                : ['pr-lifecycle-convert-to-draft', 'pr-lifecycle-close'],
          ],
          ['entity-1', ['pr-ask-macro']],
          ['entity-2', ['unrelated']],
          ['sender', ['sender']],
          ['sharing', ['sharing']],
          ['macro', ['favorite']],
        ]);
        expect(groups.sender).toBe(original.sender);
        expect(groups.sharing).toBe(original.sharing);
        expect(groups.macro).toBe(original.macro);
        await sections[0].actions[0]?.action?.();
        expect(onAction).toHaveBeenCalledTimes(1);
        await sections[1].actions[0]?.action?.();
        expect(onAskMacro).toHaveBeenCalledTimes(1);
      } finally {
        dispose();
      }
    }
  );

  it.each([
    ['draft', 'strip'],
    ['closed', 'strip'],
    ['draft', 'details'],
    ['closed', 'details'],
  ] as const)(
    'rechecks permission and pending state before changing a %s PR through %s',
    (scenario, surface) => {
      const source = createSamplePrPage(scenario);
      const onAction = vi.fn();
      const [allowed, setAllowed] = createSignal(false);
      const [pending, setPending] = createSignal(false);
      const changeState = vi.fn(async (key: PrActionKey) => {
        await source.actions.changeState.run?.(key);
      });
      const container = document.createElement('div');
      document.body.append(container);
      const dispose = render(
        () =>
          createComponent(PrPageProvider, {
            value: {
              ...source,
              actions: {
                ...source.actions,
                pending,
                changeState: {
                  ...source.actions.changeState,
                  availableFor: (key) =>
                    allowed() && source.actions.changeState.availableFor(key),
                  run: changeState,
                },
              },
            },
            get children() {
              if (surface === 'details') {
                return createComponent(PrDetailsActions, {
                  get page() {
                    const page = source.page();
                    if (!page) throw new Error('Missing sample page');
                    return page;
                  },
                  onAction,
                });
              }
              return createComponent(PrSlimBar, {
                get page() {
                  return source.page();
                },
                scrolled: true,
                changesVisible: false,
                onScrollToTop: () => {},
              });
            },
          }),
        container
      );
      try {
        const action = () =>
          container.querySelector<HTMLButtonElement>(
            'button:not([aria-label])'
          );
        expect(action()).toBeNull();
        setAllowed(true);
        const staleAction = action();
        if (!staleAction) throw new Error('Missing lifecycle action');
        setPending(true);
        expect(staleAction.disabled).toBe(true);
        staleAction.click();
        expect(changeState).not.toHaveBeenCalled();
        setPending(false);
        setAllowed(false);
        staleAction.click();
        expect(changeState).not.toHaveBeenCalled();
        setAllowed(true);
        action()?.click();
        expect(changeState).toHaveBeenCalledExactlyOnceWith(
          scenario === 'draft' ? 'ready-for-review' : 'reopen'
        );
        expect(source.page()?.pullRequest.status).toBe('open');
        expect(source.page()?.pullRequest.draft).toBe(false);
        expect(onAction).toHaveBeenCalledTimes(surface === 'details' ? 1 : 0);
      } finally {
        dispose();
        container.remove();
      }
    }
  );
});
describe('PR strip scroll to top', () => {
  it.each([false, true])(
    'scrolls the owning page without intercepting tab selection (reduced: %s)',
    (reduced) => {
      const container = document.createElement('div');
      document.body.append(container);
      const scroll = vi.fn();
      mocks.openChanges.mockClear();
      let scroller: HTMLDivElement | undefined;
      vi.stubGlobal('matchMedia', (media: string) => ({
        media,
        matches: media === '(prefers-reduced-motion: reduce)' && reduced,
        onchange: null,
        addListener: vi.fn(),
        removeListener: vi.fn(),
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        dispatchEvent: () => true,
      }));
      const dispose = render(() => {
        const source = createSamplePrPage();
        const page = source.page();
        if (!page) throw new Error('Missing sample page');
        return createComponent(PrPageProvider, {
          value: source,
          get children() {
            return createComponent(PrPageContent, {
              tab: 'overview',
              page,
              header: document.createElement('header'),
              children: null,
              scrollerRef: (element) => {
                scroller = element;
              },
              tabs: (scrolled, onScrollToTop) =>
                createComponent(PrSlimBar, {
                  page,
                  get scrolled() {
                    return scrolled();
                  },
                  changesVisible: false,
                  onScrollToTop,
                }),
            });
          },
        });
      }, container);
      try {
        if (!scroller) throw new Error('Missing page scroller');
        Object.defineProperty(scroller, 'scrollTo', {
          configurable: true,
          value: scroll,
        });
        scroller.scrollTop = 240;
        scroller.dispatchEvent(new Event('scroll'));
        const buttons = [...container.querySelectorAll('button')];
        expect(buttons[0]?.getAttribute('aria-label')).toBe('Scroll to top');
        buttons[0].click();
        expect(scroll).toHaveBeenCalledExactlyOnceWith({
          top: 0,
          behavior: reduced ? 'instant' : 'smooth',
        });
        const changes = container.querySelector<HTMLInputElement>(
          'input[value="changes"]'
        );
        if (!changes) throw new Error('Missing Changes tab');
        changes.click();
        expect(mocks.openChanges).toHaveBeenCalledTimes(1);
        expect(scroll).toHaveBeenCalledTimes(1);
      } finally {
        dispose();
        container.remove();
        vi.unstubAllGlobals();
      }
    }
  );
});

describe('phone PR drawer navigation', () => {
  it('restores the linked-session list, open, link picker, and guarded unlink through the live content', () => {
    mocks.sessionUrl.mockClear();
    mocks.sessionOpen.mockClear();
    mocks.linkSession.mockClear();
    mocks.unlinkSession.mockClear();
    const container = document.createElement('div');
    document.body.append(container);
    const onOpen = vi.fn();
    const url = 'https://github.com/org/repo/pull/7';
    const dispose = render(
      () =>
        createComponent(PrAgentSessionsContent, {
          url,
          prStatus: 'success',
          onOpen,
          children: (headerAction, content) => [headerAction, content],
        }),
      container
    );
    try {
      expect(mocks.sessionUrl).toHaveBeenCalledExactlyOnceWith(url);
      const open = [...container.querySelectorAll('button')].find((button) =>
        button.textContent?.includes('Session one')
      );
      if (!open) throw new Error('Missing linked session');
      open.click();
      expect(onOpen).toHaveBeenCalledTimes(1);
      expect(mocks.sessionOpen).toHaveBeenCalledWith(
        { type: 'agent', id: 'session-1' },
        false
      );
      const unlink = container.querySelector<HTMLButtonElement>(
        'button[aria-label="Unlink Session one"]'
      );
      if (!unlink) throw new Error('Missing guarded unlink');
      unlink.click();
      expect(mocks.unlinkSession).toHaveBeenCalledWith(
        { sessionId: 'session-1', url },
        expect.any(Object)
      );
      const picker = container.querySelector<HTMLButtonElement>(
        'button[aria-label="Link agent session"]'
      );
      if (!picker) throw new Error('Missing link picker');
      expect(picker.disabled).toBe(false);
    } finally {
      dispose();
      container.remove();
    }
  });

  it('does not offer unlink for an agent-owned PR link', () => {
    const previous = mocks.sessionLinks.data[0].source;
    mocks.sessionLinks.data[0].source = 'agent';
    const container = document.createElement('div');
    const dispose = render(
      () =>
        createComponent(PrAgentSessionsContent, {
          url: 'https://github.com/org/repo/pull/7',
          prStatus: 'success',
          children: (headerAction, content) => [headerAction, content],
        }),
      container
    );
    try {
      expect(
        container.querySelector('button[aria-label^="Unlink"]')
      ).toBeNull();
    } finally {
      dispose();
      mocks.sessionLinks.data[0].source = previous;
    }
  });
  it.each([false, true])(
    'navigates Details to checks and back without stacking a second drawer (empty: %s)',
    (empty) => {
      vi.stubGlobal(
        'ResizeObserver',
        class {
          observe() {}
          unobserve() {}
          disconnect() {}
        }
      );
      const source = createSamplePrPage('author-ready');
      const sample = source.page();
      if (!sample) throw new Error('Missing sample');
      const page = {
        ...sample,
        pullRequest: {
          ...sample.pullRequest,
          checks: empty ? [] : sample.pullRequest.checks,
        },
      };
      const onOpenChange = vi.fn();
      const container = document.createElement('div');
      document.body.append(container);
      const dispose = render(
        () =>
          createComponent(PrPageProvider, {
            value: source,
            get children() {
              return createComponent(PrDetailsDrawer, {
                open: true,
                page,
                onOpenChange,
                onTask: () => {},
                agentSessions: (children, onOpen) =>
                  createComponent(PrAgentSessionsContent, {
                    url: 'https://github.com/org/repo/pull/7',
                    prStatus: 'success',
                    onOpen,
                    children,
                  }),
              });
            },
          }),
        container
      );
      try {
        const first = document.querySelector('[role="dialog"]');
        expect(first?.textContent).toContain('Agent sessions');
        expect(first?.textContent).toContain('Session one');
        const scrim = document.querySelector(
          '[data-corvu-drawer-overlay], [data-corvu-dialog-overlay]'
        );
        expect(scrim).toBeInstanceOf(HTMLElement);
        expect(first?.querySelector('[aria-label="Merge"]')).not.toBeNull();
        expect(first?.textContent).not.toContain('Convert to draft');
        expect(first?.textContent).not.toContain('Close');
        expect(first?.textContent).not.toContain('Ask Macro');
        const viewAll = [...(first?.querySelectorAll('button') ?? [])].find(
          (button) => button.textContent?.trim() === 'View all checks'
        );
        if (!viewAll) throw new Error('Missing View all checks');
        viewAll.click();
        expect(document.querySelectorAll('[role="dialog"]')).toHaveLength(1);
        expect(
          document.querySelector(
            '[data-corvu-drawer-overlay], [data-corvu-dialog-overlay]'
          )
        ).toBe(scrim);
        expect(
          document
            .querySelector('[role="dialog"]')
            ?.querySelectorAll(
              'section[role="group"] a, section[role="group"] [tabindex="-1"]'
            ).length
        ).toBe(empty ? 0 : (sample.pullRequest.checks?.length ?? 0));
        const back = document.querySelector<HTMLButtonElement>(
          'button[aria-label="Back to Details"]'
        );
        if (!back) throw new Error('Missing Back to Details');
        back.click();
        expect(document.querySelectorAll('[role="dialog"]')).toHaveLength(1);
        expect(document.querySelector('input[value="passed"]')).toBeNull();
        expect(
          [...document.querySelectorAll('[role="dialog"] button')].some(
            (button) => button.textContent?.trim() === 'View all checks'
          )
        ).toBe(true);
        expect(onOpenChange).not.toHaveBeenCalledWith(false);
        const session = [
          ...(document
            .querySelector('[role="dialog"]')
            ?.querySelectorAll('button') ?? []),
        ].find((button) => button.textContent?.includes('Session one'));
        if (!session) throw new Error('Missing phone session action');
        session.click();
        expect(onOpenChange).toHaveBeenCalledWith(false);
      } finally {
        dispose();
        container.remove();
        vi.unstubAllGlobals();
      }
    }
  );
  it('copies each branch from its whole phone drawer row', () => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    const source = createSamplePrPage();
    const page = source.page();
    if (!page) throw new Error('Missing sample');
    const container = document.createElement('div');
    document.body.append(container);
    mocks.copyText.mockClear();
    const dispose = render(
      () =>
        createComponent(MobileDrawer, {
          open: true,
          get children() {
            return createComponent(MobileDrawer.Portal, {
              get children() {
                return createComponent(MobileDrawer.Content, {
                  get children() {
                    return createComponent(PrBranchSheetContent, { page });
                  },
                });
              },
            });
          },
        }),
      container
    );
    try {
      const rows = [
        ...document.querySelectorAll<HTMLButtonElement>(
          '[role="dialog"] button'
        ),
      ];
      expect(rows).toHaveLength(2);
      rows[0].click();
      rows[1].click();
      expect(mocks.copyText.mock.calls.map(([text]) => text)).toEqual([
        page.headBranch,
        page.baseBranch,
      ]);
    } finally {
      dispose();
      container.remove();
      vi.unstubAllGlobals();
    }
  });
});

describe('M2 actions and Trial D accessibility', () => {
  it('guards merge-when-ready changes without merging the pull request', () => {
    const source = createSamplePrPage('author-ready');
    const [allowed, setAllowed] = createSignal(true);
    const [pending, setPending] = createSignal(false);
    const run = vi.fn(source.actions.mergeWhenReady.run);
    const container = document.createElement('div');
    document.body.append(container);
    const dispose = render(
      () =>
        createComponent(PrPageProvider, {
          value: {
            ...source,
            actions: {
              ...source.actions,
              pending,
              mergeWhenReady: { available: allowed, run },
            },
          },
          get children() {
            return createComponent(PrMergeBox, {
              get page() {
                const page = source.page();
                if (!page) throw new Error('Missing sample');
                return page;
              },
            });
          },
        }),
      container
    );
    try {
      const toggle = container.querySelector<HTMLElement>(
        '[data-slot="card-footer"] [role="switch"]'
      );
      if (!toggle) throw new Error('Missing merge-when-ready control');
      toggle.click();
      expect(run).toHaveBeenCalledExactlyOnceWith(true);
      expect(source.page()?.mergeWhenReady).toBe(true);
      expect(source.page()?.pullRequest.status).toBe('open');
      setPending(true);
      toggle.click();
      expect(run).toHaveBeenCalledTimes(1);
      setPending(false);
      setAllowed(false);
      toggle.click();
      expect(run).toHaveBeenCalledTimes(1);
    } finally {
      dispose();
      container.remove();
    }
  });
  it('summarizes completed checks without failures and opens their full dialog', () => {
    const container = document.createElement('div');
    document.body.append(container);
    const source = createSamplePrPage('author-ready');
    const sample = source.page();
    if (!sample) throw new Error('Missing sample');
    const passed = sample.pullRequest.checks ?? [];
    const [checks, setChecks] = createSignal(passed);
    const dispose = render(
      () =>
        createComponent(PrPageProvider, {
          value: source,
          get children() {
            return createComponent(PrMergeBox, {
              get page() {
                return {
                  ...sample,
                  pullRequest: { ...sample.pullRequest, checks: checks() },
                };
              },
            });
          },
        }),
      container
    );
    try {
      const summary = container.querySelector('button[aria-haspopup="dialog"]');
      expect(summary).toBeInstanceOf(HTMLButtonElement);
      expect(
        container.querySelector('[data-slot="card-body"]')?.textContent
      ).not.toContain(passed[0].name);
      for (const check of [
        {
          id: 803,
          name: 'Skipped',
          status: 'completed',
          conclusion: 'skipped',
        },
        {
          id: 804,
          name: 'Neutral',
          status: 'completed',
          conclusion: 'neutral',
        },
        { id: 805, name: 'Unknown', status: 'completed' },
      ]) {
        setChecks([...passed, check]);
        expect(
          container.querySelector('button[aria-haspopup="dialog"]')
        ).toBeInstanceOf(HTMLButtonElement);
        expect(
          container.querySelector('[data-slot="card-body"]')?.textContent
        ).not.toContain(passed[0].name);
      }
      for (const check of [
        {
          id: 801,
          name: 'Failure',
          status: 'completed',
          conclusion: 'failure',
        },
        { id: 802, name: 'Running', status: 'in_progress' },
        { id: 806, name: 'Queued', status: 'queued' },
      ]) {
        setChecks([...passed, check]);
        expect(
          container.querySelector('[data-slot="card-body"]')?.textContent
        ).toContain(passed[0].name);
      }
      setChecks([]);
      expect(container.querySelector('[data-slot="card-body"]')).toBeNull();
      setChecks([
        ...passed,
        {
          id: 803,
          name: 'Skipped',
          status: 'completed',
          conclusion: 'skipped',
        },
        {
          id: 804,
          name: 'Neutral',
          status: 'completed',
          conclusion: 'neutral',
        },
      ]);
      const control = container.querySelector('button[aria-haspopup="dialog"]');
      if (!(control instanceof HTMLButtonElement))
        throw new Error('Missing checks summary');
      control.focus();
      expect(document.activeElement).toBe(control);
      control.click();
      expect(
        document
          .querySelector('[role="dialog"]')
          ?.querySelectorAll(
            'section[role="group"] a, section[role="group"] [tabindex="-1"]'
          )
      ).toHaveLength(passed.length + 2);
      expect(
        document
          .querySelector('[role="group"][aria-label="Other"]')
          ?.querySelectorAll('a, [tabindex="-1"]')
      ).toHaveLength(passed.length + 2);
    } finally {
      dispose();
      container.remove();
    }
  });
  it.each(['reviewer-waiting', 'author-draft'] as const)(
    'dispatches the %s header action and opens C1',
    (scenario) => {
      const container = document.createElement('div');
      document.body.append(container);
      const source = createSamplePrPage(scenario);
      mocks.openChanges.mockClear();
      const dispose = render(
        () =>
          createComponent(PrPageProvider, {
            value: source,
            get children() {
              return createComponent(PrMergeBox, {
                get page() {
                  const page = source.page();
                  if (!page) throw new Error('Missing sample');
                  return page;
                },
              });
            },
          }),
        container
      );
      try {
        const action = container.querySelector(
          '[data-slot="card-header"] button'
        );
        if (!(action instanceof HTMLButtonElement))
          throw new Error('Missing header action');
        action.click();
        if (scenario === 'reviewer-waiting')
          expect(mocks.openChanges).toHaveBeenCalledOnce();
        else expect(source.page()?.pullRequest.draft).toBe(false);
        const merge = container.querySelector(
          '[data-slot="card-footer"] button'
        );
        if (!(merge instanceof HTMLButtonElement))
          throw new Error('Missing merge button');
        expect(merge.disabled).toBe(scenario === 'reviewer-waiting');
        const checks = container.querySelector(
          '[data-slot="card-body"] button'
        );
        if (!(checks instanceof HTMLButtonElement))
          throw new Error('Missing checks action');
        checks.click();
        expect(document.querySelector('[role="dialog"]')).not.toBeNull();
      } finally {
        dispose();
        container.remove();
      }
    }
  );

  it('exposes sorted reviewer states to keyboard and accessibility without separate row actions', () => {
    const container = document.createElement('div');
    document.body.append(container);
    const sample = createSamplePrPage().page();
    if (!sample) throw new Error('Missing sample');
    const page = {
      ...sample,
      reviewers: [
        {
          githubUserId: '102',
          login: 'example-approved',
          state: 'approved' as const,
        },
        {
          githubUserId: '101',
          login: 'example-requester',
          state: 'changes_requested' as const,
        },
      ],
    };
    const dispose = render(
      () => createComponent(PrReviewerSection, { page }),
      container
    );
    try {
      const rows = container.querySelectorAll('li');
      expect([...rows].map((row) => row.getAttribute('aria-label'))).toEqual([
        'example-requester, Changes requested',
        'example-approved, Approved',
      ]);
      rows[0].focus();
      expect(document.activeElement).toBe(rows[0]);
      expect(rows[0].querySelector('button')).toBeNull();
      expect(rows[0].querySelector('[aria-hidden="true"]')).not.toBeNull();
    } finally {
      dispose();
      container.remove();
    }
  });
});

describe('phone Overview in-flow merge Card', () => {
  it('attaches the full Card after content and transfers bottom inset ownership after merging', async () => {
    const source = createSamplePrPage('author-ready');
    const container = document.createElement('div');
    const dispose = render(
      () =>
        createComponent(PrPageProvider, {
          value: source,
          get children() {
            const controller = createPrMobilePager({
              active: () => 'overview',
              enabled: () => true,
              select: () => {},
            });
            return createComponent(PrPagePager, {
              controller,
              blocked: () => false,
              header: document.createElement('header'),
              tabs: () => document.createElement('nav'),
              get page() {
                return source.page();
              },
              overviewInsetInside: () =>
                source.page()?.pullRequest.status === 'open',
              get overview() {
                return createComponent(Dynamic, {
                  component: 'div',
                  class: 'flex flex-1 flex-col',
                  get children() {
                    const page = source.page();
                    return [
                      createComponent(Dynamic, {
                        component: 'div',
                        class: 'px-(--mobile-chrome-gutter)',
                        get children() {
                          return document.createTextNode('Discussion');
                        },
                      }),
                      createComponent(Dynamic, {
                        component: 'div',
                        class: 'mt-auto',
                        get children() {
                          return page
                            ? createComponent(PrMergeBox, { page, phone: true })
                            : null;
                        },
                      }),
                    ];
                  },
                });
              },
              changes: document.createElement('div'),
            });
          },
        }),
      container
    );
    try {
      const body = container.querySelector(
        '[style*="--pr-page-height"] [style*="min-height"]'
      );
      const card = body?.querySelector('[data-slot="card"]');
      expect(body?.classList.contains('flex')).toBe(true);
      expect(body?.className).not.toContain(
        'pb-[var(--mobile-content-inset-bottom'
      );
      expect(card?.closest('.mt-auto')).not.toBeNull();
      expect(card?.className).toContain('rounded-none');
      expect(card?.className).toContain(
        'pb-[var(--mobile-content-inset-bottom'
      );
      expect(
        card?.querySelector(
          '[data-slot="card-footer"] button[aria-label="Merge"]'
        )
      ).not.toBeNull();
      expect(card?.querySelector('.bg-inset')).not.toBeNull();
      const merge = card?.querySelector<HTMLButtonElement>(
        'button[aria-label="Merge"]'
      );
      if (!merge) throw new Error('Missing merge control');
      expect(merge.disabled).toBe(false);
      await source.actions.changeState.run?.('merge');
      expect(source.page()?.pullRequest.status).toBe('merged');
      expect(body?.querySelector('[data-slot="card"]')).toBeNull();
      expect(body?.className).toContain(
        'pb-[var(--mobile-content-inset-bottom'
      );
    } finally {
      dispose();
    }
  });

  it.each(['closed', 'error'] as const)(
    'keeps the native bottom inset outside the Card in %s',
    (scenario) => {
      const container = document.createElement('div');
      const controller = createPrMobilePager({
        active: () => 'overview',
        enabled: () => true,
        select: () => {},
      });
      const dispose = render(
        () =>
          createComponent(PrPagePager, {
            controller,
            blocked: () => false,
            header: document.createElement('header'),
            tabs: () => document.createElement('nav'),
            overviewInsetInside: () => false,
            overview: document.createTextNode(scenario),
            changes: document.createElement('div'),
          }),
        container
      );
      try {
        const overview = container.querySelector(
          '[style*="--pr-page-height"] [style*="min-height"]'
        );
        expect(overview?.textContent).toContain(scenario);
        expect(overview?.className).toContain(
          'pb-[var(--mobile-content-inset-bottom'
        );
        expect(overview?.querySelector('[data-slot="card"]')).toBeNull();
      } finally {
        dispose();
      }
    }
  );

  it('puts the loading Card at the flex column end and reserves the inset inside it', () => {
    const container = document.createElement('div');
    const dispose = render(
      () => createComponent(PrOverviewSkeleton, { phone: true }),
      container
    );
    try {
      const root = container.querySelector('[role="status"]');
      const card = root?.querySelector('[data-slot="card"]');
      expect(root?.classList.contains('flex')).toBe(true);
      expect(card?.closest('.mt-auto')).not.toBeNull();
      expect(card?.className).toContain('rounded-none');
      expect(card?.className).toContain(
        'pb-[var(--mobile-content-inset-bottom'
      );
    } finally {
      dispose();
    }
  });
});
