import '../../../src/index.css';
import {
  type CrmContext,
  CrmProvider,
} from '@app/features/crm/context/crm-context';
import { DomainBlocklist } from '@app/features/crm/views/email-privacy';
import { SettingsSearchTarget } from '@app/features/settings/components/settings-search-target';
import {
  SettingsCard,
  SettingsPage,
  SettingsSection,
} from '@app/features/settings/primitives';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { themeCssVars } from '@app/features/theme/utils/themeCssVars';
import {
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import {
  activeScope,
  hotkeyScopeTree,
  setActiveScope,
} from '@core/hotkey/state';
import { setSettingsTarget, settingsTarget } from '@core/signal/settingsTab';
import { Dialog } from '@ui';
import { createEffect, createSignal, onMount, Show } from 'solid-js';
import { render } from 'solid-js/web';

function SettingsSearchTargetFixture() {
  useHotKeyRoot();
  const [activeTab, setActiveTab] = createSignal<'account' | 'crm' | undefined>(
    'crm'
  );
  const [showMemberSkeleton, setShowMemberSkeleton] = createSignal(true);
  const [showBlockedDomains, setShowBlockedDomains] = createSignal(true);
  const [memberAccessHeight, setMemberAccessHeight] = createSignal(0);
  const [domains, setDomains] = createSignal(['blocked.example.com']);
  const [searchResult, setSearchResult] = createSignal<{ target: string }>();
  const [escapeCount, setEscapeCount] = createSignal(0);
  const [dialogOpen, setDialogOpen] = createSignal(false);
  const [attachHotkeys, settingsHotkeyScope] = useHotkeyDOMScope('settings');
  let panelRef: HTMLDivElement | undefined;
  let sidebarSearchRef: HTMLInputElement | undefined;
  let sidebarNavRef: HTMLButtonElement | undefined;

  createEffect(() => {
    if (!settingsTarget()) return;
    if (panelRef?.getAttribute('data-hotkey-scope') === settingsHotkeyScope) {
      setActiveScope(settingsHotkeyScope);
    }
  });

  onMount(() => {
    if (!panelRef) return;
    attachHotkeys(panelRef);
    setActiveScope(settingsHotkeyScope);
    if (!settingsTarget()) panelRef.focus();
  });

  registerHotkey({
    hotkey: 'escape',
    scopeId: settingsHotkeyScope,
    description: 'Close settings',
    keyDownHandler: () => {
      setEscapeCount((count) => count + 1);
      setActiveTab(undefined);
      return true;
    },
  });

  const crmContext = {
    createNavigation: () => ({
      leaveDeleted: async () => {},
      splitId: undefined,
      openWithSplit: () => {},
      openEntity: () => {},
    }),
  } as unknown as CrmContext;

  const privacySource = {
    query: {
      isPending: false,
      isSuccess: true,
      isLoading: false,
      isError: false,
      refetch: async () => {},
      get data() {
        return {
          enabled: true,
          mailboxEmail: 'owner@example.com',
          mailboxLinkId: 'link-1',
          teamDomains: domains(),
          personalDomains: [],
          canRemoveTeamDomains: true,
          teamDomainWarnings: {},
          personalDomainWarnings: {},
          archivedTeamDomains: {},
        };
      },
    },
    update: {
      isPending: false,
      mutate: () => {},
    },
    createExcludedThreads: () => ({
      data: undefined,
      isPending: false,
      isSuccess: false,
      isLoading: false,
      isError: false,
      refetch: async () => {},
    }),
  } as unknown as ReturnType<CrmContext['createEmailPrivacy']>;

  return (
    <CrmProvider value={crmContext}>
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
            onClick={() =>
              setSettingsTarget({
                target: 'blocked-domains',
              })
            }
          >
            Open blocked domains section target
          </button>
          <button type="button" onClick={() => setDialogOpen(true)}>
            Open standalone privacy dialog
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
          <button
            type="button"
            onClick={() => {
              setActiveTab(undefined);
              setShowBlockedDomains(true);
              setSearchResult({ target: 'my-blocked-domains' });
              setSettingsTarget({
                target: 'blocked-domains',
                focusSelector: 'input',
              });
              setActiveTab('crm');
            }}
          >
            Reopen CRM with retained search hit and target
          </button>
          <button
            type="button"
            onClick={() => {
              setActiveTab(undefined);
              setShowBlockedDomains(true);
              setSettingsTarget(undefined);
              setSearchResult({ target: 'my-blocked-domains' });
              setActiveTab('crm');
            }}
          >
            Reopen CRM with retained search hit only
          </button>
          <button
            type="button"
            onClick={() => {
              setActiveTab(undefined);
              setSearchResult(undefined);
              setShowBlockedDomains(false);
              setActiveScope('global');
              setSettingsTarget({
                target: 'blocked-domains',
                focusSelector: 'input',
              });
              setActiveTab('crm');
            }}
          >
            Open CRM pending blocked domains
          </button>
          <button
            type="button"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => setShowBlockedDomains(true)}
          >
            Show blocked domains section
          </button>
          <button
            type="button"
            onClick={() => {
              setShowBlockedDomains(true);
              setActiveTab('crm');
            }}
          >
            Remount CRM with blocked domains
          </button>
          <button
            type="button"
            onClick={() => {
              setSearchResult(undefined);
              setShowBlockedDomains(true);
              setActiveTab('account');
            }}
          >
            Open Account tab
          </button>
          <button
            type="button"
            onClick={() => {
              setSettingsTarget({
                target: 'blocked-domains',
                focusSelector: 'input',
              });
              setActiveTab('crm');
            }}
          >
            Forward blocked domains target to CRM
          </button>
          <button type="button" onClick={() => setActiveTab(undefined)}>
            Unmount page
          </button>
          <button
            type="button"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => {
              const scopeId = panelRef?.getAttribute('data-hotkey-scope');
              if (settingsTarget()) {
                if (scopeId && hotkeyScopeTree.has(scopeId)) {
                  setActiveScope(scopeId);
                }
                return;
              }
              panelRef?.focus({ preventScroll: true });
            }}
          >
            Run focusSettingsPanel
          </button>
          <output data-testid="target-state">
            {settingsTarget()?.target ?? 'cleared'}
          </output>
          <output data-testid="escape-count">{escapeCount()}</output>
          <output data-testid="scope-active">
            {activeScope() === settingsHotkeyScope ? 'settings' : activeScope()}
          </output>
        </div>

        <div
          ref={panelRef}
          tabIndex={0}
          data-settings-panel
          class="relative flex min-h-0 flex-1 overflow-hidden outline-none"
        >
          <aside class="flex w-56 shrink-0 flex-col gap-2 border-r border-edge p-3">
            <input
              ref={sidebarSearchRef}
              type="search"
              aria-label="Search settings"
              placeholder="Search settings"
              class="settings-input w-full"
              onKeyDown={(event) => {
                if (event.key === 'ArrowDown') {
                  event.preventDefault();
                  sidebarNavRef?.focus();
                }
              }}
            />
            <button
              ref={sidebarNavRef}
              type="button"
              class="rounded px-2 py-1 text-left text-xs"
            >
              CRM navigation item
            </button>
          </aside>
          <div class="relative min-h-0 flex-1 overflow-hidden">
            <Show when={activeTab()} keyed>
              {(tab) => (
                <SettingsSearchTarget
                  result={tab === 'crm' ? searchResult() : undefined}
                >
                  <Show
                    when={tab === 'crm'}
                    fallback={
                      <SettingsPage title="Account">
                        <SettingsSection title="Profile">
                          <SettingsCard>
                            <div class="h-60 p-4">Account profile</div>
                          </SettingsCard>
                        </SettingsSection>
                      </SettingsPage>
                    }
                  >
                    <SettingsPage title="CRM">
                      <Show when={showMemberSkeleton()}>
                        <div
                          class="h-24 w-full"
                          data-testid="member-access-skeleton"
                        >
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
                          <div class="h-60 p-4">
                            <p>Sharing on</p>
                            <input
                              aria-label="Other settings text field"
                              class="settings-input mt-2"
                            />
                          </div>
                        </SettingsCard>
                      </SettingsSection>
                      <Show when={showBlockedDomains()}>
                        <DomainBlocklist source={privacySource} scope="team" />
                      </Show>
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
                  </Show>
                </SettingsSearchTarget>
              )}
            </Show>
          </div>
        </div>
        <Dialog open={dialogOpen()} onOpenChange={setDialogOpen}>
          <Dialog.Title>Standalone privacy dialog</Dialog.Title>
          <DomainBlocklist source={privacySource} scope="team" />
        </Dialog>
      </div>
    </CrmProvider>
  );
}

for (const [key, token] of Object.entries(themeCssVars(macroLightTheme))) {
  document.documentElement.style.setProperty(key, token);
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <SettingsSearchTargetFixture />, root);
