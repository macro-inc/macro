import { analytics } from '@app/lib/analytics';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { ResultAsync } from 'neverthrow';
import type { MainThreadHang } from './generated/native-hangs';

/** Emitted by the iOS watchdog when a hang report is waiting. */
const HANG_EVENT = 'native-main-thread-hang';
const SURFACE = 'native-main-thread-hangs';

/** The IPC and telemetry this reporter uses; tests pass their own. */
export type HangReportingPorts = {
  /** Resolves to a stop function, which resolves once unlistened. */
  listen: (onHang: () => void) => Promise<() => Promise<void> | void>;
  take: () => Promise<MainThreadHang[]>;
  report: (hang: MainThreadHang) => void;
};

const NATIVE_PORTS: HangReportingPorts = {
  listen: (onHang) => listen(HANG_EVENT, onHang),
  take: () => invoke<MainThreadHang[]>('take_main_thread_hangs'),
  report: (hang) => {
    const attributes = hangAttributes(hang);
    analytics.track('native_main_thread_hang', attributes);
    Telemetry.recordSample(
      'native.main_thread.hang',
      attributes,
      hang.startedAtMs
    );
  },
};

/**
 * Event attributes for one hang. Stacks are code locations (`image+0xoffset`
 * and exported symbol names), never user data.
 */
export function hangAttributes(hang: MainThreadHang) {
  return {
    duration_ms: hang.durationMs,
    started_at_ms: hang.startedAtMs,
    top_frame: hang.stack[0],
    stack: hang.stack.join('\n'),
    later_stack: hang.laterStack?.join('\n'),
  };
}

/** Sends the hangs the native app holds, each once: taking them clears them. */
export async function reportMainThreadHangs(
  ports: HangReportingPorts = NATIVE_PORTS
): Promise<void> {
  // Native builds from before the watchdog lack the command.
  const hangs = await ResultAsync.fromPromise(ports.take(), () => undefined);
  if (hangs.isErr()) return;
  for (const hang of hangs.value) ports.report(hang);
}

/**
 * Listens for hangs, then sends the ones from before this document started.
 * Listening first means no hang can end unseen between the two.
 * See `tauri/src-tauri/README.md#main-thread-hangs-ios`.
 */
export function startMainThreadHangReporting(
  ports: HangReportingPorts = NATIVE_PORTS
): () => void {
  let disposed = false;
  let stop: (() => Promise<void> | void) | undefined;
  const unlisten = () => {
    const pending = stop?.();
    if (pending) fireAndForget(pending, SURFACE);
  };
  async function initialize(): Promise<void> {
    const listening = await ResultAsync.fromPromise(
      ports.listen(() => fireAndForget(reportMainThreadHangs(ports), SURFACE)),
      () => undefined
    );
    if (listening.isErr()) return;
    stop = listening.value;
    if (disposed) {
      unlisten();
      return;
    }
    await reportMainThreadHangs(ports);
  }
  fireAndForget(initialize(), SURFACE);
  return () => {
    disposed = true;
    unlisten();
  };
}
