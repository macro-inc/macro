import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import type { GithubPullRequestMergeOptions } from '@service-auth/generated/schemas';
import type { CodeReviewStack } from '@service-storage/generated/schemas';
import { type Accessor, createMemo, getOwner, type Owner } from 'solid-js';
import type { PrPageContext } from '../context/pr-page-context';
import type { PrPageReadModel } from '../context/pr-page-read-model';
import { summarizeChecks } from '../data/checks';
import { createPrChangesSource } from '../data/pr-changes';
import { usePrDetail } from '../data/pr-detail';
import { createSamplePrPage, prSampleScenario } from '../data/pr-page-samples';
import type { PrForeignEntityData } from '../data/queries';
import type { MergePullRequestTarget } from '../primitives/create-merge-pull-request-action';
import {
  createPrActions,
  type PrActions,
} from '../primitives/create-pr-actions';
import { createPrPageActions } from '../primitives/create-pr-page-actions';
import { prPageReviewers } from '../primitives/pr-merge-state';
import {
  prPageReadyToMerge,
  prSamplesEnabled,
} from '../primitives/pr-page-state';
import { prPageTimeline } from '../primitives/pr-page-timeline';
import { prLinksTarget, usePrLinksQuery } from './pr-links-query';

/** Live reads supplement the Soup record without creating a second record cache. */
type PrPageLiveData = Pick<
  PrPageReadModel,
  'mergeState' | 'mergeWhenReady' | 'linkedMacroUsers'
> & {
  stack?: CodeReviewStack | null;
  mergeOptions?: GithubPullRequestMergeOptions;
};

/** Pure projection of normalized PR metadata and independently owned live reads. */
export function adaptPrPage(
  data: PrForeignEntityData,
  changes: PrPageReadModel['changes'],
  links?: PrPageReadModel['links'],
  viewerMacroUserId?: string,
  live: PrPageLiveData = {}
): PrPageReadModel {
  const comments = data.pullRequest.comments ?? [];
  const checks = data.pullRequest.checks ?? [];
  const linkedMacroUsers = live.linkedMacroUsers ?? data.linkedMacroUsers;
  const linkedIdentities = viewerMacroUserId
    ? Object.entries(linkedMacroUsers ?? {}).filter(
        ([, macroUserId]) => macroUserId === viewerMacroUserId
      )
    : [];
  const viewerGithubUserId =
    linkedIdentities.length === 1 ? linkedIdentities[0][0] : undefined;
  return {
    id: data.id,
    prRef: data.prRef,
    pullRequest: data.pullRequest,
    headBranch: data.headBranch,
    githubCreatedAt: data.githubCreatedAt,
    baseBranch: data.baseBranch,
    defaultBranch: data.defaultBranch,
    baseIsDefault: data.baseIsDefault,
    authorGithubUserId: data.authorGithubUserId,
    reviewers: data.reviewers,
    requestedReviewers: data.requestedReviewers,
    assignees: data.assignees,
    linkedMacroUsers,
    mergeState: live.mergeState,
    mergeWhenReady: live.mergeWhenReady,
    mergeOptions: live.mergeOptions,
    stack: live.stack
      ? {
          ...live.stack,
          total: live.stack.items.length,
          items: live.stack.items.map((item) => ({
            ...item,
            id: item.macroPrId ?? `provider:${item.providerId}`,
          })),
        }
      : undefined,
    viewerGithubUserId,
    viewerIsReviewer: viewerGithubUserId
      ? data.requestedReviewers?.some(
          (reviewer) => reviewer.githubUserId === viewerGithubUserId
        )
      : undefined,
    viewerIsAuthor:
      viewerGithubUserId && data.authorGithubUserId
        ? viewerGithubUserId === data.authorGithubUserId
        : undefined,
    checks: summarizeChecks(checks),
    comments,
    timeline: prPageTimeline(comments),
    links,
    pushes: [],
    commitStatuses: [],
    pendingComments: [],
    changes,
  };
}

/** Route entry: sample mode never instantiates live query or mutation hooks. */
export function usePrPageContext(
  id: Accessor<string>,
  confirmMerge: (
    target: MergePullRequestTarget,
    owner: Owner | null
  ) => Promise<boolean>,
  userId: Accessor<string | undefined>,
  confirmStackChange?: (
    enabled: boolean,
    owner: Owner | null
  ) => Promise<boolean>
): PrPageContext & {
  lifecycle?: PrActions;
  detail?: Accessor<PrForeignEntityData | undefined>;
  providerContext?: { error: Accessor<unknown>; retry: () => Promise<void> };
} {
  if (prSamplesEnabled()) {
    let search = '';
    try {
      if (typeof location !== 'undefined') search = location.search;
    } catch {
      // Restricted browser environments do not expose location.
    }
    return createSamplePrPage(prSampleScenario(search));
  }
  const model = usePrDetail(id, {
    mergeOptions: () => true,
    sourceContext: () => true,
  });
  const query = model.query;
  const changes = createPrChangesSource(id);
  const links = usePrLinksQuery(() => {
    const data = model.data();
    if (!data) return [];
    return [
      prLinksTarget({
        ...data.prRef,
        ...data.pullRequest,
        headBranch: data.headBranch,
      }),
    ];
  });
  const page = createMemo(() => {
    const data = model.data();
    if (!data) return undefined;
    const options = model.mergeOptions();
    return adaptPrPage(
      data,
      changes,
      links.linksFor(data.pullRequest.url),
      userId(),
      {
        mergeState: model.mergeability(),
        mergeOptions: options,
        stack: model.sourceContext()?.stack,
        linkedMacroUsers: model.sourceContext()?.linkedMacroUsers ?? undefined,
        mergeWhenReady: options
          ? !!(options.autoMerge || options.mergeQueue.entry)
          : undefined,
      }
    );
  });
  const detail = model.data;
  const lifecycle = createPrActions(
    detail,
    async (target, owner) => {
      const viewer = userId();
      const confirmed = await confirmMerge(target, owner);
      return confirmed && userId() === viewer;
    },
    model.mergeability,
    () => {
      const current = page();
      if (!current) return t('prPage.mergeUnavailable');
      const ready = prPageReadyToMerge({
        ...current.pullRequest,
        mergeState: current.mergeState,
        reviewers: prPageReviewers(current),
        requiredApprovals: current.requiredApprovals,
      });
      return ready ? undefined : t('prPage.mergeUnavailable');
    }
  );
  const owner = getOwner();
  const actions = createPrPageActions(lifecycle, {
    snapshot: model.mergeOptions,
    target: () => model.data()?.id,
    confirmStackChange:
      confirmStackChange && ((enabled) => confirmStackChange(enabled, owner)),
  });
  return {
    account: userId,
    page,
    actions,
    lifecycle,
    detail,
    providerContext: {
      error: model.sourceContextError,
      retry: model.retrySourceContext,
    },
    changesSource: changes,
    status: () => query.status,
    retry: () =>
      fireAndForget(
        Promise.all([query.refetch(), model.retrySourceContext()]),
        'pr-page'
      ),
  };
}
