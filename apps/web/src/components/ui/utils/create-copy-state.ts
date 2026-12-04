import { debounce } from '@core/util/debounce';
import { createSignal, onCleanup } from 'solid-js';
import { announceCopied, cancelCopiedAnnouncement } from './announce-copied';

/**
 * Wait for a successful copy, announce it to screen readers, then reset
 * feedback after the last success.
 */
export function createCopyState() {
  const [copied, setCopied] = createSignal(false);
  const reset = debounce(() => setCopied(false), 1400);
  let pending = false;
  let disposed = false;

  onCleanup(() => {
    disposed = true;
    reset.clear();
  });

  async function copy(action: () => unknown) {
    if (pending || disposed) return;
    pending = true;

    try {
      const result = await action();
      if (disposed) return;

      setCopied(result !== false);
      if (result !== false) {
        reset();
        announceCopied();
      } else {
        reset.clear();
        cancelCopiedAnnouncement();
      }
    } catch {
      // Copy handlers report errors; failed copies never show success.
      if (!disposed) setCopied(false);
      reset.clear();
      cancelCopiedAnnouncement();
    } finally {
      pending = false;
    }
  }

  return { copied, copy };
}
