import { ChangesSplit } from '@app/features/changes/changes';
import { SidePanel } from '@components/app/side-panel';
import { SplitHeaderRight } from '@components/app/split-layout/components/SplitHeader';
import { useBlockId } from '@core/block';
import { fireAndForget } from '@core/util/fireAndForget';
import { Show } from 'solid-js';
import { createPrActions } from '../primitives/create-pr-actions';
import { PR_HOST_MIN_WIDTH } from '../util/pr-layout';
import { prHtmlUrl } from '../util/prKey';
import { PrDetailActions, PrDetailBody, usePrDetail } from '../views/PrDetail';
import { confirmMergePullRequest } from './MergePullRequestButton';
import { PrChangesProvider } from './PrChanges';
import { PrSplitHeader } from './PrSplitHeader';
import { PrSidePanelSections } from './sidepanel/PrSidePanelSections';

/** Legacy block boundary for previews until the block runtime is retired. */
export default function PrBlock() {
  const foreignEntityId = useBlockId();
  const detail = usePrDetail(() => foreignEntityId);
  const actions = createPrActions(
    detail.data,
    confirmMergePullRequest,
    detail.mergeability
  );
  const githubUrl = () => {
    const data = detail.data();
    return data ? (data.pullRequest.url ?? prHtmlUrl(data.prRef)) : undefined;
  };
  return (
    <div class="size-full overflow-hidden flex flex-col relative">
      <PrChangesProvider
        foreignEntityId={foreignEntityId}
        pullRequestUrl={githubUrl()}
        pullRequestTitle={detail.data()?.pullRequest.name ?? undefined}
        pullRequestChangeCounts={detail.changeCounts()}
      >
        <SidePanel.Layout floating headerToggle={false}>
          <PrSidePanelSections
            enrichment={detail.data()?.pullRequest}
            status={detail.query.status}
          />
          <ChangesSplit hostMinWidth={PR_HOST_MIN_WIDTH}>
            <div class="flex flex-col size-full min-w-0">
              <Show when={detail.data()}>
                {(data) => <PrSplitHeader detail={data()} actions={actions} />}
              </Show>
              <SplitHeaderRight>
                <PrDetailActions detail={detail.data()} actions={actions} />
              </SplitHeaderRight>
              <PrDetailBody
                foreignEntityId={foreignEntityId}
                data={detail.data()}
                status={detail.query.status}
                discussionSource={detail.discussionSource}
                onRetry={() =>
                  fireAndForget(detail.query.refetch(), 'pr-detail')
                }
              />
            </div>
          </ChangesSplit>
        </SidePanel.Layout>
      </PrChangesProvider>
    </div>
  );
}
