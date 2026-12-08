import { useViewShell, ViewShell } from '@app/components/view-shell';
import type { SettingsTab } from '@core/constant/SettingsState';
import { SETTINGS_TAB_GROUPS } from '@core/constant/settingsTabsConfig';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createMemo, createSignal, Show } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  type SettingsSearchResult,
  searchSettings,
} from '../core/settings-search';
import { SettingsPage, SettingsSection } from '../primitives';
import { SettingsSearchTarget } from './settings-search-target';
import { SettingsSidebar } from './settings-sidebar';

const GROUPS = SETTINGS_TAB_GROUPS.map((group) => ({
  ...group,
  items: group.items.filter((item) => item.tab !== 'Harness'),
})).filter((group) => group.items.length > 0);

function SettingsNavigationBar() {
  const shell = useViewShell();
  return (
    <Show when={shell.aside.isCollapsed() || shell.aside.isOverlay()}>
      <ViewShell.TopBar />
    </Show>
  );
}

function mountSettingsShell(shellWidth: number) {
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: HTMLElement) {
      const width = this.hasAttribute('data-view-shell') ? shellWidth : 0;
      return {
        x: 0,
        y: 0,
        top: 0,
        left: 0,
        right: width,
        bottom: 800,
        width,
        height: 800,
        toJSON: () => ({}),
      };
    }
  );

  const [activeTab, setActiveTab] = createSignal<SettingsTab>('Account');

  function Harness() {
    const [searchQuery, setSearchQuery] = createSignal('');
    const [searchSelection, setSearchSelection] =
      createSignal<SettingsSearchResult>();
    const results = createMemo(() => searchSettings(GROUPS, searchQuery()));

    const selectTab = (tab: SettingsTab) => {
      setSearchSelection(undefined);
      setActiveTab(tab);
    };

    return (
      <div tabIndex={0} data-settings-panel>
        <ViewShell.Root
          asidePreferenceKey="settings"
          resizable
          aside={{ preserveDuringResize: false }}
          main={{ preferredWidth: 960 }}
        >
          <ViewShell.Aside>
            <SettingsSidebar
              groups={GROUPS}
              results={results()}
              selectedResultId={
                searchSelection()?.tab === activeTab()
                  ? searchSelection()?.id
                  : undefined
              }
              onSelectResult={(result) => {
                selectTab(result.tab);
                setSearchSelection({ ...result });
              }}
              searchable
              searchQuery={searchQuery()}
              onSearchQueryChange={setSearchQuery}
              isItemActive={(tab) => activeTab() === tab}
              onSelect={selectTab}
            />
          </ViewShell.Aside>
          <ViewShell.Main class="relative">
            <SettingsNavigationBar />
            <SettingsSearchTarget
              result={
                searchSelection()?.tab === activeTab()
                  ? searchSelection()
                  : undefined
              }
            >
              <Show when={activeTab() === 'CRM'}>
                <SettingsPage title="CRM">
                  <SettingsSection title="Blocked domains">
                    <p>Excluded domains</p>
                  </SettingsSection>
                </SettingsPage>
              </Show>
              <Show when={activeTab() !== 'CRM'}>
                <SettingsPage title={activeTab()}>
                  <SettingsSection title="General">
                    <p>Settings section</p>
                  </SettingsSection>
                </SettingsPage>
              </Show>
            </SettingsSearchTarget>
          </ViewShell.Main>
        </ViewShell.Root>
      </div>
    );
  }

  const view = render(() => <Harness />);

  return { view, activeTab };
}

beforeEach(() => {
  const storage = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => storage.set(key, value),
    removeItem: (key: string) => storage.delete(key),
    clear: () => storage.clear(),
  });
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  if (!HTMLElement.prototype.scrollTo) {
    Object.defineProperty(HTMLElement.prototype, 'scrollTo', {
      configurable: true,
      value: () => {},
    });
  }
  Object.defineProperty(window, 'matchMedia', {
    configurable: true,
    value: () => ({
      matches: true,
      addEventListener: () => {},
      removeEventListener: () => {},
    }),
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('SettingsSidebar overlay navigation', () => {
  it('closes the narrow navigation overlay and focuses the target when picking a search result', async () => {
    const { activeTab } = mountSettingsShell(390);

    fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
    expect(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeTruthy();

    fireEvent.input(screen.getByRole('searchbox'), {
      target: { value: 'blocked' },
    });
    fireEvent.click(screen.getByRole('button', { name: /^Blocked domains/ }));
    await Promise.resolve();

    expect(activeTab()).toBe('CRM');
    expect(
      screen.queryByRole('button', { name: 'Close navigation backdrop' })
    ).toBeNull();
    const target = document.querySelector<HTMLElement>(
      '[data-settings-target="blocked-domains"]'
    );
    expect(target).toBeTruthy();
    expect(document.activeElement).toBe(target);
  });

  it('closes the narrow navigation overlay on release and returns focus to the panel when picking a section', async () => {
    const { activeTab } = mountSettingsShell(390);

    fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
    const crmItem = screen.getByRole('button', { name: 'CRM' });
    crmItem.focus();

    fireEvent.mouseDown(crmItem, { button: 0 });
    expect(activeTab()).toBe('CRM');
    expect(
      screen.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeTruthy();

    fireEvent.click(crmItem, { button: 0, detail: 1 });
    await Promise.resolve();

    expect(
      screen.queryByRole('button', { name: 'Close navigation backdrop' })
    ).toBeNull();
    const panel = document.querySelector<HTMLElement>('[data-settings-panel]');
    expect(document.activeElement).toBe(panel);
  });

  it('closes the narrow navigation overlay on keyboard section selection', async () => {
    const { activeTab } = mountSettingsShell(390);

    fireEvent.click(screen.getByRole('button', { name: 'Show navigation' }));
    const crmItem = screen.getByRole('button', { name: 'CRM' });
    crmItem.focus();

    fireEvent.click(crmItem, { button: 0, detail: 0 });
    await Promise.resolve();

    expect(activeTab()).toBe('CRM');
    expect(
      screen.queryByRole('button', { name: 'Close navigation backdrop' })
    ).toBeNull();
    const panel = document.querySelector<HTMLElement>('[data-settings-panel]');
    expect(document.activeElement).toBe(panel);
  });

  it('keeps docked navigation open on wide viewports when picking a search result or section', () => {
    const { activeTab } = mountSettingsShell(1200);

    expect(
      screen.getByRole('button', { name: 'Hide navigation' })
    ).toBeTruthy();

    fireEvent.input(screen.getByRole('searchbox'), {
      target: { value: 'blocked' },
    });
    fireEvent.click(screen.getByRole('button', { name: /^Blocked domains/ }));

    expect(activeTab()).toBe('CRM');
    expect(
      screen.getByRole('button', { name: 'Hide navigation' })
    ).toBeTruthy();
    expect(
      screen.queryByRole('button', { name: 'Show navigation' })
    ).toBeNull();

    fireEvent.input(screen.getByRole('searchbox'), {
      target: { value: '' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Account' }));

    expect(activeTab()).toBe('Account');
    expect(
      screen.getByRole('button', { name: 'Hide navigation' })
    ).toBeTruthy();
  });
});
