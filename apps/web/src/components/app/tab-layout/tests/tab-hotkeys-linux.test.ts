import { useHotKeyRoot } from '@core/hotkey/hotkeys';
import { setActiveScope, setPressedKeys } from '@core/hotkey/state';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, test, vi } from 'vitest';
import { registerTabHotkeys } from '../DesktopTabsController';
import type { TabManager } from '../tab-manager';

// The Linux app: Ctrl is the command modifier, so the hotkey system reports
// it as `cmd`.
vi.mock('@core/constant/isMac', () => ({ IS_MAC: false }));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));

const disposers: (() => void)[] = [];

afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
  setActiveScope('global');
  setPressedKeys(new Set<string>());
});

function mountWithTabs(count: number) {
  const tabManager = {
    tabs: () => Array.from({ length: count }, (_, i) => ({ id: `t${i}` })),
    activeTabId: () => 't0',
    activateNextTab: vi.fn(),
    closeTab: vi.fn(),
    newTab: vi.fn(),
    reopenClosedTab: vi.fn(),
  };
  createRoot((dispose) => {
    disposers.push(dispose);
    useHotKeyRoot();
    registerTabHotkeys(tabManager as unknown as TabManager);
  });
  return tabManager;
}

function press(key: string, init: KeyboardEventInit = {}) {
  document.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'Control', ctrlKey: true, ...init })
  );
  if (init.shiftKey) {
    document.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Shift',
        ctrlKey: true,
        shiftKey: true,
      })
    );
  }
  document.dispatchEvent(
    new KeyboardEvent('keydown', { key, ctrlKey: true, ...init })
  );
}

describe('window tab hotkeys off macOS', () => {
  test('Ctrl+Tab and Ctrl+Shift+Tab cycle tabs', () => {
    const tabs = mountWithTabs(3);

    press('Tab');
    expect(tabs.activateNextTab).toHaveBeenLastCalledWith(1);

    setPressedKeys(new Set<string>());
    press('Tab', { shiftKey: true });
    expect(tabs.activateNextTab).toHaveBeenLastCalledWith(-1);
  });

  test('Ctrl+W closes the active tab, and does nothing with one tab', () => {
    const tabs = mountWithTabs(2);
    press('w');
    expect(tabs.closeTab).toHaveBeenCalledWith('t0');

    disposers.splice(0).forEach((dispose) => dispose());
    setPressedKeys(new Set<string>());
    const single = mountWithTabs(1);
    press('w');
    expect(single.closeTab).not.toHaveBeenCalled();
  });

  test('Ctrl+Shift+T reopens the last closed tab', () => {
    const tabs = mountWithTabs(1);
    press('T', { shiftKey: true });
    expect(tabs.reopenClosedTab).toHaveBeenCalledOnce();
  });
});
