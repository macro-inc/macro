import { isMobile } from '@core/mobile/isMobile';
import { type JSX, Show } from 'solid-js';
import { SessionDetailsSheet } from './views/mobile/session-details';
import { SessionDetailsPopover } from './views/session-details';

/** A block's details: a popover beside it, or a sheet on a phone. */
export function SessionDetailsOverlay(props: {
  anchor: () => HTMLElement | undefined;
  title: string;
  onClose: () => void;
  children: JSX.Element;
}) {
  return (
    <Show
      when={isMobile()}
      fallback={
        <SessionDetailsPopover
          anchor={props.anchor}
          title={props.title}
          onClose={props.onClose}
        >
          {props.children}
        </SessionDetailsPopover>
      }
    >
      <SessionDetailsSheet title={props.title} onClose={props.onClose}>
        {props.children}
      </SessionDetailsSheet>
    </Show>
  );
}
