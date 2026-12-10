import '../../../src/index.css';
import { useViewShell, ViewShell } from '@app/components/view-shell';
import { SettingsSearchTarget } from '@app/features/settings/components/settings-search-target';
import { SettingsSidebar } from '@app/features/settings/components/settings-sidebar';
import {
  type SettingsSearchResult,
  searchSettings,
} from '@app/features/settings/core/settings-search';
import {
  SettingsPage,
  SettingsSection,
} from '@app/features/settings/primitives';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { themeCssVars } from '@app/features/theme/utils/themeCssVars';
import type { SettingsTab } from '@core/constant/SettingsState';
import { SETTINGS_TAB_GROUPS } from '@core/constant/settingsTabsConfig';
import { createMemo, createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';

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

function SettingsNavigationFixture() {
  const [activeTab, setActiveTab] = createSignal<SettingsTab>('Account');
  const [searchQuery, setSearchQuery] = createSignal('');
  const [searchSelection, setSearchSelection] =
    createSignal<SettingsSearchResult>();
  const [underneathClicks, setUnderneathClicks] = createSignal(0);
  const results = createMemo(() => searchSettings(GROUPS, searchQuery()));

  const selectTab = (tab: SettingsTab) => {
    setSearchSelection(undefined);
    setActiveTab(tab);
  };

  return (
    <div
      class="flex h-screen w-screen flex-col bg-panel text-ink outline-none"
      tabIndex={0}
      data-settings-panel
    >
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
          <div class="relative min-h-0 flex-1 overflow-hidden">
            <SettingsSearchTarget
              result={
                searchSelection()?.tab === activeTab()
                  ? searchSelection()
                  : undefined
              }
            >
              <Show when={activeTab() === 'CRM'}>
                <SettingsPage title="CRM">
                  <SettingsSection title="Overview">
                    <button
                      type="button"
                      class="h-[420px] w-full text-left"
                      onClick={() => setUnderneathClicks((count) => count + 1)}
                    >
                      Underneath clicks: {underneathClicks()}
                    </button>
                  </SettingsSection>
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
          </div>
        </ViewShell.Main>
      </ViewShell.Root>
    </div>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');

if (new URLSearchParams(location.search).has('launcher')) {
  const { mountLauncherFixture } = await import('./launcher-fixture');
  mountLauncherFixture(root);
} else {
  for (const [key, token] of Object.entries(themeCssVars(macroLightTheme))) {
    document.documentElement.style.setProperty(key, token);
  }
  render(() => <SettingsNavigationFixture />, root);
}
