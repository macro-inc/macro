import { useTouchTopBarsFloat, ViewShell } from '@app/components/view-shell';
import { ChangesSplit, ChangesToggle } from '@app/features/changes/changes';
import { useOptionalChanges } from '@app/features/changes/context/changes-controller';
import { AskMacroButton } from '@app/features/chat/ChatWithAgentButton';
import { usePending } from '@app/observability/flow';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { SplitHeaderScope } from '@components/app/SplitHeaderScope';
import { SidePanel } from '@components/app/side-panel';
import { HeaderIsland } from '@components/app/split-layout/components/HeaderIsland';
import { SplitFileMenu } from '@components/app/split-layout/components/SplitFileMenu';
import { SplitHeaderRight } from '@components/app/split-layout/components/SplitHeader';
import { SplitPanel } from '@components/app/split-panel';
import {
  StaticMarkdown,
  StaticMarkdownContext,
} from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { Permissions } from '@core/component/SharePermissions';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { GithubLabelPills } from '@entity/components/GithubLabelPill';
import { PrAgentSessionsChip } from '@entity/views/PrAgentSessionsChip';
import IconShared from '@icon/share.svg';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import IconLink from '@icon/system/regular/link.svg';
import { normalizeGithubMarkdown } from '@macro-inc/lexical-core';
import { NotificationReadMarker } from '@notifications';
import {
  type GithubPullRequestWithDetails,
  useRefreshGithubPullRequest,
} from '@queries/storage/github-pull-requests';
import { githubPullRequestChangesKeys } from '@queries/storage/keys';
import {
  Button,
  ButtonGroup,
  CopyButton,
  cn,
  Layer,
  Scroll,
  Tooltip,
} from '@ui';
import {
  type Accessor,
  createEffect,
  createMemo,
  on,
  Show,
  Suspense,
} from 'solid-js';
import { confirmMergePullRequest } from '../component/MergePullRequestButton';
import { PrChangesProvider } from '../component/PrChanges';
import {
  PrDescriptionSkeleton,
  PrMetadataSkeleton,
  PrTimelineSkeleton,
  PrTitleSkeleton,
} from '../component/PrSkeletons';
import { PrSplitHeader } from '../component/PrSplitHeader';
import {
  PR_PILL_CLASS,
  PrStatusChip,
  PrStatusIcon,
} from '../component/PrStatus';
import { PrTimeline } from '../component/PrTimeline';
import { PullRequestActionsButton } from '../component/PullRequestActionsButton';
import { PrSidePanelSections } from '../component/sidepanel/PrSidePanelSections';
import {
  prMergeabilityQueryKey,
  usePrMergeabilityQuery,
} from '../data/mergeability';
import { createPrDiscussionSource } from '../data/prDiscussionSource';
import {
  type PrForeignEntityData,
  prForeignEntityQueryKey,
  usePrForeignEntityQuery,
} from '../data/queries';
import { usePrShare } from '../hooks/usePrShare';
import {
  createPrActions,
  type PrActions,
} from '../primitives/create-pr-actions';
import { usePrFileOperations } from '../primitives/pr-file-operations';
import { githubAvatarUrl, githubDisplayLogin } from '../util/githubMarkdown';
import { PR_HOST_MIN_WIDTH } from '../util/pr-layout';
import type { PrRef } from '../util/prKey';
import { prDisplayName, prHtmlUrl } from '../util/prKey';

/** Share PR query state without coupling the host's header to the detail body. */
export function usePrDetail(foreignEntityId: Accessor<string>) {
  const query = usePrForeignEntityQuery(foreignEntityId);
  usePending('pr.detail', () => query.isLoading);
  // Detail-lifetime local Macro discussion (prototype-only, lost on reload).
  const discussionSource = createPrDiscussionSource();
  const data = (): PrForeignEntityData | undefined =>
    query.isPending ? undefined : query.data;
  const openReference = () => {
    const detail = data();
    return detail?.pullRequest.status === 'open' ? detail.prRef : undefined;
  };
  const mergeabilityQuery = usePrMergeabilityQuery(
    foreignEntityId,
    openReference
  );
  createEffect(
    on(
      () => Boolean(openReference()),
      (enabled) => {
        if (enabled)
          usePending('pr.mergeability', () => mergeabilityQuery.isLoading);
      }
    )
  );
  const mergeability = () =>
    mergeabilityQuery.isPending ? undefined : mergeabilityQuery.data?.state;
  const changeCounts = () => {
    const pullRequest = data()?.pullRequest;
    return pullRequest?.additions != null && pullRequest.deletions != null
      ? { additions: pullRequest.additions, deletions: pullRequest.deletions }
      : undefined;
  };
  useRefreshGithubPullRequest(
    () => {
      const pullRequest = data()?.pullRequest;
      if (!pullRequest) return undefined;
      return {
        displayName: pullRequest.displayName,
        githubKey: pullRequest.githubKey,
        number: pullRequest.number,
        owner: pullRequest.owner,
        repo: pullRequest.repo,
        url: pullRequest.url,
      };
    },
    () => {
      const id = foreignEntityId();
      return [
        prForeignEntityQueryKey(id),
        prMergeabilityQueryKey(id),
        githubPullRequestChangesKeys.summary(id).queryKey,
      ];
    }
  );
  return {
    query,
    data,
    discussionSource,
    changeCounts,
    mergeability,
  };
}

type PrDetailBodyProps = {
  foreignEntityId: string;
  data?: PrForeignEntityData;
  status: ReturnType<typeof usePrForeignEntityQuery>['status'];
  discussionSource: ReturnType<typeof createPrDiscussionSource>;
  onRetry: () => void;
};

function PrDetailSkeleton() {
  return (
    <>
      <PrTitleSkeleton />
      <div class="spacer h-3" />
      <PrMetadataSkeleton />
      <PrDescriptionSkeleton />
      <PrTimelineSkeleton />
    </>
  );
}

export function PrDetailBody(props: PrDetailBodyProps) {
  const notificationSource = useGlobalNotificationSource();
  return (
    <>
      <NotificationReadMarker
        notificationSource={notificationSource}
        entity={{ type: 'foreign_entity', id: props.foreignEntityId }}
      />
      <Scroll class="flex-1 min-h-0">
        <div class="max-w-3xl mx-auto px-6 pt-12 pb-12 min-w-0 touch:pt-[calc(var(--mobile-content-inset-top,0px)+1.5rem)] touch:pb-[calc(var(--mobile-content-inset-bottom,0px)+3rem)]">
          <Show
            when={props.data}
            fallback={
              <Show
                when={props.status !== 'error'}
                fallback={<PrLoadErrorBanner onRetry={props.onRetry} />}
              >
                <PrDetailSkeleton />
              </Show>
            }
          >
            {(data) => (
              <>
                <PrTitle
                  prRef={data().prRef}
                  pullRequest={data().pullRequest}
                />
                <div class="spacer h-3" />
                <PrMetadata
                  prRef={data().prRef}
                  pullRequest={data().pullRequest}
                />
                <PrDescription pullRequest={data().pullRequest} />
                <Suspense fallback={<PrTimelineSkeleton />}>
                  <PrTimeline
                    githubItems={data().pullRequest.comments ?? []}
                    source={props.discussionSource}
                  />
                </Suspense>
              </>
            )}
          </Show>
        </div>
      </Scroll>
    </>
  );
}

/** Native hosts place this content below their header inside `PrChangesProvider`. */
export function PrDetailContent(props: PrDetailBodyProps) {
  const barFloats = useTouchTopBarsFloat();
  return (
    <div
      class="relative min-h-0 min-w-0 flex-1"
      classList={{ 'touch:[--mobile-content-inset-top:0px]': !barFloats() }}
    >
      <Suspense
        fallback={
          <Scroll class="size-full min-h-0">
            <div class="max-w-3xl mx-auto px-6 pt-12 pb-12 min-w-0 touch:pt-[calc(var(--mobile-content-inset-top,0px)+1.5rem)] touch:pb-[calc(var(--mobile-content-inset-bottom,0px)+3rem)]">
              <PrDetailSkeleton />
            </div>
          </Scroll>
        }
      >
        <SidePanel.Layout headerToggle={false} floating>
          <PrSidePanelSections
            enrichment={props.data?.pullRequest}
            status={props.status}
          />
          <div class="flex size-full min-h-0 min-w-0 flex-col overflow-hidden">
            <PrDetailBody
              foreignEntityId={props.foreignEntityId}
              data={props.data}
              status={props.status}
              onRetry={props.onRetry}
              discussionSource={props.discussionSource}
            />
          </div>
        </SidePanel.Layout>
      </Suspense>
    </div>
  );
}

export function PrDetailActions(props: {
  detail?: PrForeignEntityData;
  actions: PrActions;
}) {
  const { openShare, copyLink, ShareModal } = usePrShare(
    () => props.detail?.id ?? '',
    () => props.detail?.pullRequest.name ?? 'Pull request'
  );

  return (
    <ViewShell.TopBarActions class="not-touch:gap-2 touch:max-w-full">
      <Show when={props.detail}>
        {(detail) => (
          <>
            <HeaderActionGroup label="Actions">
              <AskMacroButton
                grouped
                entity={{
                  type: 'pr',
                  id: detail().id,
                  url: detail().pullRequest.url ?? prHtmlUrl(detail().prRef),
                }}
              />
            </HeaderActionGroup>
            <HeaderActionGroup label="Sharing">
              <Tooltip label="Share pull request">
                <HeaderActionButton
                  grouped
                  label="Share"
                  icon={
                    <IconShared class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
                  }
                  onClick={openShare}
                />
              </Tooltip>
              <CopyButton
                as={ButtonGroup.Button}
                variant="ghost"
                aria-label="Copy Share Link"
                tooltip="Copy Share Link"
                size="icon-sm"
                onClick={copyLink}
                icon={<IconLink class="size-3.5" />}
              />
            </HeaderActionGroup>
            <PullRequestActionsButton actions={props.actions} />
          </>
        )}
      </Show>
      <ChangesToggle />
      <SidePanel.Toggle />
      <ShareModal />
    </ViewShell.TopBarActions>
  );
}

export function StandalonePrDetail(props: { foreignEntityId: string }) {
  const detail = usePrDetail(() => props.foreignEntityId);
  const actions = createPrActions(
    detail.data,
    confirmMergePullRequest,
    detail.mergeability
  );
  const operations = usePrFileOperations(detail.data, actions);
  const name = () => {
    const data = detail.data();
    return (
      data?.pullRequest.name ??
      (data ? prDisplayName(data.prRef) : 'Pull request')
    );
  };
  const githubUrl = () => {
    const data = detail.data();
    return data ? (data.pullRequest.url ?? prHtmlUrl(data.prRef)) : undefined;
  };
  return (
    <SidePanel.Root floating persistKey={`pr:${props.foreignEntityId}`}>
      <PrChangesProvider
        foreignEntityId={props.foreignEntityId}
        pullRequestUrl={githubUrl()}
        pullRequestTitle={detail.data()?.pullRequest.name ?? undefined}
        pullRequestChangeCounts={detail.changeCounts()}
      >
        <ChangesSplit hostMinWidth={PR_HOST_MIN_WIDTH}>
          {/* Touch shows the PR's split header, as a hosted PR does. */}
          <SplitHeaderScope.Root when={isTouchDevice()}>
            <div class="flex size-full min-h-0 min-w-0 flex-col overflow-hidden @container">
              <Show
                when={isTouchDevice()}
                fallback={
                  <ViewShell.TopBar class="touch:flex touch:h-auto touch:min-h-12 touch:pt-[calc(var(--mobile-content-inset-top,var(--safe-top,0px))+0.75rem)]">
                    <HeaderIsland class="px-1">
                      <SplitPanel.CloseButton class="hidden shrink-0 touch:flex" />
                    </HeaderIsland>
                    <ViewShell.TopBarTitle class="gap-2">
                      <Show when={detail.data()?.pullRequest.status}>
                        {(status) => <PrStatusIcon status={status()} />}
                      </Show>
                      <span class="min-w-0 truncate text-sm font-semibold">
                        {name()}
                      </span>
                      <div class="shrink-0">
                        <SplitFileMenu
                          id={props.foreignEntityId}
                          itemType="foreign"
                          name={name()}
                          entityKind="pr"
                          permissions={Permissions.CAN_VIEW}
                          ops={operations()}
                        />
                      </div>
                    </ViewShell.TopBarTitle>
                    <PrDetailActions detail={detail.data()} actions={actions} />
                  </ViewShell.TopBar>
                }
              >
                <SplitHeaderScope.TopBar
                  leading={<SplitPanel.CloseButton class="shrink-0" />}
                />
                <Show when={detail.data()}>
                  {(data) => (
                    <PrSplitHeader detail={data()} actions={actions} />
                  )}
                </Show>
                <SplitHeaderRight>
                  <PrDetailActions detail={detail.data()} actions={actions} />
                </SplitHeaderRight>
              </Show>
              <PrDetailContent
                foreignEntityId={props.foreignEntityId}
                data={detail.data()}
                status={detail.query.status}
                discussionSource={detail.discussionSource}
                onRetry={() =>
                  fireAndForget(detail.query.refetch(), 'pr-detail')
                }
              />
            </div>
          </SplitHeaderScope.Root>
        </ChangesSplit>
      </PrChangesProvider>
    </SidePanel.Root>
  );
}

function PrTitle(props: {
  prRef: PrRef;
  pullRequest?: GithubPullRequestWithDetails;
}) {
  return (
    <h1 class="ph-no-capture text-2xl font-semibold">
      {props.pullRequest?.name ?? prDisplayName(props.prRef)}
    </h1>
  );
}

function PrMetadata(props: {
  prRef: PrRef;
  pullRequest?: GithubPullRequestWithDetails;
}) {
  const changes = useOptionalChanges();
  return (
    <div class="mb-6 flex flex-row flex-wrap items-center gap-2 text-sm empty:hidden">
      <Show when={props.pullRequest?.status}>
        {(status) => <PrStatusChip status={status()} />}
      </Show>
      <Show when={props.pullRequest?.authorLogin}>
        {(authorLogin) => (
          <Layer depth={2}>
            <a
              href={`https://github.com/${githubDisplayLogin(authorLogin())}`}
              target="_blank"
              rel="noreferrer"
              class={cn(PR_PILL_CLASS, 'text-ink-muted hover:bg-hover')}
            >
              <img
                src={githubAvatarUrl(authorLogin())}
                alt=""
                class="size-3.5 rounded-full shrink-0"
                loading="lazy"
              />
              <span class="truncate">{githubDisplayLogin(authorLogin())}</span>
            </a>
          </Layer>
        )}
      </Show>
      <Layer depth={2}>
        <a
          href={props.pullRequest?.url}
          target="_blank"
          rel="noreferrer"
          class={cn(PR_PILL_CLASS, 'text-ink-muted hover:bg-hover')}
        >
          {prDisplayName(props.prRef)}
          <ArrowSquareOut aria-hidden="true" class="size-3.5 shrink-0" />
        </a>
      </Layer>
      <Show
        when={
          props.pullRequest?.additions != null ||
          props.pullRequest?.deletions != null
        }
      >
        <Layer depth={2}>
          <Show
            when={changes?.available()}
            fallback={
              <span class={PR_PILL_CLASS}>
                <span class="text-success">
                  +{props.pullRequest?.additions ?? 0}
                </span>
                <span class="text-failure">
                  −{props.pullRequest?.deletions ?? 0}
                </span>
              </span>
            }
          >
            <button
              type="button"
              class={PR_PILL_CLASS}
              aria-label="Open Changes pane"
              aria-expanded={changes?.layout.changesVisible()}
              onClick={() => changes?.layout.open()}
            >
              <span class="text-success">
                +{props.pullRequest?.additions ?? 0}
              </span>
              <span class="text-failure">
                −{props.pullRequest?.deletions ?? 0}
              </span>
            </button>
          </Show>
        </Layer>
      </Show>
      <Layer depth={2}>
        <PrAgentSessionsChip
          url={props.pullRequest?.url ?? prHtmlUrl(props.prRef)}
          class="border-edge-muted bg-surface px-2 text-sm font-normal"
        />
      </Layer>
      <GithubLabelPills
        labels={props.pullRequest?.labels ?? []}
        class="contents"
        pillClass="h-auto px-2 py-1 text-sm leading-tight"
      />
    </div>
  );
}

function PrDescription(props: { pullRequest?: GithubPullRequestWithDetails }) {
  const description = createMemo(() => {
    const raw = props.pullRequest?.description;
    if (!raw) return null;
    const cleaned = normalizeGithubMarkdown(raw);
    return cleaned || null;
  });

  return (
    <Show when={description()}>
      {(markdown) => (
        <StaticMarkdownContext>
          <div class="ph-no-capture text-sm wrap-break-word max-w-full overflow-x-auto">
            <StaticMarkdown markdown={markdown()} target="internal" />
          </div>
        </StaticMarkdownContext>
      )}
    </Show>
  );
}

function PrLoadErrorBanner(props: { onRetry: () => void }) {
  return (
    <div class="mt-6 flex flex-col items-start gap-3 rounded-lg border border-edge-muted px-3 py-2 text-xs text-ink-muted">
      <span>Couldn't load this pull request from cached GitHub data.</span>
      <Button variant="secondary" size="sm" onClick={props.onRetry}>
        Retry
      </Button>
    </div>
  );
}
