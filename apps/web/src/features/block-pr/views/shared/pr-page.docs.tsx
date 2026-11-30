import { createBrowserChangesActions } from '@app/features/changes/browser-host';
import { ChangesProvider, useChanges } from '@app/features/changes/changes';
import { defineDoc } from '@app/features/ui-gallery/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Layer, Tabs } from '@ui';
import { createMemo, createSignal, For, type JSX } from 'solid-js';
import { PrPageProvider } from '../../context/pr-page-context';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import { summarizeChecks } from '../../data/checks';
import {
  createSamplePrPage,
  type PrSampleScenario,
  samplePrPage,
} from '../../data/pr-page-samples';
import { PrChecksDialog } from '../../pr-checks-dialog';
import { prPageTimeline } from '../../primitives/pr-page-timeline';
import { PrReviewIsland } from '../pr-review-island';
import { PrSlimBar } from '../pr-slim-bar';
import { PrBranchPopover } from './pr-branch';
import { PrChangesView } from './pr-changes';
import { PrChangesSkeleton } from './pr-changes-skeleton';
import { PrChecksList, PrDetailsColumn } from './pr-details';
import { PrDetailsActions } from './pr-details-actions';
import { PrPhoneReviewIslandContent } from './pr-file-navigation';
import {
  PrMetadataPills,
  PrStackPill,
  PrStatusFade,
  PrTitleRow,
  prStatusFadeStyle,
} from './pr-header';
import { PrMergeBox } from './pr-merge-box';
import { PrPageContent } from './pr-page-content';
import { createPrMobilePager, PrPagePager } from './pr-page-pager';
import { PrReviewerSection } from './pr-reviewers';
import { PrTabs, usePrTabSelection } from './pr-tabs';
import { PrDescription, PrTimeline } from './pr-timeline';

type PageChange = (page: PrPageReadModel) => PrPageReadModel;

/** Each preview owns a development-only source and an inert Changes host. */
function SamplePreview(props: {
  scenario?: PrSampleScenario;
  change?: PageChange;
  reviewWrites?: boolean;
  omittedPatches?: 'none' | 'partial' | 'all';
  children: (page: () => PrPageReadModel) => JSX.Element;
}) {
  const source = createSamplePrPage(props.scenario ?? 'open');
  const { copyText } = createBrowserChangesActions();
  const changesSource = {
    ...source.changesSource,
    summary: () => {
      const summary = source.changesSource.summary();
      if (
        !summary?.changeset ||
        !props.omittedPatches ||
        props.omittedPatches === 'none'
      )
        return summary;
      return {
        ...summary,
        changeset: {
          ...summary.changeset,
          truncated: true,
          files: summary.changeset.files.map((file, index) => ({
            ...file,
            patchOmitted: props.omittedPatches === 'all' || index === 0,
          })),
        },
      };
    },
  };
  const page = createMemo(() => {
    const current = source.page();
    if (!current) throw new Error('PR gallery requires a sample page');
    const modified = {
      ...(props.change ? props.change(current) : current),
      changes: changesSource,
    };
    return props.reviewWrites === false
      ? { ...modified, viewedFiles: undefined }
      : modified;
  });
  const storage = {
    getItem: (_key: string) => null,
    setItem: (_key: string, _value: string) => undefined,
    removeItem: (_key: string) => undefined,
  };
  return (
    <PrPageProvider
      value={{
        ...source,
        page,
        changesSource,
        actions:
          props.reviewWrites === false
            ? {
                ...source.actions,
                markViewed: {
                  ...source.actions.markViewed,
                  available: () => false,
                },
                submitReview: {
                  ...source.actions.submitReview,
                  available: () => false,
                },
              }
            : source.actions,
      }}
    >
      <ChangesProvider
        context={{
          source: changesSource,
          host: {
            scopeKey: () => undefined,
            pullRequestUrl: () => undefined,
            openExternal: () => undefined,
            copyText,
            notify: () => undefined,
          },
        }}
        storage={storage}
      >
        <Layer depth={1}>{props.children(page)}</Layer>
      </ChangesProvider>
    </PrPageProvider>
  );
}

const SAMPLE_CHECKS = samplePrPage().pullRequest.checks ?? [];
const CHECKS_CASES = [
  { title: 'None', checks: [] },
  { title: 'Passing', checks: SAMPLE_CHECKS.slice(0, 3) },
  {
    title: 'Pending first, then passing and skipped',
    checks: [
      ...SAMPLE_CHECKS.slice(0, 2),
      { id: 81, name: 'Queued integration', status: 'queued' },
      {
        id: 82,
        name: 'Skipped job',
        status: 'completed',
        conclusion: 'skipped',
      },
    ],
  },
  {
    title: 'Failing',
    checks: [
      {
        id: 83,
        name: 'Integration',
        status: 'completed',
        conclusion: 'failure',
      },
      ...SAMPLE_CHECKS.slice(1, 3),
    ],
  },
  { title: 'Many: five rows and View all', checks: SAMPLE_CHECKS },
] satisfies { title: string; checks: typeof SAMPLE_CHECKS }[];

function withChecks(checks: typeof SAMPLE_CHECKS): PageChange {
  return (page) => ({
    ...page,
    checks: summarizeChecks(checks),
    pullRequest: { ...page.pullRequest, checks },
  });
}

// #region demo:checks
function ChecksDemo() {
  return (
    <div class="grid w-full gap-4 md:grid-cols-2">
      <For each={CHECKS_CASES}>
        {(item) => (
          <SamplePreview change={withChecks(item.checks)}>
            {(page) => (
              <div class="min-w-0 rounded-lg border border-edge-frame p-3">
                <h3 class="mb-2 text-sm font-medium">{item.title}</h3>
                <PrChecksList page={page()} />
              </div>
            )}
          </SamplePreview>
        )}
      </For>
    </div>
  );
}
// #endregion

// #region demo:checks-dialog
function ChecksDialogDemo() {
  const now = Date.now();
  const mixed = [
    'e2e / chrome',
    'e2e / safari',
    'integration',
    'deploy preview',
    'lint',
    'typecheck',
    'unit tests',
    'build',
    'format',
    'schema',
    'conventions',
    'security',
  ].map((name, index) => ({
    id: 200 + index,
    name,
    status: index === 2 || index === 3 ? 'in_progress' : 'completed',
    conclusion: index < 2 ? 'failure' : index > 3 ? 'success' : undefined,
    startedAt: new Date(now - (index + 1) * 60_000).toISOString(),
    completedAt:
      index === 2 || index === 3 ? undefined : new Date(now).toISOString(),
    url: `https://github.com/example-org/example-repo/actions/runs/${200 + index}`,
  }));
  const cases = [
    { title: 'C1: 2 failing, 2 running, 8 passed', checks: mixed },
    { title: 'No checks / every empty filter', checks: [] },
    {
      title: 'All passed / empty failing and running filters',
      checks: mixed.slice(4),
    },
    {
      title: 'Missing duration and run URL',
      checks: mixed.slice(0, 4).map(({ id, name, status, conclusion }) => ({
        id,
        name,
        status,
        conclusion,
      })),
    },
    {
      title: 'Neutral completed checks are not passes',
      checks: [
        {
          id: 250,
          name: 'Skipped job',
          status: 'completed',
          conclusion: 'skipped',
        },
      ],
    },
  ];
  return (
    <div class="flex flex-wrap gap-3">
      <For each={cases}>
        {(item) => {
          const [open, setOpen] = createSignal(false);
          let trigger: HTMLButtonElement | undefined;
          return (
            <SamplePreview change={withChecks(item.checks)}>
              {(page) => (
                <>
                  <Button
                    ref={(element) => {
                      trigger = element;
                    }}
                    size="sm"
                    variant="secondary"
                    onClick={() => setOpen(true)}
                  >
                    {item.title}
                  </Button>
                  <PrChecksDialog
                    page={page()}
                    open={open()}
                    onOpenChange={setOpen}
                    returnFocus={trigger}
                  />
                </>
              )}
            </SamplePreview>
          );
        }}
      </For>
    </div>
  );
}
// #endregion

const MERGE_CASES: {
  title: string;
  scenario: PrSampleScenario;
  change?: PageChange;
}[] = [
  {
    title: 'Author: ready / all checks passed summary',
    scenario: 'author-ready',
  },
  { title: 'Author: checks pending', scenario: 'author-merge' },
  { title: 'Author: failed checks', scenario: 'author-failing' },
  { title: 'Author: waiting for review', scenario: 'author-waiting' },
  { title: 'Reviewer: ready', scenario: 'reviewer-ready' },
  { title: 'Reviewer: checks pending', scenario: 'reviewer-merge' },
  { title: 'Reviewer: failed checks', scenario: 'reviewer-failing' },
  { title: 'Reviewer: waiting for own review', scenario: 'reviewer-waiting' },
  { title: 'Author: changes requested', scenario: 'author-changes-requested' },
  {
    title: 'Reviewer: requested changes',
    scenario: 'reviewer-changes-requested',
  },
  { title: 'Author: conflicts', scenario: 'author-conflicts' },
  { title: 'Reviewer: conflicts', scenario: 'reviewer-conflicts' },
  { title: 'Author: draft', scenario: 'author-draft' },
  { title: 'Reviewer: draft', scenario: 'reviewer-draft' },
  {
    title: 'Missing conflict paths / approval requirements',
    scenario: 'author-conflicts',
    change: (page) => ({
      ...page,
      conflictingFiles: undefined,
      requiredApprovals: undefined,
    }),
  },
  { title: 'No checks', scenario: 'author-ready', change: withChecks([]) },
  {
    title: 'Passed, skipped and neutral checks use the summary',
    scenario: 'author-ready',
    change: withChecks([
      ...SAMPLE_CHECKS.slice(0, 2),
      {
        id: 260,
        name: 'Skipped job',
        status: 'completed',
        conclusion: 'skipped',
      },
      {
        id: 261,
        name: 'Neutral job',
        status: 'completed',
        conclusion: 'neutral',
      },
    ]),
  },
  {
    title: 'Unassociated viewer uses author layout',
    scenario: 'author-waiting',
    change: (page) => ({
      ...page,
      viewerIsAuthor: false,
      viewerGithubUserId: undefined,
      viewerIsReviewer: undefined,
    }),
  },
  {
    title: 'Unknown mergeability',
    scenario: 'author-ready',
    change: (page) => ({ ...page, mergeState: 'unknown' }),
  },
  { title: 'Draft', scenario: 'draft' },
  { title: 'Merged', scenario: 'merged' },
  { title: 'Closed', scenario: 'closed' },
];

// #region demo:merge
function MergeDemo() {
  return (
    <div class="grid w-full gap-4 md:grid-cols-2">
      <For each={MERGE_CASES}>
        {(item) => (
          <SamplePreview scenario={item.scenario} change={item.change}>
            {(page) => (
              <div class="flex min-w-0 flex-col gap-3 rounded-lg bg-panel p-3">
                <h3 class="text-sm font-medium">{item.title}</h3>
                <PrMergeBox page={page()} />
              </div>
            )}
          </SamplePreview>
        )}
      </For>
    </div>
  );
}
// #endregion

const STATUS_CASES: { title: string; scenario: PrSampleScenario }[] = [
  { title: 'Ready to merge', scenario: 'author-ready' },
  { title: 'Open', scenario: 'open' },
  { title: 'Changes requested', scenario: 'changes-requested' },
  { title: 'Checks failing', scenario: 'failing-checks' },
  { title: 'Draft', scenario: 'draft' },
  { title: 'Merged', scenario: 'merged' },
  { title: 'Closed', scenario: 'closed' },
];

// #region demo:status
function StatusDemo() {
  return (
    <div class="grid w-full gap-4 md:grid-cols-2">
      <For each={STATUS_CASES}>
        {(item) => (
          <SamplePreview scenario={item.scenario}>
            {(page) => {
              let scroller: HTMLDivElement | undefined;
              return (
                <div class="min-w-0 rounded-lg border border-edge-frame">
                  <Button
                    size="sm"
                    variant="ghost"
                    class="m-2"
                    onClick={() =>
                      scroller?.scrollTo({
                        top: scroller.scrollTop > 0 ? 0 : scroller.scrollHeight,
                        behavior: 'instant',
                      })
                    }
                  >
                    {item.title}: toggle page tint / pinned strip
                  </Button>
                  <div class="flex h-[32rem] flex-col overflow-hidden @container/pr-page">
                    <PrPageContent
                      tab="overview"
                      page={page()}
                      scrollerRef={(element) => {
                        scroller = element;
                      }}
                      header={
                        <div class="px-4 py-5">
                          <PrTitleRow
                            page={page()}
                            onChecks={() => undefined}
                          />
                        </div>
                      }
                      tabs={(scrolled, onScrollToTop) => (
                        <PrSlimBar
                          page={page()}
                          scrolled={scrolled()}
                          onScrollToTop={onScrollToTop}
                          changesVisible={false}
                        />
                      )}
                    >
                      <div class="flex min-h-[36rem] flex-col gap-4 px-6 pb-6">
                        <PrDescription page={page()} />
                        <div class="grid gap-6 @min-[1224px]/pr-page:grid-cols-[minmax(0,1fr)_360px]">
                          <PrMergeBox page={page()} />
                          <PrDetailsColumn
                            page={page()}
                            onFile={() => undefined}
                            onTask={() => undefined}
                          />
                        </div>
                      </div>
                    </PrPageContent>
                  </div>
                </div>
              );
            }}
          </SamplePreview>
        )}
      </For>
    </div>
  );
}
// #endregion

// #region demo:branches
function BranchesDemo() {
  return (
    <div class="flex w-full flex-col gap-4">
      <SamplePreview>
        {(page) => (
          <div class="min-w-0 rounded-lg border border-edge-frame p-4">
            <h3 class="mb-3 text-sm">Default base: copy-only head branch</h3>
            <PrMetadataPills
              page={page()}
              branch={<PrBranchPopover page={page()} />}
              stack={<PrStackPill page={page()} />}
              onTask={() => undefined}
            />
          </div>
        )}
      </SamplePreview>
      <SamplePreview
        change={(page) => ({
          ...page,
          headBranch:
            'feature/very-long-descriptive-branch-name-for-an-expanded-pr-preview',
          baseBranch: 'release/very-long-non-default-target-branch-name',
          baseIsDefault: false,
          pullRequest: {
            ...page.pullRequest,
            name: 'A long title that tests wrapping across multiple rows in narrow PR panes',
            labels: [
              {
                name: 'A long label demonstrating header-pill truncation',
                color: '84b6eb',
              },
              { name: 'Another long review label', color: 'cfd8dc' },
            ],
          },
        })}
      >
        {(page) => (
          <div class="min-w-0 rounded-lg border border-edge-frame p-4">
            <h3 class="mb-3 text-sm">Non-default base and long labels</h3>
            <PrTitleRow page={page()} onChecks={() => undefined} />
            <PrMetadataPills
              page={page()}
              branch={<PrBranchPopover page={page()} />}
              stack={<PrStackPill page={page()} />}
              onTask={() => undefined}
            />
          </div>
        )}
      </SamplePreview>
    </div>
  );
}
// #endregion

const REVIEW_STATES = [
  'approved',
  'changes_requested',
  'requested',
  'commented',
  'dismissed',
] as const;

// #region demo:reviewers
function ReviewersDemo() {
  return (
    <div class="grid w-full gap-4 md:grid-cols-2">
      <For each={['compact', 'touch'] as const}>
        {(density) => (
          <SamplePreview
            change={(page) => ({
              ...page,
              reviewers: REVIEW_STATES.map((state, index) => ({
                githubUserId: String(index + 100),
                login:
                  index === 2
                    ? 'example-reviewer-with-a-long-name-to-truncate'
                    : `reviewer-${index + 1}`,
                state,
              })),
            })}
          >
            {(page) => (
              <div class="rounded-lg border border-edge-frame p-4">
                <h3 class="mb-3 text-sm">{density} reviewer rows</h3>
                <PrReviewerSection page={page()} density={density} />
              </div>
            )}
          </SamplePreview>
        )}
      </For>
    </div>
  );
}
// #endregion

// #region demo:timeline
function TimelineDemo() {
  return (
    <SamplePreview
      change={(page) => {
        const comments: PrPageReadModel['comments'] = [
          ...page.comments,
          ...(
            ['approved', 'changes_requested', 'commented', 'dismissed'] as const
          ).map((reviewState, index) => ({
            id: 40 + index,
            source: 'review' as const,
            authorLogin: `reviewer-${index}`,
            authorId: 140 + index,
            body: `${reviewState} review event`,
            reviewState,
            createdAt: `2026-01-03T0${index}:00:00Z`,
          })),
          {
            id: 50,
            source: 'issue_comment',
            authorLogin: 'build-bot[bot]',
            authorId: 150,
            body: 'Automated review context for the follow-up.',
            createdAt: '2026-01-04T00:00:00Z',
          },
          {
            id: 51,
            source: 'issue_comment',
            authorLogin: 'example-user',
            authorId: 101,
            body: 'Reply to the automated review context.',
            inReplyToId: 50,
            createdAt: '2026-01-04T01:00:00Z',
          },
        ];
        return { ...page, comments, timeline: prPageTimeline(comments) };
      }}
    >
      {(page) => (
        <div class="w-full max-w-2xl">
          <PrTimeline page={page()} onFile={() => undefined} />
        </div>
      )}
    </SamplePreview>
  );
}
// #endregion

// #region demo:details
function DetailsDemo() {
  return (
    <div class="flex w-full flex-col gap-4">
      <SamplePreview>
        {(page) => (
          <div class="w-full max-w-sm rounded-lg bg-panel">
            <PrDetailsColumn
              page={page()}
              onFile={() => undefined}
              onTask={() => undefined}
            />
          </div>
        )}
      </SamplePreview>
      <div class="grid gap-4 md:grid-cols-2">
        <For
          each={
            [
              'author-ready',
              'failing-checks',
              'draft',
              'closed',
              'merged',
            ] as const
          }
        >
          {(scenario) => (
            <SamplePreview scenario={scenario}>
              {(page) => (
                <div class="flex max-w-sm flex-col gap-4">
                  <h3 class="text-sm text-ink-muted">
                    Phone lifecycle: {scenario}
                  </h3>
                  <PrDetailsActions page={page()} onAction={() => undefined} />
                </div>
              )}
            </SamplePreview>
          )}
        </For>
      </div>
    </div>
  );
}
// #endregion

// #region demo:no-lines
function NoLinesDemo() {
  return (
    <SamplePreview scenario="author-waiting">
      {(page) => (
        <div class="flex h-[40rem] w-full flex-col overflow-hidden bg-panel @container/pr-page">
          <PrPageContent
            tab="overview"
            page={page()}
            scrollerRef={() => undefined}
            header={
              <div class="flex flex-col gap-3 px-6 pb-5 pt-5 @min-[720px]/pr-page:pt-6 @min-[1224px]/pr-page:pt-7 @min-[1441px]/pr-page:pt-8">
                <PrTitleRow page={page()} onChecks={() => undefined} />
                <PrMetadataPills
                  page={page()}
                  branch={<PrBranchPopover page={page()} />}
                  onTask={() => undefined}
                />
              </div>
            }
            tabs={(scrolled, onScrollToTop) => (
              <PrSlimBar
                page={page()}
                scrolled={scrolled()}
                changesVisible={false}
                onScrollToTop={onScrollToTop}
              />
            )}
          >
            <div class="grid gap-8 px-6 pb-6 @min-[1224px]/pr-page:grid-cols-[minmax(0,1fr)_360px]">
              <div class="min-w-0">
                <PrDescription page={page()} />
                <PrTimeline page={page()} onFile={() => undefined} />
                <PrMergeBox page={page()} />
              </div>
              <PrDetailsColumn
                page={page()}
                onFile={() => undefined}
                onTask={() => undefined}
              />
            </div>
          </PrPageContent>
        </div>
      )}
    </SamplePreview>
  );
}
// #endregion
// #region demo:changes
function ChangesDemo() {
  const [omitted, setOmitted] = createSignal<'none' | 'partial' | 'all'>(
    'none'
  );
  return (
    <div class="flex w-full flex-col gap-3">
      <Tabs
        aria-label="Captured diff availability"
        value={omitted()}
        onChange={setOmitted}
        options={[
          { value: 'none', label: 'Complete diff' },
          { value: 'partial', label: 'File too large' },
          { value: 'all', label: 'PR diff too large' },
        ]}
      />
      <SamplePreview scenario="file-progress" omittedPatches={omitted()}>
        {() => {
          const { layout } = useChanges();
          const [scroller, setScroller] = createSignal<HTMLDivElement>();
          layout.open();
          return (
            <div class="relative h-[40rem] w-full [--pr-page-height:40rem] [--pr-tabs-height:0px]">
              <div ref={setScroller} class="h-full overflow-y-auto">
                <PrChangesView scroller={scroller()} />
              </div>
              <PrReviewIsland />
            </div>
          );
        }}
      </SamplePreview>
    </div>
  );
}
// #endregion

// #region demo:review-island
function ReviewIslandDemo() {
  return (
    <div class="grid w-full gap-4 md:grid-cols-2">
      <SamplePreview scenario="open" reviewWrites={false}>
        {() => {
          const { layout } = useChanges();
          layout.open();
          return (
            <div class="relative h-40 rounded-lg bg-panel">
              <PrReviewIsland />
            </div>
          );
        }}
      </SamplePreview>
      <SamplePreview scenario="file-progress">
        {() => {
          const { layout } = useChanges();
          layout.open();
          return (
            <div class="flex h-40 items-end justify-center rounded-lg bg-panel pb-4">
              <div class="island flex items-center gap-1 rounded-full p-1">
                <PrPhoneReviewIslandContent
                  onFiles={() => undefined}
                  onReview={() => undefined}
                />
              </div>
            </div>
          );
        }}
      </SamplePreview>
    </div>
  );
}
// #endregion

// #region demo:phone-pager
function PhonePagerDemo() {
  return (
    <SamplePreview reviewWrites={false}>
      {(page) => {
        const { layout } = useChanges();
        const phone = createPrMobilePager({
          active: () => (layout.changesVisible() ? 'changes' : 'overview'),
          select: usePrTabSelection(),
        });
        return (
          <div class="relative isolate flex h-[44rem] w-full max-w-[390px] flex-col overflow-hidden bg-panel [--pr-header-inset:4rem]">
            <PrPagePager
              controller={phone}
              page={page()}
              blocked={() => false}
              header={
                <div class="flex flex-col gap-4 px-(--mobile-chrome-gutter) pt-6 pb-3">
                  <PrTitleRow page={page()} onChecks={() => undefined} />
                  <PrMetadataPills page={page()} onTask={() => undefined} />
                </div>
              }
              tabs={() => (
                <div class="px-(--mobile-chrome-gutter) pt-3 pb-2">
                  <PrTabs
                    fullWidth
                    size="lg"
                    onSelect={(tab) =>
                      fireAndForget(phone.select(tab), 'pr-gallery-tab')
                    }
                  />
                </div>
              )}
              overview={
                <div class="px-(--mobile-chrome-gutter) pb-6">
                  <PrDescription page={page()} />
                  <PrTimeline page={page()} onFile={() => undefined} />
                  <PrMergeBox page={page()} />
                </div>
              }
              changes={
                <PrChangesView
                  scroller={phone.scroller()}
                  showTree={false}
                  contentClass="px-(--mobile-chrome-gutter) pb-6"
                />
              }
            />
          </div>
        );
      }}
    </SamplePreview>
  );
}
// #endregion

// #region demo:changes-skeleton
function ChangesSkeletonDemo() {
  return (
    <Layer depth={1}>
      <div class="w-full bg-panel px-3 [--pr-page-height:40rem]">
        <PrChangesSkeleton contentClass="pb-6" />
      </div>
    </Layer>
  );
}
// #endregion

// #region demo:phone-glow
function PhoneGlowDemo() {
  return (
    <div class="grid w-full gap-4 md:grid-cols-2 xl:grid-cols-4">
      <For each={['open', 'draft', 'merged', 'closed'] as const}>
        {(scenario) => (
          <SamplePreview scenario={scenario} reviewWrites={false}>
            {(page) => (
              <div
                class="relative h-[500px] overflow-hidden rounded-xl bg-panel [--peak:var(--peak-light)] dark:[--peak:var(--peak-dark)]"
                style={prStatusFadeStyle(page(), true)}
              >
                <PrStatusFade />
                <div class="relative flex flex-col gap-4 px-(--mobile-chrome-gutter) pt-16">
                  <PrTitleRow page={page()} onChecks={() => undefined} />
                  <PrMetadataPills page={page()} onTask={() => undefined} />
                  <PrTabs fullWidth size="lg" />
                  <PrDescription page={page()} />
                </div>
              </div>
            )}
          </SamplePreview>
        )}
      </For>
    </div>
  );
}
// #endregion

export default defineDoc({
  name: 'PR component states',
  category: 'Data Display',
  description:
    'Isolated PR component previews using development samples, without stored-data queries or live mutations.',
  wide: true,
  guidelines: {
    do: [
      'Use isolated development samples and inert host capabilities for previews.',
      'Keep checks, merge, and lifecycle states separate in each preview.',
    ],
    dont: ['Connect gallery previews to stored GitHub data or live mutations.'],
  },
  demos: [
    {
      id: 'phone-pager',
      title: 'Phone: shared header, swipe tabs and independent content depths',
      render: PhonePagerDemo,
      fill: true,
    },
    {
      id: 'changes-skeleton',
      title: 'Changes loading: matching file cards, headers and diff rows',
      render: ChangesSkeletonDemo,
      fill: true,
    },
    {
      id: 'phone-glow',
      title: 'D top glow: selected step-2 peaks, fixed 450px tail',
      render: PhoneGlowDemo,
      fill: true,
    },
    {
      id: 'review-island',
      title:
        'Working file navigation without review writes; optional viewed progress',
      render: ReviewIslandDemo,
      fill: true,
    },
    {
      id: 'changes',
      title: 'Layered borderless file containers and sticky headers',
      render: ChangesDemo,
      fill: true,
    },
    {
      id: 'checks',
      title: 'Checks: empty, passing, pending, failing, and many',
      render: ChecksDemo,
      fill: true,
    },
    {
      id: 'checks-dialog',
      title:
        'Checks dialog: fixed frame across filters and centered empty states',
      render: ChecksDialogDemo,
      fill: true,
    },
    {
      id: 'merge',
      title: 'No-lines M2: author and reviewer merge states',
      render: MergeDemo,
      fill: true,
    },
    {
      id: 'status',
      title:
        'B bright top edge: 450px scrolling page and activation-frozen pinned slices',
      render: StatusDemo,
      fill: true,
    },
    {
      id: 'branches',
      title: 'Semantic pills: 28px desktop, 36px touch, and branch affordances',
      render: BranchesDemo,
      fill: true,
    },
    {
      id: 'reviewers',
      title: 'Compact and touch reviewer rows',
      render: ReviewersDemo,
      fill: true,
    },
    {
      id: 'timeline',
      title: 'Review events and hidden-bot reply context',
      render: TimelineDemo,
      fill: true,
    },
    {
      id: 'details',
      title: 'Plain Details progress and compact section spacing',
      render: DetailsDemo,
      fill: true,
    },
    {
      id: 'no-lines',
      title: 'No-lines Overview, Details, discussion and M2',
      render: NoLinesDemo,
      fill: true,
    },
  ],
});
