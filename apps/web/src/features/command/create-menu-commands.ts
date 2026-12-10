import { CREATE_MENU_COMMAND_SCOPE } from '@app/constants/hotkeys';
import { useHotkeyInterceptor } from '@app/signal/hotkeyRoot';
import { registerHotkey } from '@core/hotkey/hotkeys';
import PlusIcon from '@icon/system/regular/plus.svg';
import {
  createMenuSearchActive,
  interceptCreateMenuSearchKey,
} from './Launcher';
import type { CreatableBlock } from './types';

/**
 * Registers the create items under the `c` shortcut's command scope, which
 * runs them from the command menu and for a key pressed after `c` before the
 * create menu has mounted and taken focus, unless the menu is in search mode.
 */
export function useCreateMenuCommands(items: CreatableBlock[]) {
  items.forEach((item) => {
    registerHotkey({
      hotkeyToken: item.hotkeyToken,
      hotkey: item.hotkey,
      scopeId: CREATE_MENU_COMMAND_SCOPE,
      description: item.description,
      condition: () =>
        (item.condition?.() ?? true) && (item.enabled?.() ?? true),
      // Entries that deliberately share a key (the flagged agent pair) opt
      // into 'add' so both survive registration and the dispatcher picks the
      // one whose condition passes, rather than the later silently winning.
      registrationType: item.registrationType,
      keyDownHandler: (event) => {
        if (event && createMenuSearchActive()) return false;
        return item.keyDownHandler(event);
      },
      icon: PlusIcon,
      tags: item.tags,
      keywords: item.keywords,
      hide: () => !(item.enabled?.() ?? true),
      runWithInputFocused: item.runWithInputFocused ?? true,
    });
  });

  useHotkeyInterceptor((context) =>
    interceptCreateMenuSearchKey(
      context,
      context.activeScopeId === CREATE_MENU_COMMAND_SCOPE
    )
  );
}
