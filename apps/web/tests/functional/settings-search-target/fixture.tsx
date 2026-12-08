import '../../../src/index.css';
import { SettingsSearchTarget } from '@app/features/settings/components/settings-search-target';
import {
  SettingsCard,
  SettingsPage,
  SettingsRow,
  SettingsSection,
} from '@app/features/settings/primitives';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { themeCssVars } from '@app/features/theme/utils/themeCssVars';
import { setSettingsTarget, settingsTarget } from '@core/signal/settingsTab';
import { createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';

function SettingsSearchTargetFixture() {
  const [mounted, setMounted] = createSignal(true);
  const [showMemberSkeleton, setShowMemberSkeleton] = createSignal(true);
  const [memberAccessHeight, setMemberAccessHeight] = createSignal(0);
  const [domains, setDomains] = createSignal(['blocked.example.com']);
  const [searchResult, setSearchResult] = createSignal<{ target: string }>();

  return (
    <div class="flex h-screen w-screen flex-col bg-panel text-ink">
      <div class="flex shrink-0 flex-wrap items-center gap-2 border-b border-edge p-2 text-xs">
        <button
          type="button"
          onClick={() =>
            setSettingsTarget({
              target: 'blocked-domains',
              focusSelector: 'input',
            })
          }
        >
          Open blocked domains target
        </button>
        <button
          type="button"
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => setShowMemberSkeleton(false)}
        >
          Collapse member access skeleton
        </button>
        <button
          type="button"
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => {
            setShowMemberSkeleton(false);
            setMemberAccessHeight(420);
            setDomains(
              Array.from(
                { length: 10 },
                (_, index) => `domain-${index}.example.com`
              )
            );
          }}
        >
          Grow sections above input
        </button>
        <button
          type="button"
          onClick={() => setSearchResult({ target: 'my-blocked-domains' })}
        >
          Pick My blocked domains search hit
        </button>
        <button
          type="button"
          onClick={() =>
            setSearchResult({ target: 'default-stages-for-new-pipelines' })
          }
        >
          Pick Default stages search hit
        </button>
        <button type="button" onClick={() => setMounted(false)}>
          Unmount page
        </button>
        <output data-testid="target-state">
          {settingsTarget()?.target ?? 'cleared'}
        </output>
      </div>

      <div class="relative min-h-0 flex-1 overflow-hidden">
        <Show when={mounted()}>
          <SettingsSearchTarget result={searchResult()}>
            <SettingsPage title="CRM">
              <Show when={showMemberSkeleton()}>
                <div class="h-24 w-full" data-testid="member-access-skeleton">
                  Loading member access
                </div>
              </Show>
              <Show when={memberAccessHeight() > 0}>
                <div
                  style={{ height: `${memberAccessHeight()}px` }}
                  data-testid="member-access-list"
                >
                  Who can use CRM
                </div>
              </Show>
              <SettingsSection title="Your email contribution">
                <SettingsCard>
                  <div class="h-60 p-4">Sharing on</div>
                </SettingsCard>
              </SettingsSection>
              <SettingsSection title="Blocked domains">
                <SettingsCard>
                  <For each={domains()}>
                    {(domain) => <SettingsRow label={domain} />}
                  </For>
                  <form class="flex gap-2 px-6 py-3">
                    <input
                      aria-label="Domain to block for the team"
                      class="settings-input min-w-0 flex-1"
                      placeholder="example.com"
                    />
                  </form>
                </SettingsCard>
              </SettingsSection>
              <SettingsSection title="My blocked domains">
                <SettingsCard>
                  <div class="h-64 p-4">Personal blocked domains</div>
                </SettingsCard>
              </SettingsSection>
              <SettingsSection title="Shared mailboxes">
                <SettingsCard>
                  <div class="h-56 p-4">Shared mailboxes</div>
                </SettingsCard>
              </SettingsSection>
              <SettingsSection title="Default stages for new pipelines">
                <SettingsCard>
                  <div class="h-[600px] p-4">Default stages</div>
                </SettingsCard>
              </SettingsSection>
            </SettingsPage>
          </SettingsSearchTarget>
        </Show>
      </div>
    </div>
  );
}

for (const [key, token] of Object.entries(themeCssVars(macroLightTheme))) {
  document.documentElement.style.setProperty(key, token);
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <SettingsSearchTargetFixture />, root);
