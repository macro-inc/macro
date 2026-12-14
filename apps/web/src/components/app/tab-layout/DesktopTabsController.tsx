import { t } from '@app/lib/i18n';
import type { SplitRouter } from '@app/lib/split-router';
import { globalTabManager, setGlobalTabManager } from '@app/signal/tabLayout';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import { IS_MAC } from '@core/constant/isMac';
import { useUserId } from '@core/context/user';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { desktopTabsSupported } from '@core/util/platform';
import { onCleanup, Show } from 'solid-js';
import { installOpenInNewTabIntentTracker } from './open-in-tab-intent';
import {
  createTabManager,
  type TabLayoutHost,
  type TabManager,
} from './tab-manager';

export function registerTabHotkeys(tabManager: TabManager) {
  registerHotkey({
    hotkeyToken: TOKENS.tabs.new,
    hotkey: 'cmd+t',
    scopeId: 'global',
    description: () => t('tabs.newTab'),
    keyDownHandler: () => {
      tabManager.newTab();
      return true;
    },
    runWithInputFocused: true,
  });

  registerHotkey({
    hotkeyToken: TOKENS.tabs.close,
    hotkey: 'shift+cmd+w',
    scopeId: 'global',
    description: () => t('tabs.closeTab'),
    condition: () => tabManager.tabs().length > 1,
    keyDownHandler: () => {
      tabManager.closeTab(tabManager.activeTabId());
      return true;
    },
    runWithInputFocused: true,
  });

  // Cmd+Shift+T (Ctrl+Shift+T off macOS), as in a browser.
  registerHotkey({
    hotkeyToken: TOKENS.tabs.reopenClosed,
    hotkey: 'shift+cmd+t',
    scopeId: 'global',
    description: () => t('tabs.reopenClosedTab'),
    keyDownHandler: () => {
      tabManager.reopenClosedTab();
      return true;
    },
    runWithInputFocused: true,
  });

  // Ctrl+W, as in a browser. On macOS the native File > Close Tab menu item
  // owns Cmd+W (`close-tab-shortcut.ts`); Linux has no app menu, so the page
  // handles it. It never closes the window, since nothing did before.
  if (!IS_MAC) {
    registerHotkey({
      hotkey: 'cmd+w',
      scopeId: 'global',
      description: () => t('tabs.closeTab'),
      condition: () => tabManager.tabs().length > 1,
      keyDownHandler: () => {
        tabManager.closeTab(tabManager.activeTabId());
        return true;
      },
      runWithInputFocused: true,
      hide: true,
    });
  }

  registerHotkey({
    hotkeyToken: TOKENS.tabs.next,
    // Off macOS the Ctrl key registers as `cmd`, so Ctrl+Tab is `cmd+tab`.
    hotkey: IS_MAC ? 'ctrl+tab' : 'cmd+tab',
    scopeId: 'global',
    description: () => t('tabs.nextTab'),
    condition: () => tabManager.tabs().length > 1,
    keyDownHandler: () => {
      tabManager.activateNextTab(1);
      return true;
    },
    runWithInputFocused: true,
  });

  registerHotkey({
    hotkeyToken: TOKENS.tabs.previous,
    hotkey: IS_MAC ? 'ctrl+shift+tab' : 'shift+cmd+tab',
    scopeId: 'global',
    description: () => t('tabs.previousTab'),
    condition: () => tabManager.tabs().length > 1,
    keyDownHandler: () => {
      tabManager.activateNextTab(-1);
      return true;
    },
    runWithInputFocused: true,
  });

  // Browser-style arrows. Cmd+Opt+Arrow (Ctrl+Alt+Arrow on Linux) has no
  // text-editing meaning, so it switches tabs from fields and editors too.
  registerHotkey({
    hotkey: 'opt+cmd+arrowright',
    scopeId: 'global',
    description: () => t('tabs.nextTab'),
    condition: () => tabManager.tabs().length > 1,
    keyDownHandler: () => {
      tabManager.activateNextTab(1);
      return true;
    },
    runWithInputFocused: true,
    hide: true,
  });

  registerHotkey({
    hotkey: 'opt+cmd+arrowleft',
    scopeId: 'global',
    description: () => t('tabs.previousTab'),
    condition: () => tabManager.tabs().length > 1,
    keyDownHandler: () => {
      tabManager.activateNextTab(-1);
      return true;
    },
    runWithInputFocused: true,
    hide: true,
  });

  const tabNumbers = ['1', '2', '3', '4', '5', '6', '7', '8', '9'] as const;

  tabNumbers.forEach((key) => {
    const number = Number(key);

    registerHotkey({
      hotkeyToken: TOKENS.tabs.goTo[key],
      hotkey: `cmd+${key}`,
      scopeId: 'global',
      description: () =>
        number === 9 ? t('tabs.goToLastTab') : t('tabs.goToTab', { number }),
      condition: () => tabManager.tabByNumber(number) !== undefined,
      keyDownHandler: () => {
        const tab = tabManager.tabByNumber(number);
        if (!tab) return false;

        tabManager.activateTab(tab.id);
        return true;
      },
      runWithInputFocused: true,
      hide: true,
    });
  });
}

/** The split manager, or a page without splits (and so without blocks). */
type DesktopTabsHost = TabLayoutHost &
  Partial<Pick<SplitManager, 'getOrchestrator'>>;

function TabsOwner(props: {
  router: SplitRouter;
  manager: DesktopTabsHost;
  userId: string;
}) {
  const tabManager = createTabManager({
    router: props.router,
    manager: props.manager,
    userId: props.userId,
  });
  setGlobalTabManager(tabManager);
  // A shell switch can mount the next owner before this one is disposed.
  onCleanup(() => {
    if (globalTabManager() === tabManager) setGlobalTabManager(undefined);
  });
  // Not reset on cleanup: the last live tab's blocks are still mounted, and
  // the disposed scope keeps resolving to them. A page without splits has no
  // orchestrator to scope.
  props.manager.getOrchestrator?.().setBlockScope(tabManager.blockScope);
  onCleanup(installOpenInNewTabIntentTracker());
  registerTabHotkeys(tabManager);

  return null;
}

/**
 * Owns the desktop tab manager while tabs are enabled. Mounted by the split
 * layout provider and by full-screen pages that keep the title bar (calls);
 * tab state is per user and resets on account changes.
 */
export function DesktopTabsController(props: {
  router: SplitRouter;
  manager: DesktopTabsHost;
}) {
  const userId = useUserId();
  const enabled = desktopTabsSupported;

  return (
    <Show when={enabled() ? userId() : undefined} keyed>
      {(uid) => (
        <TabsOwner router={props.router} manager={props.manager} userId={uid} />
      )}
    </Show>
  );
}

/** A page without a split layout: tabs keep their stored titles and focus. */
export const NO_SPLITS_TAB_HOST: TabLayoutHost = {
  tabTitle: () => undefined,
  activeSplitId: () => undefined,
  getSplit: () => undefined,
  splits: () => [],
  activateSplit: () => {},
};
