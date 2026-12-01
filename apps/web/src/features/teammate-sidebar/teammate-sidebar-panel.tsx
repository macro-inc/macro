import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { TeamAgent } from '@service-auth/team-agents';
import { Show } from 'solid-js';
import { MobileTeammateSidebar } from './views/mobile/teammate-sidebar';
import { DesktopTeammateSidebar } from './views/teammate-sidebar-panel';

/** The sidebar itself: a column on desktop, a bottom sheet on touch. */
export function TeammateSidebarPanel(props: {
  agent: TeamAgent;
  /** Desktop: beside the conversation, or over it in a narrow pane. */
  docked: boolean;
}) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={
        <DesktopTeammateSidebar agent={props.agent} docked={props.docked} />
      }
    >
      <MobileTeammateSidebar agent={props.agent} />
    </Show>
  );
}
