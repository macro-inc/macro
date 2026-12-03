import { IS_MAC } from '@core/constant/isMac';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { isMobile } from '@core/mobile/isMobile';
import { fireAndForget } from '@core/util/fireAndForget';
import { type Accessor, createEffect, on, onCleanup } from 'solid-js';
import type { CallState } from '../CallContext';

export function canHoldToTalk(event?: KeyboardEvent) {
  if (!event || event.isComposing || event.repeat) return false;
  if (!(event.target instanceof Element)) return true;
  const interactive = event.target.closest(
    'input, textarea, select, button, summary, a[href], [role="button"], [role="textbox"], [role^="menuitem"], [role="option"], [role="tab"], [role="radio"], [role="checkbox"], [role="switch"], [role="combobox"], [role="listbox"], [role="slider"], [contenteditable]:not([contenteditable="false"])'
  );
  return !interactive;
}

/** Register only while the call view owns these shortcuts; leave the app sheet unchanged. */
export function createCallHotkeys(
  call: Pick<
    CallState,
    | 'isInCall'
    | 'isConnecting'
    | 'activeCallId'
    | 'room'
    | 'isAudioMuted'
    | 'hasRecordingConsent'
    | 'toggleAudio'
    | 'toggleVideo'
    | 'cancelMediaPermissionRecovery'
  >,
  fullscreen: { available: Accessor<boolean>; toggle: () => Promise<void> },
  scopeId: string
) {
  let hold:
    | { id: string; room: ReturnType<CallState['room']>; ready: Promise<void> }
    | undefined;
  let restoring = false;
  // Space held before recording consent: the notice opens on release, so the
  // held key can't press a button in the notice it opened.
  let consentHold: string | undefined;
  const askOnRelease = () => {
    const id = consentHold;
    consentHold = undefined;
    if (!id || call.activeCallId() !== id || call.hasRecordingConsent()) return;
    fireAndForget(call.toggleAudio(), 'call.push-to-talk.consent');
  };
  const release = () => {
    consentHold = undefined;
    const current = hold;
    hold = undefined;
    if (!current) return;
    call.cancelMediaPermissionRecovery('microphone');
    restoring = true;
    // Wait for the press capture, then restore mute only in the same call.
    // Keyup, focus loss, and teardown share this path, including failed captures.
    const restoreMute = async () => {
      try {
        await current.ready;
      } catch {
        // The press reports capture errors; restoration must still continue.
      }
      try {
        const sameCall = call.activeCallId() === current.id;
        const sameRoom = call.room() === current.room;
        if (!call.isInCall() || !sameCall || !sameRoom) return;
        if (!call.isAudioMuted()) await call.toggleAudio();
      } finally {
        restoring = false;
      }
    };
    fireAndForget(restoreMute(), 'call.push-to-talk.release');
  };
  createEffect(
    on(
      () => isMobile() || !call.isInCall(),
      (disabled) => {
        if (disabled) return;
        const common = {
          scopeId: 'global',
          hide: true,
          registrationType: 'add' as const,
          condition: () => call.isInCall() && !call.isConnecting(),
        };
        registerHotkey({
          ...common,
          hotkey: 'cmd+d',
          description: 'Mute or unmute',
          runWithInputFocused: true,
          keyDownHandler: (event) => {
            if (event?.repeat || restoring) return true;
            if (hold) release();
            else fireAndForget(call.toggleAudio(), 'call.shortcut.microphone');
            return true;
          },
        });
        registerHotkey({
          ...common,
          hotkey: 'shift+cmd+e',
          description: 'Turn camera on or off',
          runWithInputFocused: true,
          keyDownHandler: (event) => {
            if (!event?.repeat)
              fireAndForget(call.toggleVideo(), 'call.shortcut.camera');
            return true;
          },
        });
        registerHotkey({
          ...common,
          hotkey: IS_MAC ? 'ctrl+cmd+f' : 'f11',
          description: 'Enter or leave full screen',
          runWithInputFocused: true,
          keyDownHandler: (event) => {
            if (!fullscreen.available()) return false;
            if (!event?.repeat)
              fireAndForget(fullscreen.toggle(), 'call.shortcut.fullscreen');
            return true;
          },
        });
        registerHotkey({
          ...common,
          scopeId,
          hotkey: 'space',
          description: 'Hold to talk while muted',
          keyDownHandler: (event) => {
            if (event?.repeat) return !!hold || !!consentHold;
            if (!canHoldToTalk(event)) return false;
            if (hold || consentHold || restoring) return true;
            const id = call.activeCallId();
            if (!id || !call.isAudioMuted()) return false;
            if (!call.hasRecordingConsent()) {
              consentHold = id;
              return true;
            }
            const room = call.room();
            const ready = call.toggleAudio();
            hold = { id, room, ready };
            fireAndForget(ready, 'call.push-to-talk.press');
            return true;
          },
          keyUpHandler: () => {
            if (consentHold) askOnRelease();
            else release();
          },
        });
        window.addEventListener('blur', release);
        const onVisibility = () => {
          if (document.hidden) release();
        };
        document.addEventListener('visibilitychange', onVisibility);
        onCleanup(() => {
          release();
          window.removeEventListener('blur', release);
          document.removeEventListener('visibilitychange', onVisibility);
        });
      }
    )
  );
}
