import { ViewShell } from '@app/components/view-shell';
import { AgentCreatorView } from '@app/features/agent-creator/agent-creator-view';
import { agentDraft } from '@app/features/agent-creator/primitives/agent-drafts';
import { ChannelDetailLayout } from '@channel/Channel/ChannelDetailLayout';
import { RedirectSplit } from '@components/app/split-layout/split-router/app-route-shell';
import { Show } from 'solid-js';

/**
 * Chat's detail for an agent being invited: the agent creator as its DM. A
 * temporary id this tab didn't open (a reload, a restored layout) returns
 * to the list.
 */
export function AgentDraftDetail(props: { draftId: string }) {
  return (
    <Show
      when={agentDraft(props.draftId) !== undefined}
      fallback={
        <RedirectSplit
          to={{ type: 'component', id: 'channels' }}
          mergeHistory
        />
      }
    >
      <AgentCreatorView
        draftId={props.draftId}
        host={(parts) => (
          <ChannelDetailLayout
            scrollBehindHeader
            header={
              <ViewShell.TopBar class="gap-3 py-0 touch:flex touch:h-10 touch:px-0 touch:py-0">
                <ViewShell.TopBarTitle class="min-w-0 flex-1 px-3">
                  {parts.title}
                </ViewShell.TopBarTitle>
                {parts.actions}
              </ViewShell.TopBar>
            }
          >
            {parts.body}
          </ChannelDetailLayout>
        )}
      />
    </Show>
  );
}
