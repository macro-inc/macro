import { registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';

/**
 * Enter on Home's start screen moves into the chat composer, except on a
 * focused button or link, which answers Enter itself as a click would
 * (Filter Home, Search Home, a tutorial and its Dismiss), as the list beside
 * it leaves them Enter.
 */
export function registerHomeComposerEnter(
  scopeId: string,
  focusComposer: () => void
) {
  registerHotkey({
    hotkey: 'enter',
    scopeId,
    description: 'Focus Chat Input',
    hotkeyToken: TOKENS.block.focus,
    hide: true,
    keyDownHandler: (event) => {
      if (
        event?.target instanceof Element &&
        event.target.closest('button, a[href]')
      )
        return false;
      focusComposer();
      return true;
    },
  });
}
