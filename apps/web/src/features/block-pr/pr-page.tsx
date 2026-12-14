import { createBrowserChangesActions } from '@app/features/changes/browser-host';
import { ChangesProvider } from '@app/features/changes/changes';
import { createPaneViewState } from '@app/features/changes/pane-view-state';
import {
  ChatWithAgentIcon,
  openChatWithAgent,
} from '@app/features/chat/ChatWithAgentButton';
import { t } from '@app/lib/i18n';
import { TraceFlow, useFlow, usePending } from '@app/observability/flow';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useMaybePreviewPanel } from '@components/app/PreviewPanel';
import { SidePanel } from '@components/app/side-panel';
import { SplitFileMenu } from '@components/app/split-layout/components/SplitFileMenu';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { Permissions } from '@core/component/SharePermissions';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { NotificationReadMarker } from '@notifications';
import { useAttachmentReferencesQuery } from '@queries/storage/attachment-references';
import {
  type Accessor,
  createEffect,
  type JSX,
  on,
  onCleanup,
  Show,
  Suspense,
} from 'solid-js';
import {
  confirmAutoMergeStackChange,
  confirmMergePullRequest,
} from './component/MergePullRequestButton';
import { PrAgentSessionsContent } from './component/sidepanel/PrAgentSessionsSection';
import { PrReferencesContent } from './component/sidepanel/PrReferencesSection';
import { PrPageProvider } from './context/pr-page-context';
import type { PrForeignEntityData } from './data/queries';
import { usePrShare } from './hooks/usePrShare';
import { PrViewSkeleton } from './pr-view-skeleton';
import type { PrActions } from './primitives/create-pr-actions';
import { usePrFileOperations } from './primitives/pr-file-operations';
import { usePrPageContext } from './queries/pr-page-source';
import { PrPageMobile } from './views/mobile/pr-page-mobile';
import { PrPageView } from './views/pr-page-view';
import { PrStateMenu } from './views/shared/pr-state-menu';

export function PrFileMenu(props: {
  detail: Accessor<PrForeignEntityData | undefined>;
  actions: PrActions;
  onAskMacro: () => void;
}) {
  const operations = usePrFileOperations(props.detail, props.actions);
  return (
    <Show when={props.detail()}>
      {(current) => (
        <SplitFileMenu
          id={current().id}
          itemType="foreign"
          name={current().pullRequest.name ?? t('prPage.loading')}
          entityKind="pr"
          permissions={Permissions.CAN_VIEW}
          ops={[
            {
              id: 'pr-ask-macro',
              label: t('entityActions.askMacro'),
              icon: ChatWithAgentIcon,
              action: props.onAskMacro,
            },
            ...operations(),
          ]}
          mobileActionGroups={(groups) => {
            const lifecycle = groups.entity.filter((action) =>
              action.id?.startsWith('pr-lifecycle-')
            );
            const askMacro = groups.entity.filter(
              (action) => action.id === 'pr-ask-macro'
            );
            const other = groups.entity.filter(
              (action) =>
                !action.id?.startsWith('pr-lifecycle-') &&
                action.id !== 'pr-ask-macro'
            );
            return {
              ...groups,
              entity: [...lifecycle, ...askMacro, ...other],
              entitySections: [lifecycle, askMacro, other],
            };
          }}
        />
      )}
    </Show>
  );
}

function PrPageSource(props: {
  foreignEntityId: string;
  hosted?: boolean;
  onBack?: () => void;
}) {
  const source = usePrPageContext(
    () => props.foreignEntityId,
    confirmMergePullRequest,
    useUserId(),
    confirmAutoMergeStackChange
  );
  let contextToast: number | undefined;
  createEffect(
    on(
      () => source.providerContext?.error(),
      (error) => {
        if (contextToast !== undefined) toast.dismiss(contextToast);
        contextToast = undefined;
        if (!error) return;
        contextToast = toast.failure(t('prPage.providerContextUnavailable'), {
          persistent: true,
          actions: [
            {
              label: t('prPage.retry'),
              onClick: () =>
                fireAndForget(
                  source.providerContext?.retry() ?? Promise.resolve(),
                  'pr-context-retry'
                ),
            },
          ],
        });
      }
    )
  );
  onCleanup(() => {
    if (contextToast !== undefined) toast.dismiss(contextToast);
  });
  const splitLayout = useSplitLayout();
  const preview = useMaybePreviewPanel();
  const changesView = createPaneViewState(isTouchDevice() ? 'replace' : 'push');
  const notificationSource = useGlobalNotificationSource();
  const flow = useFlow();
  const { openShare, ShareModal } = usePrShare(
    () => props.foreignEntityId,
    () => source.page()?.pullRequest.name ?? t('prPage.loading')
  );
  usePending('pr.page', () => source.status?.() === 'pending');
  // Read with the page, not after its details column mounts.
  const references = useAttachmentReferencesQuery(
    () => props.foreignEntityId,
    () => 'foreign'
  );
  usePending('pr.references', () => references.isLoading);
  const askMacro = () => {
    const current = source.detail?.();
    if (!current) return;
    fireAndForget(
      flow.task('pr.ask-macro', async () => {
        await openChatWithAgent({
          type: 'pr',
          id: current.id,
          url: current.pullRequest.url,
        });
      }),
      'pr-ask-macro'
    );
  };
  const host = {
    scopeKey: () => `pr:${props.foreignEntityId}`,
    pullRequestUrl: () => source.page()?.pullRequest.url,
    pullRequestTitle: () => source.page()?.pullRequest.name ?? undefined,
    pullRequestChangeCounts: () => {
      const pr = source.page()?.pullRequest;
      if (pr?.additions == null || pr.deletions == null) return undefined;
      return { additions: pr.additions, deletions: pr.deletions };
    },
    ...createBrowserChangesActions(),
  };
  const viewProps = {
    get hosted() {
      return props.hosted;
    },
    get onBack() {
      return props.onBack ?? preview?.returnToList();
    },
    get onAskMacro() {
      return source.detail?.() ? askMacro : undefined;
    },
    share: () => {
      if (source.detail?.()) openShare();
    },
    get agentSessions() {
      return (
        render: (
          headerAction: JSX.Element,
          content: JSX.Element
        ) => JSX.Element,
        onOpen?: () => void
      ) => (
        <PrAgentSessionsContent
          url={source.page()?.pullRequest.url}
          prStatus={source.status?.() ?? 'pending'}
          onOpen={onOpen}
        >
          {render}
        </PrAgentSessionsContent>
      );
    },
    get references() {
      return (
        render: (count: () => number, content: JSX.Element) => JSX.Element,
        onOpen?: () => void
      ) => (
        <PrReferencesContent
          foreignEntityId={props.foreignEntityId}
          onOpen={onOpen}
        >
          {render}
        </PrReferencesContent>
      );
    },
    get shareEnabled() {
      return source.detail?.() !== undefined;
    },
    get shareModal() {
      return (
        <Show when={source.detail?.()}>
          <ShareModal />
        </Show>
      );
    },
    onTask: (id: string, event: MouseEvent) => {
      splitLayout.openWithSplit(
        { type: 'md', id },
        { preferNewSplit: event.shiftKey }
      );
    },
    get fileMenu() {
      return (
        <Show
          fallback={<PrStateMenu />}
          when={
            source.lifecycle &&
            source.detail && {
              actions: source.lifecycle,
              detail: source.detail,
            }
          }
        >
          {(production) => (
            <PrFileMenu
              detail={production().detail}
              actions={production().actions}
              onAskMacro={askMacro}
            />
          )}
        </Show>
      );
    },
  };
  return (
    <PrPageProvider value={source}>
      <Show when={source.lifecycle}>
        <NotificationReadMarker
          notificationSource={notificationSource}
          entity={{ type: 'foreign_entity', id: props.foreignEntityId }}
        />
      </Show>
      <ChangesProvider
        context={{ source: source.changesSource, host }}
        view={changesView}
      >
        <SidePanel.Root persistKey={`pr:${props.foreignEntityId}`}>
          <Show when={isTouchDevice()} fallback={<PrPageView {...viewProps} />}>
            <PrPageMobile {...viewProps} />
          </Show>
        </SidePanel.Root>
      </ChangesProvider>
    </PrPageProvider>
  );
}

/** Standalone, Reviews-hosted, and legacy block hosts share this production boundary. */
export function PrPage(props: {
  foreignEntityId: string;
  hosted?: boolean;
  onBack?: () => void;
}) {
  return (
    <Suspense fallback={<PrViewSkeleton />}>
      <TraceFlow
        name="pr.page.view"
        key={() => props.foreignEntityId}
        attributes={{ 'entity.id': props.foreignEntityId }}
      >
        <Show when={props.foreignEntityId} keyed>
          {(id) => <PrPageSource {...props} foreignEntityId={id} />}
        </Show>
      </TraceFlow>
    </Suspense>
  );
}
