import { Show } from 'solid-js';
import { ChatUsageMeter } from '../components/chat-usage-meter';
import { ChatUsageNotice } from '../components/chat-usage-notice';
import type { ChatUsage } from '../core/chat-usage';

/**
 * Desktop: the meter opens Settings › Usage, and a notice above the composer
 * warns once usage runs low or out.
 */
export function desktopChatUsage(
  usage: () => ChatUsage | undefined,
  openSettings: () => void
) {
  return {
    meter: () => (
      <Show when={usage()}>
        {(value) => <ChatUsageMeter usage={value()} onOpen={openSettings} />}
      </Show>
    ),
    notice: () => (
      <Show when={usage()}>
        {(value) => <ChatUsageNotice usage={value()} onOpen={openSettings} />}
      </Show>
    ),
    open: () => false,
  };
}
