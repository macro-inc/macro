import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import type { TeammateSubject } from './context/teammate-sidebar';
import { MobileTeammateSidebar } from './views/mobile/teammate-sidebar';
import { DesktopTeammateSidebar } from './views/teammate-sidebar-panel';

/** The sidebar itself: a resizable column on desktop, a bottom sheet on touch. */
export function TeammateSidebarPanel(props: {
  subject: TeammateSubject;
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
          subject={props.subject}
          zoneId={props.zoneId}
          docked={props.docked}
          paneWidth={props.paneWidth}
        />
      }
    >
      <MobileTeammateSidebar subject={props.subject} />
    </Show>
  );
}
