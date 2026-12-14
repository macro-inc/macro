import { Show } from 'solid-js';
import { ChatUsageMeter } from '../components/chat-usage-meter';
import { ChatUsageNotice } from '../components/chat-usage-notice';
import { type ChatUsage, isMeteredChatUsage } from '../core/chat-usage';

/**
 * Desktop: the meter opens Settings › Usage, and a notice above the composer
 * warns once usage runs low or out. An agent account has no meter, only the
 * notice that it has no Macro AI.
 */
export function desktopChatUsage(
  usage: () => ChatUsage | undefined,
  openSettings: () => void
) {
  const metered = () => {
    const value = usage();
    return isMeteredChatUsage(value) ? value : undefined;
  };
  return {
    meter: () => (
      <Show when={metered()}>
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
