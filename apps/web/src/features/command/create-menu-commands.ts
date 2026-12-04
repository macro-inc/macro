import { CREATE_MENU_COMMAND_SCOPE } from '@app/constants/hotkeys';
import { useHotkeyInterceptor } from '@app/signal/hotkeyRoot';
import { registerHotkey } from '@core/hotkey/hotkeys';
import PlusIcon from '@icon/system/regular/plus.svg';
import { createMenuOpen, launcherSearchMode } from './Launcher';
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
      keyDownHandler: item.keyDownHandler,
      icon: PlusIcon,
      tags: item.tags,
      keywords: item.keywords,
      hide: () => !(item.enabled?.() ?? true),
      runWithInputFocused: item.runWithInputFocused ?? true,
    });
  });

  // An open create menu in search mode never runs an item shortcut. While its
  // layout is still loading, this scope is active and its parent is the view
  // the menu opened over, so a key that no item claimed would reach that view
  // (where `e` marks done). Swallow every key but Escape and modified ones
  // until the menu takes focus.
  useHotkeyInterceptor((context) => {
    if (context.eventType !== 'keydown') return false;
    if (context.activeScopeId !== CREATE_MENU_COMMAND_SCOPE) return false;
    if (!createMenuOpen() || !launcherSearchMode()) return false;

    const { event } = context;
    if (event.key === 'Escape') return false;

    return !event.ctrlKey && !event.metaKey && !event.altKey;
  });
}
