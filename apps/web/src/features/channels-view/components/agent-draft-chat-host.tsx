import { ViewShell } from '@app/components/view-shell';
import type { AgentCreatorHost } from '@app/features/agent-creator/agent-creator-view';
import { TeammateSidebarFrame } from '@app/features/teammate-sidebar/views/teammate-sidebar';
import { ChannelDetailLayout } from '@channel/Channel/ChannelDetailLayout';

/**
 * Chat's detail around the agent creator, laid out as a DM's: the header
 * and conversation beside the teammate sidebar, which runs the full height.
 */
export const agentDraftChatHost: AgentCreatorHost = (parts) => (
  <TeammateSidebarFrame>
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
  </TeammateSidebarFrame>
);
