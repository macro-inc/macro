import { fireAndForget } from '@core/util/fireAndForget';
import { createSignal } from 'solid-js';
import type { DriveRedesignHostActions } from '../context/drive-redesign-context';

type AskAi = DriveRedesignHostActions['askAi'];
type AskAiContext = Parameters<AskAi>[0];

/**
 * Starts Drive's Ask AI from a button and reports whether a request is still
 * opening, so the button can stay disabled until it settles.
 */
export function createDriveAskAi(askAi: AskAi, surface: string) {
  const [pending, setPending] = createSignal(false);

  async function askWhilePending(context: AskAiContext): Promise<void> {
    setPending(true);
    try {
      await askAi(context);
    } finally {
      setPending(false);
    }
  }

  const ask = (context: AskAiContext) => {
    if (pending()) return;
    fireAndForget(askWhilePending(context), surface);
  };

  return { pending, ask };
}
