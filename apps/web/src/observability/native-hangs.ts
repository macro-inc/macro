import { analytics } from '@app/lib/analytics';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { ResultAsync } from 'neverthrow';
import type { MainThreadHang } from './generated/native-hangs';

/** Emitted by the iOS watchdog when a hang report is waiting. */
const HANG_EVENT = 'native-main-thread-hang';
const SURFACE = 'native-main-thread-hangs';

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
export async function reportMainThreadHangs(): Promise<void> {
  // Native builds from before the watchdog lack the command.
  const hangs = await ResultAsync.fromPromise(
    invoke<MainThreadHang[]>('take_main_thread_hangs'),
    () => undefined
  );
  if (hangs.isErr()) return;
  for (const hang of hangs.value) {
    const attributes = hangAttributes(hang);
    analytics.track('native_main_thread_hang', attributes);
    Telemetry.recordSample(
      'native.main_thread.hang',
      attributes,
      hang.startedAtMs
    );
  }
}

/**
 * Reports hangs from before this document started, then each one as it ends.
 * See `tauri/src-tauri/README.md#main-thread-hangs`.
 */
export function startMainThreadHangReporting(): () => void {
  fireAndForget(reportMainThreadHangs(), SURFACE);
  const unlisten = listen(HANG_EVENT, () =>
    fireAndForget(reportMainThreadHangs(), SURFACE)
  );
  return () => fireAndForget(stopListening(unlisten), SURFACE);
}

async function stopListening(unlisten: Promise<UnlistenFn>): Promise<void> {
  const stop = await unlisten;
  // UnlistenFn returns the unlisten IPC promise despite its void type.
  fireAndForget(stop(), SURFACE);
}
