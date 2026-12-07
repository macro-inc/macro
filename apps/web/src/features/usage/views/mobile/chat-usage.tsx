import { createSignal, onCleanup, Show } from 'solid-js';
import { ChatUsageDialog } from '../../components/chat-usage-dialog';
import { ChatUsageMeter } from '../../components/chat-usage-meter';
import type { ChatUsage } from '../../core/chat-usage';

/** The dialog's phase: `closing` lasts until focus is back on the ring. */
type DialogPhase = 'closed' | 'open' | 'closing';

/**
 * Touch: the ring alone shows usage, and pressing it opens a dismissible
 * dialog with the details. No notice: a line above the composer would cost
 * scarce room for as long as usage stays low, often weeks. `open` holds from
 * the press until focus is back on the ring, so a composer that collapses on
 * blur stays open throughout.
 */
export function mobileChatUsage(
  usage: () => ChatUsage | undefined,
  openSettings: () => void
) {
  const [phase, setPhase] = createSignal<DialogPhase>('closed');
  let ring: HTMLButtonElement | undefined;
  const close = () => {
    if (phase() === 'open') setPhase('closing');
  };
  return {
    meter: () => (
      <Show when={usage()}>
        {(value) => {
          // Usage going away closes the dialog, so it can't reopen by itself.
          onCleanup(() => setPhase('closed'));
          return (
            <>
              <ChatUsageMeter
                ref={(element) => {
                  ring = element;
                }}
                usage={value()}
                onOpen={() => setPhase('open')}
              />
              <ChatUsageDialog
                open={phase() === 'open'}
                usage={value()}
                onClose={close}
                onViewUsage={() => {
                  close();
                  openSettings();
                }}
                onRestoreFocus={() => {
                  ring?.focus({ preventScroll: true });
                  setPhase('closed');
                }}
              />
            </>
          );
        }}
      </Show>
    ),
    notice: () => null,
    open: () => phase() !== 'closed',
  };
}
