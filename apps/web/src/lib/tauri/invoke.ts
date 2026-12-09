import { tapInvoke } from '@app/lib/devtools/tauri-ipc-tap';
import { invoke as tauriInvoke } from '@tauri-apps/api/core';

/**
 * Tauri's `invoke`, with each call reported to devtools while it records.
 * App code imports `invoke` from here, never from `@tauri-apps/api/core`:
 * Tauri defines its own entry point read-only, so devtools cannot see a call
 * that goes around this module.
 */
export const invoke = tapInvoke(tauriInvoke);
