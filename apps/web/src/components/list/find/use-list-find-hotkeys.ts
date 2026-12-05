import { t } from '@app/lib/i18n';
import { findInViewLists, isFeatureEnabled } from '@core/constant/featureFlags';
import { createHotkeyGroup, registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { HOTKEY_PRIORITY_HIGH } from '@core/hotkey/types';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { onCleanup } from 'solid-js';

/** Whether Cmd+F finds in lists here: the flag is on and there's a keyboard. */
export function listFindEnabled(): boolean {
  return isFeatureEnabled(findInViewLists) && !isTouchDevice();
}

/**
 * Registers Cmd+F to open a list's find bar, on the scope the list's own
 * search shortcut uses. It runs before that shortcut (which moves to
 * Cmd+Shift+F, see `useViewControlHotkeys`), so the list's search box only
 * takes Cmd+F where no find is mounted or the flag is off.
 */
export function useListFindHotkeys(options: {
  scopeId: string;
  find: { open: () => void };
  enabled?: () => boolean;
}) {
  const group = createHotkeyGroup();

  registerHotkey({
    hotkey: 'cmd+f',
    hotkeyToken: TOKENS.soup.find,
    scopeId: options.scopeId,
    description: () => t('listFind.findCommand'),
    condition: () => listFindEnabled() && (options.enabled?.() ?? true),
    keyDownHandler: () => {
      options.find.open();
      return true;
    },
    registrationType: 'add',
    runWithInputFocused: true,
    handlerPriority: HOTKEY_PRIORITY_HIGH,
  }).withGroup(group);

  onCleanup(() => group.dispose());
}
