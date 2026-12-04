import { registerHotkey } from '@core/hotkey/hotkeys';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { focusAdjacentSplit } from '../layoutUtils';
import { registerSplitHotkeys } from '../registerSplitHotkeys';

const platform = vi.hoisted(() => ({ desktop: false, mac: false }));

vi.mock('@core/util/platform', () => ({
  isDesktopPlatform: () => platform.desktop,
}));

vi.mock('@core/constant/isMac', () => ({
  get IS_MAC() {
    return platform.mac;
  },
}));

vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => undefined,
}));

vi.mock('@core/hotkey/hotkeys', () => ({
  registerHotkey: vi.fn(),
}));

vi.mock('@core/hotkey/tokens', () => ({
  TOKENS: {
    split: {
      close: 'split.close',
      go: { back: 'split.go.back', forward: 'split.go.forward' },
    },
    window: {
      spotlight: { toggle: 'window.spotlight.toggle' },
      focusSplitRight: 'window.focusSplitRight',
      focusSplitLeft: 'window.focusSplitLeft',
      focusSplitDown: 'window.focusSplitDown',
      focusSplitUp: 'window.focusSplitUp',
    },
  },
}));

vi.mock('../layoutUtils', () => ({
  focusAdjacentSplit: vi.fn(),
}));

vi.mock('../utils/canSpotlight', () => ({
  canSpotlight: () => false,
}));

const register = () =>
  registerSplitHotkeys({
    splitHotkeyScope: 'split=test',
    insertSplit: vi.fn(),
    closeSplit: vi.fn(),
    toggleSpotlight: vi.fn(),
    canGoBack: () => false,
    goBack: vi.fn(),
    canGoForward: () => false,
    goForward: vi.fn(),
    goToList: vi.fn(),
    splitName: () => 'Test',
    getSplitCount: () => 2,
    isNotUnifiedList: () => false,
  });

const historyKeys = () => {
  const calls = vi.mocked(registerHotkey).mock.calls;
  const keysOf = (token: string) =>
    calls.find(([options]) => options.hotkeyToken === token)?.[0].hotkey;

  return [keysOf('split.go.back'), keysOf('split.go.forward')];
};

const goBackHandler = () =>
  vi
    .mocked(registerHotkey)
    .mock.calls.find(
      ([options]) => options.hotkeyToken === 'split.go.back'
    )?.[0].keyDownHandler;

const focusDown = () =>
  vi
    .mocked(registerHotkey)
    .mock.calls.find(
      ([options]) => options.hotkeyToken === 'window.focusSplitDown'
    )?.[0].keyDownHandler;

describe('registerSplitHotkeys', () => {
  beforeEach(() => {
    vi.mocked(registerHotkey).mockClear();
    vi.mocked(focusAdjacentSplit).mockClear();
    document.body.innerHTML = '';
    platform.desktop = false;
    platform.mac = false;
  });

  it('adds Cmd+Arrow to Back and Forward in the macOS desktop app only', () => {
    platform.desktop = true;
    platform.mac = true;
    register();
    expect(historyKeys()).toEqual([
      ['cmd+arrowleft', 'opt+['],
      ['cmd+arrowright', 'opt+]'],
    ]);

    for (const [desktop, mac] of [
      [true, false],
      [false, true],
      [false, false],
    ]) {
      vi.mocked(registerHotkey).mockClear();
      platform.desktop = desktop;
      platform.mac = mac;
      register();
      expect(historyKeys()).toEqual([['opt+['], ['opt+]']]);
    }
  });

  it('leaves Shift+Arrow to a focused control that owns arrow keys', () => {
    register();
    document.body.innerHTML =
      '<div data-owns-arrow-keys><button id="cell"></button></div>';
    document.getElementById('cell')!.focus();

    const shiftDown = new KeyboardEvent('keydown', {
      key: 'ArrowDown',
      shiftKey: true,
    });
    expect(focusDown()?.(shiftDown)).toBe(false);
    expect(focusAdjacentSplit).not.toHaveBeenCalled();

    const shiftJ = new KeyboardEvent('keydown', { key: 'J', shiftKey: true });
    expect(focusDown()?.(shiftJ)).toBe(true);
    expect(focusAdjacentSplit).toHaveBeenCalledWith('down');
  });

  it('leaves Shift+Arrow to a focused slider', () => {
    register();
    document.body.innerHTML =
      '<div id="thumb" role="slider" tabindex="0"></div>';
    document.getElementById('thumb')!.focus();

    const shiftDown = new KeyboardEvent('keydown', {
      key: 'ArrowDown',
      shiftKey: true,
    });
    expect(focusDown()?.(shiftDown)).toBe(false);
    expect(focusAdjacentSplit).not.toHaveBeenCalled();
  });

  it('moves split focus with Shift+Arrow elsewhere', () => {
    register();
    document.body.innerHTML = '<button id="row"></button>';
    document.getElementById('row')!.focus();

    const shiftDown = new KeyboardEvent('keydown', {
      key: 'ArrowDown',
      shiftKey: true,
    });
    expect(focusDown()?.(shiftDown)).toBe(true);
    expect(focusAdjacentSplit).toHaveBeenCalledWith('down');
  });

  it('leaves Meta+Arrow to a focused text field, editor, grid or PDF', () => {
    const goBack = vi.fn();
    registerSplitHotkeys({
      splitHotkeyScope: 'split=test',
      insertSplit: vi.fn(),
      closeSplit: vi.fn(),
      toggleSpotlight: vi.fn(),
      canGoBack: () => true,
      goBack,
      canGoForward: () => false,
      goForward: vi.fn(),
      goToList: vi.fn(),
      splitName: () => 'Test',
      getSplitCount: () => 1,
      isNotUnifiedList: () => false,
    });
    document.body.innerHTML =
      '<input id="field" /><div id="editor" contenteditable="true">' +
      '<span id="mention" contenteditable="false" tabindex="0"></span></div>' +
      '<div data-owns-arrow-keys><button id="cell"></button></div>' +
      '<div data-owns-meta-arrow-keys tabindex="0" id="pdf"></div>';
    const metaLeft = new KeyboardEvent('keydown', {
      key: 'ArrowLeft',
      metaKey: true,
    });

    for (const id of ['field', 'editor', 'mention', 'cell', 'pdf']) {
      const element = document.getElementById(id)!;
      element.focus();
      expect(document.activeElement).toBe(element);
      expect(goBackHandler()?.(metaLeft)).toBe(false);
    }
    expect(goBack).not.toHaveBeenCalled();

    document.getElementById('field')!.focus();
    const optionBracket = new KeyboardEvent('keydown', {
      key: '[',
      altKey: true,
    });
    expect(goBackHandler()?.(optionBracket)).toBe(true);
    expect(goBack).toHaveBeenCalledTimes(1);
  });

  it('goes back with Meta+Arrow outside text fields', () => {
    const goBack = vi.fn();
    registerSplitHotkeys({
      splitHotkeyScope: 'split=test',
      insertSplit: vi.fn(),
      closeSplit: vi.fn(),
      toggleSpotlight: vi.fn(),
      canGoBack: () => true,
      goBack,
      canGoForward: () => false,
      goForward: vi.fn(),
      goToList: vi.fn(),
      splitName: () => 'Test',
      getSplitCount: () => 1,
      isNotUnifiedList: () => false,
    });
    document.body.innerHTML = '<button id="row"></button>';
    document.getElementById('row')!.focus();

    const metaLeft = new KeyboardEvent('keydown', {
      key: 'ArrowLeft',
      metaKey: true,
    });
    expect(goBackHandler()?.(metaLeft)).toBe(true);
    expect(goBack).toHaveBeenCalledTimes(1);
  });

  it('enables close shortcuts for multiple splits but not a sole list', () => {
    let splitCount = 1;
    registerSplitHotkeys({
      splitHotkeyScope: 'split=test',
      insertSplit: vi.fn(),
      closeSplit: vi.fn(),
      toggleSpotlight: vi.fn(),
      canGoBack: () => false,
      goBack: vi.fn(),
      canGoForward: () => false,
      goForward: vi.fn(),
      goToList: vi.fn(),
      splitName: () => 'Test',
      getSplitCount: () => splitCount,
      isNotUnifiedList: () => false,
    });

    const closeRegistration = vi.mocked(registerHotkey).mock.calls[0]?.[0];
    expect(closeRegistration?.hotkey).toEqual(['cmd+escape', 'opt+escape']);
    expect(closeRegistration?.condition?.()).toBe(false);

    splitCount = 2;
    expect(closeRegistration?.condition?.()).toBe(true);
  });
});
