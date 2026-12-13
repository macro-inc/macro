import { useCurrentDay } from '@core/signal/currentDay';
import {
  formatCompactMessageTime,
  formatFullDateTime,
  formatMessageTime,
} from '@core/util/date';
import { cn, Tooltip } from '@ui';
import { Show } from 'solid-js';

type MessageTimeProps = {
  /** Empty for a synced comment its provider gave no time for. */
  at: string;
  /** Today's time, else the day alone ('Nov 6'), for a narrow card. */
  compact?: boolean;
  class?: string;
};

/** When something in a conversation happened, with the whole date on hover. */
export function MessageTime(props: MessageTimeProps) {
  const currentDay = useCurrentDay();

  return (
    <Show when={props.at}>
      <Tooltip.Root placement="top">
        <Tooltip.Trigger
          as="time"
          class={cn('text-xs text-ink-extra-muted', props.class)}
          dateTime={props.at}
        >
          {(props.compact ? formatCompactMessageTime : formatMessageTime)(
            props.at,
            currentDay()
          )}
        </Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content>{formatFullDateTime(props.at)}</Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
    </Show>
  );
}
