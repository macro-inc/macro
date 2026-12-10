import {
  COMMAND_MENU_CATEGORY_LEADER_KEY,
  COMMAND_MENU_CATEGORY_SCOPE,
} from '@app/constants/hotkeys';
import { t } from '@app/lib/i18n';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import type { ValidHotkey } from '@core/hotkey/types';
import { CommandState } from './state';
import type { CategoryFilter } from './types';

const COMMAND_MENU_CATEGORY_HOTKEYS: Array<{
  category: CategoryFilter;
  hotkey: ValidHotkey;
  label: string;
}> = [
  {
    category: 'all',
    hotkey: 'l',
    get label() {
      return t('commandMenu.categoryAll');
    },
  },
  {
    category: 'commands',
    hotkey: 'm',
    get label() {
      return t('commandMenu.categoryCommands');
    },
  },
  {
    category: 'chats',
    hotkey: 'a',
    get label() {
      return t('commandMenu.categoryAgents');
    },
  },
  {
    category: 'documents',
    hotkey: 'f',
    get label() {
      return t('commandMenu.categoryFiles');
    },
  },
  {
    category: 'tasks',
    hotkey: 't',
    get label() {
      return t('commandMenu.categoryTasks');
    },
  },
  {
    category: 'channels',
    hotkey: 'c',
    get label() {
      return t('commandMenu.categoryChannels');
    },
  },
  {
    category: 'dms',
    hotkey: 'p',
    get label() {
      return t('commandMenu.categoryPeople');
    },
  },
];

/**
 * Registers the `o` leader and its `o` then letter category shortcuts.
 *
 * Kept out of Cmd+K (`hide: true` on the leader, no `surfaceNestedCommands`)
 * because they only switch Cmd+K tabs rather than opening views; the shortcut
 * sheet (`?`) still lists every `o` then letter sequence from the hidden leader.
 */
export function registerCommandMenuCategoryHotkeys(): void {
  registerHotkey({
    hotkey: COMMAND_MENU_CATEGORY_LEADER_KEY,
    scopeId: 'global',
    description: () => t('commands.openCategory'),
    keyDownHandler: () => true,
    activateCommandScopeId: COMMAND_MENU_CATEGORY_SCOPE,
    hide: true,
  });

  for (const item of COMMAND_MENU_CATEGORY_HOTKEYS) {
    registerHotkey({
      hotkey: item.hotkey,
      scopeId: COMMAND_MENU_CATEGORY_SCOPE,
      description: () =>
        t('commands.openCategoryNamed', { category: item.label }),
      keyDownHandler: () => {
        setActiveScope('global');
        CommandState.setCategoryFilter(item.category);
        CommandState.setQuery('');
        CommandState.setSelectedIndex(0);
        CommandState.open();
        return true;
      },
      runWithInputFocused: true,
    });
  }
}
