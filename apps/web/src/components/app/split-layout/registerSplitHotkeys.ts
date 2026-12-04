import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { IS_MAC } from '@core/constant/isMac';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import type { ValidHotkey } from '@core/hotkey/types';
import { isEditableInput } from '@core/util/isEditableInput';
import { isDesktopPlatform } from '@core/util/platform';
import type { SplitContent } from './layoutManager';
import { focusAdjacentSplit } from './layoutUtils';
import { canSpotlight } from './utils/canSpotlight';

/**
 * A focused control that uses Shift+Arrow itself keeps those keys: sliders,
 * and controls marked `data-owns-arrow-keys` (the database grid, the slide
 * stage and rail). App hotkeys see keys before the focused element does.
 */
function focusOwnsArrowKeys(event: KeyboardEvent | undefined) {
  if (!event?.key.startsWith('Arrow')) return false;

  return !!document.activeElement?.closest(
    '[data-owns-arrow-keys], [role="slider"]'
  );
}

/**
 * Back or Forward's keys. The desktop app adds Meta+Arrow: Cmd on the Mac,
 * listed first so tooltips show it, and the Windows or Super key elsewhere,
 * listed after Alt because Windows, GNOME and KDE snap windows with it by
 * default and the app never sees the key. The web leaves it to the browser.
 */
function historyHotkeys(
  arrow: 'arrowleft' | 'arrowright',
  optionKey: ValidHotkey
): ValidHotkey[] {
  if (!isDesktopPlatform()) return [optionKey];
  if (IS_MAC) return [`cmd+${arrow}`, optionKey];

  return [optionKey, `super+${arrow}`];
}

/**
 * Meta+Arrow in a text field or editor moves the caret to the start or end
 * of the line, including from a focused chip inside an editor (a mention,
 * which is not editable itself). A control that owns arrow keys keeps them
 * too, and so does one marked `data-owns-meta-arrow-keys` (a PDF turns
 * pages with them).
 */
function focusKeepsMetaArrow(event: KeyboardEvent | undefined) {
  if (!event?.key.startsWith('Arrow')) return false;

  const focused = document.activeElement;
  if (isEditableInput(focused)) return true;
  if (focusOwnsArrowKeys(event)) return true;

  return !!focused?.closest(
    '[contenteditable]:not([contenteditable="false"]), [data-owns-meta-arrow-keys]'
  );
}

export function registerSplitHotkeys(args: {
  splitHotkeyScope: string;
  insertSplit: (content: SplitContent) => void;
  closeSplit: () => void;
  toggleSpotlight: () => void;
  canGoBack: () => boolean;
  goBack: () => void;
  canGoForward: () => boolean;
  goForward: () => void;
  goToList: () => void;
  splitName: () => string;
  getSplitCount: () => number;
  isNotUnifiedList: () => boolean;
}) {
  const {
    splitHotkeyScope,
    closeSplit,
    toggleSpotlight,
    canGoBack,
    goBack,
    canGoForward,
    goForward,
    splitName,
    getSplitCount,
    isNotUnifiedList,
    goToList,
  } = args;
  registerHotkey({
    scopeId: splitHotkeyScope,
    hotkey: ['cmd+escape', 'opt+escape'],
    condition: () => isNotUnifiedList() || getSplitCount() > 1,
    description: () =>
      isNotUnifiedList() ? t('commands.backToList') : t('commands.closeSplit'),
    keyDownHandler: () => {
      if (isNotUnifiedList()) {
        goToList();
      } else if (getSplitCount() > 1) {
        closeSplit();
      }
      return true;
    },
    hotkeyToken: TOKENS.split.close,
    runWithInputFocused: true,
  });

  // Spotlight (maximize split) - legacy binding.
  registerHotkey({
    scopeId: splitHotkeyScope,
    hotkey: 'shift+escape',
    hotkeyToken: TOKENS.window.spotlight.toggle,
    description: () => t('commands.maximizeSplit', { name: splitName() }),
    condition: () => {
      const splitManager = globalSplitManager();
      if (!splitManager) return false;
      return canSpotlight(splitManager);
    },
    keyDownHandler: () => {
      toggleSpotlight();
      return true;
    },
    runWithInputFocused: true,
  });

  // History back/forward.
  registerHotkey({
    scopeId: splitHotkeyScope,
    hotkeyToken: TOKENS.split.go.back,
    hotkey: historyHotkeys('arrowleft', 'opt+['),
    condition: () => canGoBack(),
    description: () => t('commands.goBack'),
    keyDownHandler: (event) => {
      if (focusKeepsMetaArrow(event)) return false;
      goBack();
      return true;
    },
    runWithInputFocused: true,
  });

  registerHotkey({
    scopeId: splitHotkeyScope,
    hotkeyToken: TOKENS.split.go.forward,
    hotkey: historyHotkeys('arrowright', 'opt+]'),
    condition: () => canGoForward(),
    description: () => t('commands.goForward'),
    keyDownHandler: (event) => {
      if (focusKeepsMetaArrow(event)) return false;
      goForward();
      return true;
    },
    runWithInputFocused: true,
  });

  registerHotkey({
    hotkeyToken: TOKENS.window.focusSplitRight,
    hotkey: ['shift+l', 'shift+arrowright'],
    scopeId: splitHotkeyScope,
    description: () => t('commands.focusSplitRight'),
    condition: () => getSplitCount() > 1,
    keyDownHandler: (event) => {
      if (focusOwnsArrowKeys(event)) return false;
      focusAdjacentSplit('right');
      return true;
    },
    registrationType: 'add',
  });

  registerHotkey({
    hotkeyToken: TOKENS.window.focusSplitLeft,
    hotkey: ['shift+h', 'shift+arrowleft'],
    scopeId: splitHotkeyScope,
    description: () => t('commands.focusSplitLeft'),
    condition: () => getSplitCount() > 1,
    keyDownHandler: (event) => {
      if (focusOwnsArrowKeys(event)) return false;
      focusAdjacentSplit('left');
      return true;
    },
    registrationType: 'add',
  });

  registerHotkey({
    hotkeyToken: TOKENS.window.focusSplitDown,
    hotkey: ['shift+j', 'shift+arrowdown'],
    scopeId: splitHotkeyScope,
    description: () => t('commands.focusSplitDown'),
    condition: () => getSplitCount() > 1,
    keyDownHandler: (event) => {
      if (focusOwnsArrowKeys(event)) return false;
      focusAdjacentSplit('down');
      return true;
    },
    registrationType: 'add',
  });

  registerHotkey({
    hotkeyToken: TOKENS.window.focusSplitUp,
    hotkey: ['shift+k', 'shift+arrowup'],
    scopeId: splitHotkeyScope,
    description: () => t('commands.focusSplitUp'),
    condition: () => getSplitCount() > 1,
    keyDownHandler: (event) => {
      if (focusOwnsArrowKeys(event)) return false;
      focusAdjacentSplit('up');
      return true;
    },
    registrationType: 'add',
  });

  return {};
}
