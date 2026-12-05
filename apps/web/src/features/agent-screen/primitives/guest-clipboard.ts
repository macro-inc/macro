import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { ResultAsync } from 'neverthrow';
import { onCleanup } from 'solid-js';

/** The guest's clipboard counts as the answer to a copy only this soon after it. */
export const COPY_WINDOW_MS = 2000;

/**
 * This computer's clipboard. `write` is called inside the copy's key event,
 * while the page has the person's activation, with the text still to come.
 */
export type LocalClipboard = {
  write: (text: Promise<string>) => Promise<void>;
};

async function textBlob(text: Promise<string>): Promise<Blob> {
  return new Blob([await text], { type: 'text/plain' });
}

/**
 * The browser's clipboard. A `ClipboardItem` takes the text as a promise,
 * so the write is made (and allowed) within the key event even though the
 * guest answers later; without one, the text is written once it arrives.
 */
export const BROWSER_CLIPBOARD: LocalClipboard = {
  async write(text) {
    if (typeof ClipboardItem !== 'undefined' && navigator.clipboard?.write) {
      await navigator.clipboard.write([
        new ClipboardItem({ 'text/plain': textBlob(text) }),
      ]);
      return;
    }
    await navigator.clipboard.writeText(await text);
  },
};

type Waiting = {
  resolve: (text: string) => void;
  reject: (reason: Error) => void;
  timer: ReturnType<typeof setTimeout>;
};

/**
 * Copying out of the guest while driving: the driver's Ctrl/Cmd+C (or X)
 * copies in the guest, whose clipboard comes back over the screen socket
 * (only to the driver, and never while a vault secret is on it: the
 * harness drops it). What comes back within `COPY_WINDOW_MS` of the copy is
 * written to this computer's clipboard; anything else is not.
 */
export function createGuestClipboard(options: { local?: LocalClipboard } = {}) {
  const local = options.local ?? BROWSER_CLIPBOARD;
  let waiting: Waiting | undefined;

  const giveUp = (reason: string) => {
    if (!waiting) return;
    clearTimeout(waiting.timer);
    waiting.reject(new Error(reason));
    waiting = undefined;
  };

  onCleanup(() => giveUp('closed'));

  const copyOut = async (text: Promise<string>) => {
    const span = Telemetry.span('computer.screen.copy_out');
    const written = await ResultAsync.fromPromise(local.write(text), () => 0);
    // Whether the guest answered in time tells a refused write apart.
    const answered = await ResultAsync.fromPromise(text, () => 0);
    let outcome = 'copied';
    if (answered.isErr()) outcome = 'no_answer';
    else if (written.isErr()) outcome = 'refused';
    span.setAttr('computer.screen.outcome', outcome);
    span.end();
  };

  return {
    /** The driver pressed Ctrl/Cmd+C or X: call within the key event. */
    copied() {
      giveUp('copied again');
      const text = new Promise<string>((resolve, reject) => {
        const timer = setTimeout(
          () => giveUp('no answer from the guest'),
          COPY_WINDOW_MS
        );
        waiting = { resolve, reject, timer };
      });
      fireAndForget(copyOut(text), 'agent-screen.copy-out');
    },
    /** The guest's clipboard, as the session hands it on (driving only). */
    received(text: string) {
      if (!waiting) return;
      clearTimeout(waiting.timer);
      waiting.resolve(text);
      waiting = undefined;
    },
  };
}

export type GuestClipboardController = ReturnType<typeof createGuestClipboard>;
