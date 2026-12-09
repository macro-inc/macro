import {
  SearchBar,
  useViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import type { SettingsTab } from '@core/constant/SettingsState';
import type { SettingsTabGroup } from '@core/constant/settingsTabsConfig';
import { pressHandlers } from '@ui';
import { children, For, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { SettingsSearchResult } from '../core/settings-search';
import { MachinesRequestBadge } from './machines-request-badge';
import { SettingsSearchResults } from './settings-search-results';

/**
 * Settings' inner navigation, laid out like every other view's sidebar: a
 * title bar, a search field, an optional action (inviting your team) above
 * the grouped section pills, and the pills themselves.
 */
export function SettingsSidebar(props: {
  groups: SettingsTabGroup[];
  results: SettingsSearchResult[];
  selectedResultId?: string;
  onSelectResult: (result: SettingsSearchResult) => void;
  /** Off on touch, which searches from the dock as other sidebars do. */
  searchable: boolean;
  searchQuery: string;
  onSearchQueryChange: (query: string) => void;
  isItemActive: (tab: SettingsTab) => boolean;
  onSelect: (tab: SettingsTab) => void;
  action?: JSX.Element;
}) {
  const shell = useViewShell();
  let root: HTMLDivElement | undefined;
  const closeOverlay = () => {
    if (!shell.aside.isOverlay()) return;
    const overlay = root?.closest<HTMLElement>('[data-view-shell-aside]');
    const panel = root?.closest<HTMLElement>('[data-settings-panel]');
    shell.aside.collapse();
    // Unmounting or making the overlay inert drops focus to document.body
    // (immediately under reduced motion, or after the exit animation); move
    // focus to the panel unless selection focused a target outside the overlay.
    queueMicrotask(() => {
      if (!panel?.isConnected) return;
      const active = document.activeElement;
      if (
        !active ||
        active === document.body ||
        !panel.contains(active) ||
        overlay?.contains(active)
      ) {
        panel.focus({ preventScroll: true });
      }
    });
  };
  const action = children(() => props.action);
  return (
    <ViewSidebar.Root
      reorderId="settings"
      ref={root}
      aria-label={t('settingsNav.settingsNavigation')}
    >
      <ViewSidebar.Header>
        <div class="flex min-w-0 items-center gap-1">
          <ViewSidebar.CloseButton class="shrink-0" />
          <ViewSidebar.Title>{t('settingsNav.settings')}</ViewSidebar.Title>
        </div>
      </ViewSidebar.Header>

      <Show when={props.searchable}>
        <ViewSidebar.Primary>
          <SearchBar
            label={t('settingsNav.searchSettings')}
            placeholder={t('settingsNav.searchSettings')}
            autocomplete="off"
            value={props.searchQuery}
            onValueChange={props.onSearchQueryChange}
            size="sm"
            onEscape={() => props.onSearchQueryChange('')}
            onKeyDown={(event) => {
              if (event.key === 'ArrowDown') {
                const first =
                  root?.querySelector<HTMLButtonElement>('nav button');
                if (first) {
                  event.preventDefault();
                  first.focus();
                }
              }
            }}
          />
        </ViewSidebar.Primary>
      </Show>

      <ViewSidebar.Content>
        {/* Search results replace the pills, so they replace the action too. */}
        <Show when={action() && !props.searchQuery.trim()}>
          <ViewSidebar.Section
            id="team-actions"
            label={t('settingsNav.teamActions')}
            pinned
          >
            <ViewSidebar.Nav aria-label={t('settingsNav.teamActions')}>
              {action()}
            </ViewSidebar.Nav>
          </ViewSidebar.Section>
        </Show>
        <Show
          when={!props.searchQuery.trim()}
          fallback={
            <SettingsSearchResults
              results={props.results}
              selectedId={props.selectedResultId}
              onSelect={(result) => {
                closeOverlay();
                props.onSelectResult(result);
              }}
            />
          }
        >
          <Show
            when={props.groups.length > 0}
            fallback={
              <div class="py-4 text-center text-sm text-ink-muted">
                {t('settingsNav.noSettingsFound')}
              </div>
            }
          >
            <For each={props.groups}>
              {(group) => (
                <ViewSidebar.Section
                  id={group.id}
                  label={group.label}
                  class="flex min-w-0 flex-col gap-0.5"
                >
                  <ViewSidebar.SectionHeader>
                    <h2 class="flex h-7 min-w-0 items-center px-(--sidebar-item-inset) text-xs font-medium text-ink/50">
                      <span class="truncate">{group.label}</span>
                    </h2>
                  </ViewSidebar.SectionHeader>
                  <ViewSidebar.Nav aria-label={group.label}>
                    <For each={group.items}>
                      {(item) => {
                        const press = pressHandlers(() =>
                          props.onSelect(item.tab)
                        );
                        return (
                          <ViewSidebar.Item
                            active={props.isItemActive(item.tab)}
                            class="text-ink"
                            onMouseDown={press.onMouseDown}
                            onClick={(event) => {
                              press.onClick(event);
                              // Close after release so mousedown does not
                              // unmount the overlay and let click land behind it.
                              closeOverlay();
                            }}
                          >
                            <ViewSidebar.Icon>
                              <Dynamic component={item.icon} class="size-4" />
                            </ViewSidebar.Icon>
                            <span class="truncate">{item.label}</span>
                            <Show when={item.tab === 'Harness'}>
                              <MachinesRequestBadge />
                            </Show>
                          </ViewSidebar.Item>
                        );
                      }}
                    </For>
                  </ViewSidebar.Nav>
                </ViewSidebar.Section>
              )}
            </For>
          </Show>
        </Show>
      </ViewSidebar.Content>
    </ViewSidebar.Root>
  );
}
