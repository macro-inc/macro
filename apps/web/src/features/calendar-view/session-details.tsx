import {
  SessionDetails,
  type SessionDetailsProps,
} from '@app/features/calendar/components/sessions/SessionDetails';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import { SessionDetailsSheet } from './views/mobile/session-details';
import { SessionDetailsPopover } from './views/session-details';

/** A block's details and inline time editor: popover on desktop, bottom sheet on touch. */
export function SessionDetailsOverlay(
  props: SessionDetailsProps & {
    anchor: () => HTMLElement | undefined;
    title: string;
    outsidePress?: 'event' | 'menu';
    onClose: () => void;
  }
) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={
        <SessionDetailsPopover
          anchor={props.anchor}
          title={props.title}
          outsidePress={props.outsidePress}
          onClose={props.onClose}
        >
          <SessionDetails {...props} />
        </SessionDetailsPopover>
      }
    >
      <SessionDetailsSheet {...props} />
    </Show>
  );
}
