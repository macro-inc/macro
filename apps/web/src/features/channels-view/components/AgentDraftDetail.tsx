import { AgentCreatorView } from '@app/features/agent-creator/agent-creator-view';
import { agentDraft } from '@app/features/agent-creator/primitives/agent-drafts';
import { RedirectSplit } from '@components/app/split-layout/split-router/app-route-shell';
import { Show } from 'solid-js';
import { agentDraftChatHost } from './agent-draft-chat-host';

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
      <AgentCreatorView draftId={props.draftId} host={agentDraftChatHost} />
    </Show>
  );
}
