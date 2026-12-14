import { t } from '@app/lib/i18n';
import { globalTabManager } from '@app/signal/tabLayout';
import {
  ContextMenuContent,
  MenuItem,
  MenuSeparator,
} from '@core/component/ContextMenu';
import { InlineTitleEditor } from '@core/component/InlineTitleEditor';
import { TOKENS } from '@core/hotkey/tokens';
import { hasOverlayTitleBar } from '@core/util/platform';
import ArrowCounterClockwiseIcon from '@icon/system/regular/arrow-counter-clockwise.svg';
import PencilLineIcon from '@icon/system/regular/pencil-line.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import SquareSplitIcon from '@icon/system/regular/square-split-horizontal.svg';
import XIcon from '@icon/system/regular/x.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import {
  closestCenter,
  createSortable,
  DragDropProvider,
  DragDropSensors,
  SortableProvider,
} from '@thisbeyond/solid-dnd';
import { Button, cn, Tooltip, TruncatedText } from '@ui';
import { createEffect, createSignal, For, on, Show } from 'solid-js';
import type { DesktopTab, DesktopTabId, TabManager } from './tab-manager';

/** The strip's tabs in order, for moving focus between them. */
function tabsBeside(tab: HTMLElement): HTMLElement[] {
  const list = tab.closest('[role="tablist"]');
  if (!list) return [];
  return [...list.querySelectorAll<HTMLElement>('[role="tab"]')];
}

function TabItem(props: { tabManager: TabManager; tab: DesktopTab }) {
  const title = () => props.tabManager.tabTitle(props.tab) ?? t('tabs.newTab');
  const active = () => props.tabManager.activeTabId() === props.tab.id;
  const paneCount = () => props.tabManager.tabPaneCount(props.tab);
  const closable = () => props.tabManager.tabs().length > 1;
  const [renaming, setRenaming] = createSignal(false);
  // Drag a tab along the strip to reorder it (`DesktopTabStrip`'s provider).
  const sortable = createSortable(props.tab.id);
  // "Rename Tab" from the menu waits for the menu to finish closing, so its
  // focus return to the tab doesn't blur the name field straight away.
  let renameAfterMenu = false;
  // F2 renames from the keyboard; once the name field closes, focus goes back
  // to the tab instead of the page.
  let renameFromKeyboard = false;
  let ref!: HTMLDivElement;

  const startKeyboardRename = () => {
    renameFromKeyboard = true;
    setRenaming(true);
  };

  const exitRename = () => {
    setRenaming(false);
    if (!renameFromKeyboard) return;
    renameFromKeyboard = false;
    // Blur runs before focus lands on whatever was clicked; wait for it.
    requestAnimationFrame(() => {
      const focused = document.activeElement;
      if (ref.isConnected && (!focused || focused === document.body)) {
        ref.focus();
      }
    });
  };

  // Roving focus as in the ARIA tabs pattern: arrows and Home/End move focus
  // without switching tabs (a switch swaps every pane), Enter or Space
  // switches. Modified keys stay with the app's hotkeys and Shift+F10.
  const handleKeyDown = (event: KeyboardEvent) => {
    // Keys typed in the name field or on the close button aren't the tab's.
    if (event.target !== ref) return;
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
      return;
    }
    const tabs = tabsBeside(ref);
    const index = tabs.indexOf(ref);
    switch (event.key) {
      case 'ArrowLeft':
        tabs[(index - 1 + tabs.length) % tabs.length]?.focus();
        break;
      case 'ArrowRight':
        tabs[(index + 1) % tabs.length]?.focus();
        break;
      case 'Home':
        tabs[0]?.focus();
        break;
      case 'End':
        tabs.at(-1)?.focus();
        break;
      case 'Enter':
      case ' ':
        props.tabManager.activateTab(props.tab.id);
        break;
      case 'F2':
        startKeyboardRename();
        break;
      case 'Delete': {
        if (!closable()) return;
        const next = tabs[index + 1] ?? tabs[index - 1];
        props.tabManager.closeTab(props.tab.id);
        next?.focus();
        break;
      }
      default:
        return;
    }
    event.preventDefault();
  };

  // Tabs scroll once they shrink to their minimum width; keep the active one visible.
  createEffect(
    on(active, (isActive) => {
      if (isActive) ref.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    })
  );

  return (
    <ContextMenu>
      <ContextMenu.Trigger class="contents">
        <div
          ref={(element) => {
            ref = element;
            sortable.ref(element);
          }}
          {...sortable.dragActivators}
          role="tab"
          aria-selected={active()}
          tabIndex={active() ? 0 : -1}
          class={cn(
            'group flex h-8 min-w-[76px] max-w-72 flex-initial basis-72 items-center gap-1.5 rounded-md p-1 pl-2.5 text-xs select-none outline-none keyboard-focus:focus-visible:outline-2 keyboard-focus:focus-visible:outline-solid keyboard-focus:focus-visible:-outline-offset-2 keyboard-focus:focus-visible:outline-edge-focus',
            active()
              ? 'bg-active text-ink'
              : 'text-ink-muted not-touch:hover:bg-hover not-touch:hover:text-ink',
            sortable.isActiveDraggable && 'relative z-10 opacity-80'
          )}
          style={
            sortable.transform.x
              ? { transform: `translateX(${sortable.transform.x}px)` }
              : undefined
          }
          onClick={() => props.tabManager.activateTab(props.tab.id)}
          onKeyDown={handleKeyDown}
          onDblClick={(event) => {
            // A double-click on the close button isn't a rename.
            if ((event.target as Element).closest('button')) return;
            setRenaming(true);
          }}
          onAuxClick={(event) => {
            if (event.button === 1 && closable()) {
              props.tabManager.closeTab(props.tab.id);
            }
          }}
        >
          <Show when={paneCount() > 1}>
            <Tooltip
              label={t('tabs.splitCount', { count: paneCount() })}
              as="span"
            >
              <span class="flex shrink-0 items-center gap-0.5 text-2xs text-ink-extra-muted">
                <SquareSplitIcon class="size-3.5" />
                {paneCount()}
              </span>
            </Tooltip>
          </Show>
          <Show
            when={renaming()}
            fallback={
              <TruncatedText class="block min-w-0 flex-1" text={title()} />
            }
          >
            <span
              class="flex min-w-0 flex-1 select-text"
              // Pressing in the field selects text; it doesn't drag the tab.
              onMouseDown={(event) => event.stopPropagation()}
              onClick={(event) => event.stopPropagation()}
              onDblClick={(event) => event.stopPropagation()}
              onAuxClick={(event) => event.stopPropagation()}
              // Keep the field's own menu (paste) instead of the tab's.
              onContextMenu={(event) => event.stopPropagation()}
            >
              <InlineTitleEditor
                // Starts with the tab's own name (empty when it has none) over
                // its automatic title, so clearing the field resets it and
                // typing the automatic title pins it.
                value={props.tab.name ?? ''}
                placeholder={
                  props.tabManager.autoTitle(props.tab) ?? t('tabs.newTab')
                }
                allowEmpty
                ariaLabel={t('tabs.tabName')}
                onRename={(name) =>
                  props.tabManager.renameTab(props.tab.id, name)
                }
                class="w-full text-xs font-normal"
                autofocus
                onExit={exitRename}
              />
            </span>
          </Show>
          <Show when={closable()}>
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label={t('tabs.closeTab')}
              // Delete closes the focused tab; one Tab stop per strip.
              tabIndex={-1}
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
      </ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenuContent
          class="min-w-44 max-w-72"
          onCloseAutoFocus={(event) => {
            if (!renameAfterMenu) return;
            renameAfterMenu = false;
            event.preventDefault();
            queueMicrotask(() => setRenaming(true));
          }}
        >
          <MenuItem
            icon={PencilLineIcon}
            text={t('tabs.renameTab')}
            onClick={() => {
              renameAfterMenu = true;
            }}
          />
          <Show when={props.tab.name !== undefined}>
            <MenuItem
              icon={ArrowCounterClockwiseIcon}
              text={t('tabs.resetTabName')}
              onClick={() =>
                props.tabManager.renameTab(props.tab.id, undefined)
              }
            />
          </Show>
          <Show when={closable()}>
            <MenuSeparator />
            <MenuItem
              icon={XIcon}
              text={t('tabs.closeTab')}
              onClick={() => props.tabManager.closeTab(props.tab.id)}
            />
          </Show>
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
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
            <DragDropProvider
              collisionDetector={closestCenter}
              onDragEnd={({ draggable, droppable }) => {
                if (!droppable || draggable.id === droppable.id) return;
                const tabs = tabManager().tabs();
                tabManager().moveTab(
                  draggable.id as DesktopTabId,
                  tabs.findIndex((tab) => tab.id === droppable.id)
                );
              }}
            >
              <DragDropSensors />
              <SortableProvider
                ids={tabManager()
                  .tabs()
                  .map((tab) => tab.id)}
              >
                <For each={tabManager().tabs()}>
                  {(tab) => <TabItem tabManager={tabManager()} tab={tab} />}
                </For>
              </SortableProvider>
            </DragDropProvider>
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
