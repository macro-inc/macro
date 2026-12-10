import { Telemetry } from '@macro-inc/observability';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/** A native `navigate` event: a deep link or a browser return opened the app. */
export type NavigateEvent = {
  path: string;
  query: string;
  fragment?: string;
};

type Hold = {
  latest?: NavigateEvent;
  listening: Promise<UnlistenFn | undefined>;
};

// Boot handoff, set before any component exists: the page that holds boot
// keeps links here until the router's listener takes them.
let hold: Hold | undefined;

/** Keep the latest link opened from now until `releaseHeldNavigation`. */
export function holdNavigation(): void {
  if (hold) return;
  const next: Hold = { listening: Promise.resolve(undefined) };
  next.listening = listenWhileHeld(next);
  hold = next;
}

/** Stop holding links, and return the latest one opened while held. */
export async function releaseHeldNavigation(): Promise<
  NavigateEvent | undefined
> {
  const released = hold;
  hold = undefined;
  if (!released) return undefined;
  const unlisten = await released.listening;
  unlisten?.();
  return released.latest;
}

async function listenWhileHeld(target: Hold): Promise<UnlistenFn | undefined> {
  try {
    return await listen<NavigateEvent>('navigate', (event) => {
      target.latest = event.payload;
    });
  } catch (error) {
    Telemetry.error(error, { surface: 'held-navigation' });
    return undefined;
  }
}
