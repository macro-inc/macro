import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/**
 * Bridge to the bundled macrod daemon supervised by the desktop app's main
 * process: its status, for approving its pairings. Desktop only: callers gate
 * on `isDesktopPlatform()` before touching anything here.
 */

export type MacrodPhase =
  | 'stopped'
  | 'starting'
  | 'installing-adapter'
  | 'pairing'
  | 'running'
  | 'error';

/**
 * The part of the daemon snapshot the main process folds service events into
 * that the web reads: whether it is pairing, and with which code.
 */
export type MacrodStatus = {
  phase: MacrodPhase;
  /** Open pairing code awaiting approval, `XXXX-XXXX`. */
  pairingCode: string | null;
};

export function macrodStatus(): Promise<MacrodStatus> {
  return invoke<MacrodStatus>('macrod_status');
}

/** Subscribe to daemon snapshot changes; resolves to the unlisten function. */
export function onMacrodStatus(
  callback: (status: MacrodStatus) => void
): Promise<UnlistenFn> {
  return listen<MacrodStatus>('macrod-status', (event) =>
    callback(event.payload)
  );
}
