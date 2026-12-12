import { isTouchDevice } from '@core/mobile/isTouchDevice';

/**
 * Whether a key belongs to an input method still composing text. WebKit sends
 * the Enter that commits a candidate with `isComposing` false but keyCode 229.
 */
export function isComposing(event: KeyboardEvent): boolean {
  return event.isComposing || event.keyCode === 229;
}

/**
 * Whether a key in a multi-line prompt sends it: Enter, as in other composers.
 * Shift+Enter, an Enter that confirms an IME candidate, and Enter on a touch
 * keyboard (which has no Shift+Enter) add a new line instead.
 */
export function isSendKey(event: KeyboardEvent): boolean {
  return (
    event.key === 'Enter' &&
    !event.shiftKey &&
    !isComposing(event) &&
    !isTouchDevice()
  );
}
