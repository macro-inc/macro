import {
  MobileSettingsProvider,
  useMobileSettings,
} from '@app/features/settings/context/mobile-settings';
import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
} from '@app/lib/split-router';
import { paneRoute } from '@app/routes/app-route';
import {
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { activeScope, setActiveScope } from '@core/hotkey/state';
import {
  setSettingsTarget,
  setActiveTabId as setSplitActiveTabId,
  activeTabId as splitActiveTabId,
} from '@core/signal/settingsTab';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useSettingsState } from './SettingsState';

const mocks = vi.hoisted(() => ({
  mobile: true,
  hasSettingsSplit: false,
  otherSplit: false,
  canGoBack: false,
  updateCurrentEntry: vi.fn(),
  goBackTo: vi.fn(),
  activateSplit: vi.fn(),
  removeSplit: vi.fn(),
  openWithSplit: vi.fn(),
  managerOpenWithSplit: vi.fn(),
  navigate: vi.fn(),
}));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => mocks.mobile }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => mocks.mobile,
}));
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => ({
    splits: () => [
      ...(mocks.otherSplit
        ? [{ id: 'app-split', content: { type: 'component', id: 'home' } }]
        : []),
      ...(mocks.hasSettingsSplit
        ? [
            {
              id: 'settings-split',
              content: { type: 'component', id: 'settings' },
            },
          ]
        : []),
    ],
    removeSplit: mocks.removeSplit,
    openWithSplit: mocks.managerOpenWithSplit,
    activateSplit: mocks.activateSplit,
    activeSplitId: () => undefined,
    getSplit: () => ({
      updateCurrentEntry: mocks.updateCurrentEntry,
      goBackTo: () => {
        mocks.goBackTo();
        return mocks.canGoBack;
      },
    }),
  }),
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => mocks,
}));
vi.mock('@solidjs/router', () => ({
  useNavigate: () => mocks.navigate,
}));
vi.mock('./settingsTabsConfig', () => ({
  settingsTabToSlug: (tab: string) => tab.toLowerCase(),
  settingsSlugToTab: () => undefined,
}));

function mountSettings() {
  let state!: ReturnType<typeof useSettingsState>;
  let mobile!: ReturnType<typeof useMobileSettings>;
  function Probe() {
    state = useSettingsState();
    mobile = useMobileSettings();
    return (
      <output aria-label="Active settings page">
        {state.activeTabId() ?? 'index'}
      </output>
    );
  }
  render(() => (
    <MobileSettingsProvider>
      <Probe />
    </MobileSettingsProvider>
  ));
  return { state, mobile };
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.mobile = true;
  mocks.hasSettingsSplit = false;
  mocks.otherSplit = false;
  mocks.canGoBack = false;
  setSplitActiveTabId('Account');
  setSettingsTarget(undefined);
  setActiveScope('global');
});
afterEach(cleanup);

describe('settings entry points', () => {
  it('routes desktop tab selections without prewriting entries and retains A-B-A history', async () => {
    mocks.mobile = false;
    mocks.hasSettingsSplit = true;
    const { state } = mountSettings();
    const router = createSplitRouter({
      routes: {
        definitions: [{ id: 'settings', path: 'settings/:tab' }],
        defaultRoute: () => ({
          matches: [{ id: 'settings', params: { tab: 'account' } }],
        }),
      },
      history: createMemoryHistory('/settings/account'),
      paneStore: createMemoryPaneStore(),
      policy: {
        placeNewPane: () => ({ insertAt: 0 }),
        closeAction: () => ({ type: 'keep' }),
        activate: () => {},
      },
    });
    const pane = router.panes()[0]!;
    const currentTab = () =>
      router.entry(pane)?.location.route.matches[0]?.params.tab;
    const navigations: ReturnType<typeof router.navigatePane>[] = [];
    const navigateTab = (tab: string) => {
      expect(mocks.updateCurrentEntry).not.toHaveBeenCalled();
      navigations.push(
        router.navigatePane(pane, `/settings/${tab.toLowerCase()}`)
      );
    };
    state.selectTab('Appearance', navigateTab);
    state.selectTab('Account', navigateTab);
    await Promise.all(navigations);
    expect(router.history(pane)?.entries).toHaveLength(3);
    await router.navigatePane(pane, -1);
    expect(currentTab()).toBe('appearance');
    await router.navigatePane(pane, -1);
    expect(currentTab()).toBe('account');
    router.dispose();
  });

  it('ignores routed navigation when selecting a mobile sheet page', () => {
    const { state, mobile } = mountSettings();
    const navigateTab = vi.fn();
    state.selectTab('Appearance', navigateTab);
    expect(mobile.page()).toBe('Appearance');
    expect(navigateTab).not.toHaveBeenCalled();
  });
  it.each([true, false])(
    'requires the provider when mobile is %s',
    (mobile) => {
      mocks.mobile = mobile;
      function MissingProvider() {
        useSettingsState();
        return null;
      }
      expect(() => render(() => <MissingProvider />)).toThrow(
        'useMobileSettings requires MobileSettingsProvider'
      );
    }
  );

  it('opens the mobile index without replacing the page or changing its URL', () => {
    const { state, mobile } = mountSettings();
    state.toggleSettings();
    expect(state.settingsOpen()).toBe(true);
    expect(mobile.page()).toBeUndefined();
    expect(state.activeTabId()).toBeUndefined();
    expect(mocks.openWithSplit).not.toHaveBeenCalled();
    expect(mocks.navigate).not.toHaveBeenCalled();
  });

  it('opens requested sections, supports back, and resets the next session to the index', () => {
    const { state, mobile } = mountSettings();
    state.openSettings('Billing');
    expect(mobile.page()).toBe('Billing');
    state.selectTab('Appearance');
    expect(mobile.page()).toBe('Appearance');
    mobile.selectPage();
    expect(mobile.page()).toBeUndefined();
    expect(state.settingsOpen()).toBe(true);
    state.closeSettings();
    expect(state.settingsOpen()).toBe(false);
    state.openSettingsInSplit('Connected');
    expect(mobile.page()).toBe('Connected');
    state.toggleSettings();
    state.toggleSettings();
    expect(mobile.page()).toBeUndefined();
    expect(state.settingsOpen()).toBe(true);
    expect(mocks.openWithSplit).not.toHaveBeenCalled();
  });

  it('reads the same mobile page that entry points and sheet navigation select', () => {
    const { state, mobile } = mountSettings();
    const page = screen.getByLabelText('Active settings page');
    state.openSettings('Billing');
    expect(state.activeTabId()).toBe('Billing');
    expect(page.textContent).toBe('Billing');
    state.selectTab('Appearance');
    expect(state.activeTabId()).toBe('Appearance');
    expect(page.textContent).toBe('Appearance');
    mobile.selectPage('Connected');
    expect(state.activeTabId()).toBe('Connected');
    expect(page.textContent).toBe('Connected');
    mobile.selectPage();
    expect(state.activeTabId()).toBeUndefined();
    expect(page.textContent).toBe('index');
    expect(splitActiveTabId()).toBe('Account');
  });

  it('keeps selection in mobile state even when the sheet is closed', () => {
    const { state, mobile } = mountSettings();
    state.selectTab('Billing');
    expect(state.activeTabId()).toBe('Billing');
    expect(mobile.page()).toBe('Billing');
    expect(state.settingsOpen()).toBe(false);
    expect(splitActiveTabId()).toBe('Account');
    state.openSettings();
    expect(state.activeTabId()).toBeUndefined();
  });

  it('ignores a settings split when reading or closing the mobile sheet', () => {
    mocks.hasSettingsSplit = true;
    const { state } = mountSettings();
    expect(state.settingsOpen()).toBe(false);
    state.closeSettings();
    state.openSettings('Billing');
    expect(state.settingsOpen()).toBe(true);
    state.closeSettings();
    expect(state.settingsOpen()).toBe(false);
    expect(mocks.removeSplit).not.toHaveBeenCalled();
  });

  it('ignores retained mobile state when using desktop settings', () => {
    mocks.mobile = false;
    const { state, mobile } = mountSettings();
    mobile.openSettings('Billing');
    expect(state.settingsOpen()).toBe(false);
    expect(state.activeTabId()).toBe('Account');
    state.selectTab('Appearance');
    expect(state.activeTabId()).toBe('Appearance');
    expect(splitActiveTabId()).toBe('Appearance');
    expect(mobile.page()).toBe('Billing');
  });

  it('opens desktop settings in the active split like any other view', () => {
    mocks.mobile = false;
    const { state, mobile } = mountSettings();
    state.openSettings('Billing');
    expect(mobile.open()).toBe(false);
    expect(state.activeTabId()).toBe('Billing');
    expect(mocks.navigate).not.toHaveBeenCalled();
    expect(mocks.openWithSplit).toHaveBeenCalledWith(
      {
        type: 'component',
        id: 'settings',
        entryMetadata: {
          route: paneRoute({ id: 'settings', params: { tab: 'billing' } }),
        },
      },
      { allowDuplicate: false, mergeHistory: false }
    );
    state.openSettingsInSplit('Appearance');
    expect(mocks.openWithSplit).toHaveBeenLastCalledWith(
      {
        type: 'component',
        id: 'settings',
        entryMetadata: {
          route: paneRoute({ id: 'settings', params: { tab: 'appearance' } }),
        },
      },
      expect.objectContaining({ allowDuplicate: false, preferNewSplit: true })
    );
  });

  it('retargets and activates an already-open desktop settings split', () => {
    mocks.mobile = false;
    mocks.hasSettingsSplit = true;
    const { state } = mountSettings();
    state.openSettings('Billing');
    expect(state.activeTabId()).toBe('Billing');
    expect(mocks.updateCurrentEntry).toHaveBeenCalledTimes(1);
    expect(mocks.activateSplit).toHaveBeenCalledWith('settings-split');
    expect(mocks.openWithSplit).not.toHaveBeenCalled();
  });

  it('cancels pending panel focus when the settings owner unmounts', () => {
    vi.useFakeTimers();
    try {
      mocks.mobile = false;
      mocks.hasSettingsSplit = true;
      const { state } = mountSettings();
      state.openSettingsInSplit('Appearance');
      cleanup();

      const querySelector = vi.spyOn(document, 'querySelector');
      try {
        vi.advanceTimersByTime(20);
        expect(querySelector).not.toHaveBeenCalled();
      } finally {
        querySelector.mockRestore();
      }
    } finally {
      vi.useRealTimers();
    }
  });

  it('closes desktop settings by going back, or removing a shared split', () => {
    mocks.mobile = false;
    mocks.hasSettingsSplit = true;
    const { state } = mountSettings();

    mocks.canGoBack = true;
    state.closeSettings();
    expect(mocks.goBackTo).toHaveBeenCalledTimes(1);
    expect(mocks.navigate).not.toHaveBeenCalled();

    mocks.canGoBack = false;
    state.closeSettings();
    expect(mocks.navigate).toHaveBeenLastCalledWith('/home', {
      replace: true,
    });

    mocks.otherSplit = true;
    state.closeSettings();
    expect(mocks.removeSplit).toHaveBeenCalledWith('settings-split');
    expect(mocks.goBackTo).toHaveBeenCalledTimes(2);
  });

  it('restores mobile deep links by closing the pane or using Inbox alone', () => {
    mocks.hasSettingsSplit = true;
    const { state } = mountSettings();
    state.restoreMobileDeepLink();
    expect(mocks.navigate).toHaveBeenCalledWith('/home', { replace: true });
    mocks.otherSplit = true;
    state.restoreMobileDeepLink();
    expect(mocks.removeSplit).toHaveBeenCalledWith('settings-split');
  });

  it('activates the settings hotkey scope while a target loads without stealing input focus', () => {
    vi.useFakeTimers();
    try {
      mocks.mobile = false;
      mocks.hasSettingsSplit = true;
      let state!: ReturnType<typeof useSettingsState>;
      let settingsScope = '';
      let escapeCalls = 0;

      function SettingsScopeHarness() {
        useHotKeyRoot();
        state = useSettingsState();
        const [attachHotkeys, scopeId] = useHotkeyDOMScope('settings');
        settingsScope = scopeId;
        registerHotkey({
          hotkey: 'escape',
          scopeId,
          description: 'Close settings',
          keyDownHandler: () => {
            escapeCalls += 1;
            return true;
          },
        });
        return (
          <div data-split-id="settings-split">
            <div data-settings-panel tabIndex={0} ref={attachHotkeys}>
              <input aria-label="Domain to block for the team" />
            </div>
          </div>
        );
      }

      render(() => (
        <MobileSettingsProvider>
          <SettingsScopeHarness />
        </MobileSettingsProvider>
      ));

      // Pending target: focus stays untouched while the settings scope activates so Escape works.
      state.openSettings('CRM', {
        target: 'blocked-domains',
        focusSelector: 'input',
      });
      vi.advanceTimersByTime(20);
      expect(activeScope()).toBe(settingsScope);
      document.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })
      );
      expect(escapeCalls).toBe(1);

      // Revealed input: re-running focusSettingsPanel activates the scope without overriding input focus.
      const input = screen.getByLabelText('Domain to block for the team');
      input.focus();
      setActiveScope('global');
      state.openSettings('CRM', {
        target: 'blocked-domains',
        focusSelector: 'input',
      });
      vi.advanceTimersByTime(20);
      expect(activeScope()).toBe(settingsScope);
      expect(document.activeElement).toBe(input);
    } finally {
      vi.useRealTimers();
    }
  });
});
