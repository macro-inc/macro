# Tauri IPC

Read when calling `invoke`, `listen`, `addPluginListener`, a plugin wrapper, or a Tauri `Channel` from web code.

Every IPC call returns a promise that can reject, including at teardown, when the native resource is often already gone.
The ast-grep rule `ts-/tsx-tauri-ipc-promise-handled` fails CI on an unhandled IPC promise (FE-56).

## Call only commands every binary has

The bundle ships OTA to native builds older than the code it was written against.

- **DO** add every command the bundle calls to `apps/web/native-commands.json`, matching the Tauri handlers.
- **DO** either raise the native floor through a release ([releases](releases.md)) or handle `Command … not found` from older binaries.
- **DO** probe an optional native feature and fall back when the probe rejects, so older binaries keep the web behavior without a floor raise ([release compatibility](release-compatibility.md#optional-native-plugins-that-do-not-raise-the-floor)).
- **DON'T** remove a fallback until the floor has been raised past every binary that lacks the command.

```ts
import { invoke } from '@tauri-apps/api/core';

/** Older installed binaries keep Web Share until the native bridge ships. */
export async function hasIosFileExport(): Promise<boolean> {
  try {
    return await invoke<boolean>('plugin:file-export|available');
  } catch {
    return false; // ✅ older binary: no such command
  }
}
```

## Handle every IPC promise

The rule covers `invoke`, `listen`, `addPluginListener`, `unregister`, and plugin wrappers.

- **DO** `await` the promise, return it, or pass it to `fireAndForget(promise, surface)` from `@core/util/fireAndForget` (FE-13 (solid)).
- **DO** start an unlisten with `fireAndForget(unlisten(), surface)`: `UnlistenFn` is typed `() => void` but returns the IPC promise, so the lint can't see it.
- **DO** await a listener that may still be pending at cleanup in a named helper, then fire its unlisten.
- **DON'T** call an unlisten bare in `onCleanup`; the ast-grep rule catches IPC chains returned from an `onCleanup` arrow, but plain unlisten calls still need review.

```ts
const SURFACE = 'desktop-close-tab';

const unlisten = window.listen(CLOSE_TAB_EVENT, () => { /* … */ });
onCleanup(() => fireAndForget(stopListening(unlisten), SURFACE));

async function stopListening(unlisten: Promise<UnlistenFn>): Promise<void> {
  const stop = await unlisten;
  // UnlistenFn returns the unlisten IPC promise despite its void type.
  fireAndForget(stop(), SURFACE);
}
```

## Channel handlers never throw

A throw inside a `Channel`'s `onmessage` handler stalls every later message on that channel.

- **DO** catch and log inside the handler, around each subscriber or step that can fail.
- **DO** ignore messages that arrive after cleanup with an early return.
- **DON'T** let a subscriber's error escape the channel callback.

```ts
const channel = new Channel<AudioOutputState>((state) => {
  if (cleaned) return;
  for (const subscriber of nativeSubscribers) {
    try {
      subscriber(state);
    } catch (error) {
      console.error('[audio-output] subscriber failed', error); // ✅ the channel keeps delivering
    }
  }
});
await invoke('plugin:call-kit|watch_audio_output', { channel });
```

