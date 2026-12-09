import { HeaderIsland } from '@components/app/split-layout/components/HeaderIsland';
import Paperclip from '@icon/system/regular/paperclip.svg';
import Trash from '@icon/system/regular/trash.svg';
import { Button, SendButton } from '@ui';
import { type JSX, Show } from 'solid-js';

/** Shared header actions for new emails, replies, and forwards. */
export function MobileComposeActions(props: {
  discard?: { label: string; disabled: boolean; onDiscard: () => void };
  attachRef?: (element: HTMLButtonElement) => void;
  editingDisabled: boolean;
  scheduleControl?: JSX.Element;
  sendLabel: string;
  sendTooltip?: string;
  sendDisabled: boolean;
  sending: boolean;
  onSend: () => void;
}) {
  return (
    <HeaderIsland class="h-(--mobile-chrome-button-size) p-[5px]">
      <Show when={props.discard}>
        {(discard) => (
          <Button
            aria-label={discard().label}
            tooltip={discard().label}
            variant="ghost"
            size="icon-sm"
            disabled={discard().disabled}
            onClick={() => discard().onDiscard()}
          >
            <Trash class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
          </Button>
        )}
      </Show>
      <Show when={props.attachRef}>
        <Button
          aria-label="Attach"
          tooltip="Attach"
          ref={props.attachRef}
          variant="ghost"
          size="icon-sm"
          disabled={props.editingDisabled}
        >
          <Paperclip class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
        </Button>
      </Show>
      {props.scheduleControl}
      <SendButton
        tooltip={props.sendTooltip ?? props.sendLabel}
        aria-label={props.sendLabel}
        disabled={props.sendDisabled}
        pending={props.sending}
        onClick={props.onSend}
      />
    </HeaderIsland>
  );
}
