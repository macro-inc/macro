import type { useHotKeyRoot } from '@core/hotkey/hotkeys';
import type { HotkeyInterceptor, KeypressContext } from '@core/hotkey/types';
import { createSignal, onCleanup, onMount } from 'solid-js';

export const [hotkeyRoot, setHotkeyRoot] =
  createSignal<ReturnType<typeof useHotKeyRoot>>();

/**
 * Subscribe to keypress events. Automatically cleans up on unmount.
 */
export function useSubscribeToKeypress(
  callback: (context: KeypressContext) => void
) {
  onMount(() => {
    const root = hotkeyRoot();
    if (!root) return;

    const cleanup = root.subscribeToKeypress(callback);
    onCleanup(cleanup);
  });
}

/**
 * Subscribe to hotkey interceptor events BEFORE command lookup.
 * The callback can consume the event or skip lookup and leave the browser
 * to handle it.
 * Automatically cleans up on unmount.
 */
export function useHotkeyInterceptor(callback: HotkeyInterceptor) {
  onMount(() => {
    const root = hotkeyRoot();
    if (!root) return;

    const cleanup = root.addHotkeyInterceptor(callback);
    onCleanup(cleanup);
  });
}
