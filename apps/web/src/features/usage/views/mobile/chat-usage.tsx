import { createSignal, Show } from 'solid-js';
import { ChatUsageDialog } from '../../components/chat-usage-dialog';
import { ChatUsageMeter } from '../../components/chat-usage-meter';
import type { ChatUsage } from '../../core/chat-usage';

/**
 * Touch: the ring alone shows usage, and pressing it opens a dismissible
 * dialog with the details. No notice: a line above the composer would cost
 * scarce room for as long as usage stays low, often weeks.
 */
export function mobileChatUsage(
  usage: () => ChatUsage | undefined,
  openSettings: () => void
) {
  const [details, setDetails] = createSignal(false);
  return {
    meter: () => (
      <Show when={usage()}>
        {(value) => (
          <>
            <ChatUsageMeter usage={value()} onOpen={() => setDetails(true)} />
            <ChatUsageDialog
              open={details()}
              usage={value()}
              onClose={() => setDetails(false)}
              onViewUsage={() => {
                setDetails(false);
                openSettings();
              }}
            />
          </>
        )}
      </Show>
    ),
    notice: () => null,
  };
}
