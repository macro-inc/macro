import { t } from '@app/lib/i18n';
import { globalTabManager } from '@app/signal/tabLayout';
import { TOKENS } from '@core/hotkey/tokens';
import { hasOverlayTitleBar } from '@core/util/platform';
import PlusIcon from '@icon/system/regular/plus.svg';
import SquareSplitIcon from '@icon/system/regular/square-split-horizontal.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button, cn, Tooltip } from '@ui';
import { createEffect, For, on, Show } from 'solid-js';
import type { DesktopTab, TabManager } from './tab-manager';

function TabItem(props: { tabManager: TabManager; tab: DesktopTab }) {
  const title = () => props.tabManager.tabTitle(props.tab) ?? t('tabs.newTab');
  const active = () => props.tabManager.activeTabId() === props.tab.id;
  const paneCount = () => props.tabManager.tabPaneCount(props.tab);
  const closable = () => props.tabManager.tabs().length > 1;
  let ref!: HTMLDivElement;

  // Tabs scroll once they shrink to their minimum width; keep the active one visible.
  createEffect(
    on(active, (isActive) => {
      if (isActive) ref.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    })
  );

  return (
    <div
      ref={ref}
      role="tab"
      aria-selected={active()}
      class={cn(
        'group flex h-8 min-w-[76px] max-w-72 flex-initial basis-72 items-center gap-1.5 rounded-md p-1 pl-2.5 text-xs select-none',
        active()
          ? 'bg-active text-ink'
          : 'text-ink-muted not-touch:hover:bg-hover not-touch:hover:text-ink'
      )}
      onClick={() => props.tabManager.activateTab(props.tab.id)}
      onAuxClick={(event) => {
        if (event.button === 1 && closable()) {
          props.tabManager.closeTab(props.tab.id);
        }
      }}
    >
      <Show when={paneCount() > 1}>
        <Tooltip label={t('tabs.splitCount', { count: paneCount() })} as="span">
          <span class="flex shrink-0 items-center gap-0.5 text-2xs text-ink-extra-muted">
            <SquareSplitIcon class="size-3.5" />
            {paneCount()}
          </span>
        </Tooltip>
      </Show>
      <Tooltip label={title()} as="span" class="min-w-0 flex-1">
        <span class="block truncate">{title()}</span>
      </Tooltip>
      <Show when={closable()}>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label={t('tabs.closeTab')}
          class={cn(
            'shrink-0',
            !active() && 'invisible not-touch:group-hover:visible'
          )}
          onClick={(event) => {
            event.stopPropagation();
            props.tabManager.closeTab(props.tab.id);
          }}
        >
          <XIcon class="size-3.5" />
        </Button>
      </Show>
    </div>
  );
}

function tabListBasis(count: number) {
  return `calc(${count} * 18rem + ${count - 1} * 0.25rem)`;
}

/**
 * The browser-style tab strip: in the macOS title bar's center slot, or in
 * `DesktopTabRow` on Linux. Renders nothing
 * until the tab manager exists (desktop tabs enabled and a user signed in).
 */
export function DesktopTabStrip() {
  return (
    <Show when={globalTabManager()}>
      {(tabManager) => (
        <div
          data-desktop-tab-strip
          class="flex h-full min-w-0 flex-1 items-center gap-1 px-2"
        >
          <div
            role="tablist"
            aria-label={t('tabs.tablist')}
            class="scrollbar-hidden flex min-w-0 flex-initial items-center gap-1 overflow-x-auto"
            // Size the list from the tabs' 18rem basis plus gap-1, not from
            // their titles, so tab widths don't change as a title changes.
            style={{ 'flex-basis': tabListBasis(tabManager().tabs().length) }}
          >
            <For each={tabManager().tabs()}>
              {(tab) => <TabItem tabManager={tabManager()} tab={tab} />}
            </For>
          </div>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t('tabs.newTab')}
            tooltip={{ content: t('tabs.newTab'), hotkey: TOKENS.tabs.new }}
            onClick={() => tabManager().newTab()}
          >
            <PlusIcon class="size-4" />
          </Button>
          {/* Only the macOS overlay title bar may drag the window; Linux
              doesn't grant start_dragging, and its row sits under a native bar. */}
          <div
            data-tauri-drag-region={hasOverlayTitleBar() ? '' : undefined}
            class="h-full min-w-4 flex-1"
          />
        </div>
      )}
    </Show>
  );
}

/**
 * The tab strip as its own row, for desktop apps whose native title bar has no
 * room for it (Linux). Renders nothing while tabs are off.
 */
export function DesktopTabRow() {
  return (
    <Show when={!hasOverlayTitleBar() && globalTabManager()}>
      <div
        data-desktop-tab-row
        class="flex h-[40px] shrink-0 items-center select-none"
      >
        <DesktopTabStrip />
      </div>
    </Show>
  );
}
