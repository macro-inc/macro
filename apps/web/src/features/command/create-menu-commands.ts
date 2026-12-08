import { CREATE_MENU_COMMAND_SCOPE } from '@app/constants/hotkeys';
import { useHotkeyInterceptor } from '@app/signal/hotkeyRoot';
import { registerHotkey } from '@core/hotkey/hotkeys';
import PlusIcon from '@icon/system/regular/plus.svg';
import { createComputed, onCleanup } from 'solid-js';
import {
  bufferCreateMenuSearchKey,
  clearPendingCreateMenuSearch,
} from './core/pending-create-menu-search';
import {
  createMenuLayoutPending,
  createMenuOpen,
  launcherSearchMode,
} from './Launcher';
import type { CreatableBlock } from './types';

/**
 * Registers the create items under the `c` shortcut's command scope, which
 * runs them from the command menu and for a key pressed after `c` before the
 * create menu has mounted and taken focus, unless the menu is in search mode.
 */
export function useCreateMenuCommands(items: CreatableBlock[]) {
  createComputed(() => {
    if (!createMenuOpen() || !launcherSearchMode()) {
      clearPendingCreateMenuSearch();
    }
  });
  onCleanup(clearPendingCreateMenuSearch);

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

  // An open create menu in search mode never runs an item shortcut. Until its
  // layout mounts, a key after `c` would run its item from this scope or walk
  // up to the view the menu opened over (where `e` marks done); once the dialog
  // takes focus, it would reach the global scope (where `g` starts go-to); and
  // a key's release would hand the active scope back to that view. Keep typed
  // search text for the layout to consume on mount, and swallow
  // dispatched keys except Escape and Ctrl/Meta/Alt combinations until mount.
  // Releases with no keys still held skip interceptors and command lookup.
  useHotkeyInterceptor((context) => {
    if (!createMenuLayoutPending() || !launcherSearchMode()) return false;

    const { event } = context;
    if (event.key === 'Escape') return false;

    if (event.ctrlKey || event.metaKey || event.altKey) return false;
    if (context.eventType === 'keydown' && !event.isComposing) {
      bufferCreateMenuSearchKey(event.key);
    }
    return true;
  });
}
