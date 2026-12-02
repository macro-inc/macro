import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { TeamAgent } from '@service-auth/team-agents';
import { Show } from 'solid-js';
import { MobileTeammateSidebar } from './views/mobile/teammate-sidebar';
import { DesktopTeammateSidebar } from './views/teammate-sidebar-panel';

/** The sidebar itself: a resizable column on desktop, a bottom sheet on touch. */
export function TeammateSidebarPanel(props: {
  agent: TeamAgent;
  /** The frame's `Resize.Zone` id. */
  zoneId: string;
  /** Desktop: beside the conversation, or over it in a narrow pane. */
  docked: boolean;
  paneWidth: number;
}) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={
        <DesktopTeammateSidebar
          agent={props.agent}
          zoneId={props.zoneId}
          docked={props.docked}
          paneWidth={props.paneWidth}
        />
      }
    >
      <MobileTeammateSidebar agent={props.agent} />
    </Show>
  );
}
