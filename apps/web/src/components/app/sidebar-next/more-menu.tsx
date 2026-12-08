import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import {
  navigateToSidebarView,
  sidebarContent,
} from '@components/app/app-sidebar/sidebar';
import { useSplitLayout } from '@components/app/split-layout/layout';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import { cn, Dropdown } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { CustomizeSidebarModal } from './customize-sidebar-modal';
import {
  moreMenuItems,
  type NavItemGates,
  type SidebarNextMenuItem,
} from './nav-items';
import { RailItemFace } from './rail-item-face';
import { useSidebarPrefs } from './use-sidebar-prefs';

export type MoreMenuProps = {
  gates: NavItemGates;
  /** Rail items that don't fit the window's height, listed before hidden ones. */
  overflowItems: SidebarNextMenuItem[];
};

function navigateToItem(
  item: SidebarNextMenuItem,
  openWithSplit: ReturnType<typeof useSplitLayout>['openWithSplit'],
  analytics: ReturnType<typeof useAnalytics>,
  shiftKey: boolean
) {
  analytics.track('sidebar_click', { view: item.id });
  navigateToSidebarView({
    viewId: item.id,
    params: item.params,
    search: item.search,
    shiftKey,
    openWithSplit,
    referredFrom: 'sidebar',
  });
  globalSplitManager()?.returnFocus();
}

/**
 * The "More" menu button in the sidebar rail, shown below the main nav.
 * Lists rail items that don't fit, hidden items and Scheduling, expands or
 * collapses the rail, and opens the Customize sidebar modal.
 */
export function MoreMenu(props: MoreMenuProps) {
  const [customizeSidebarOpen, setCustomizeSidebarOpen] = createSignal(false);
  const analytics = useAnalytics();
  const layout = useSplitLayout();
  const { railExpanded, setRailExpanded } = useSidebarPrefs();
  const preloadItem = (item: SidebarNextMenuItem) =>
    layout.preloadContent(sidebarContent(item.id, item.params));
  const menuItems = () => [
    ...props.overflowItems,
    ...moreMenuItems(props.gates),
  ];

  // Capture shift key before onSelect fires (which omits the event)
  let shiftHeld = false;
  const captureSplitIntent = (event: PointerEvent | KeyboardEvent) => {
    shiftHeld = event.shiftKey;
  };

  return (
    <>
      <Dropdown placement="right-start" gutter={6}>
        <Dropdown.Trigger
          aria-label={t('nav.more')}
          variant="ghost"
          size="icon-md"
          class={cn(
            'shrink-0 cursor-default rounded-xl',
            railExpanded()
              ? 'aspect-auto h-10 w-full justify-start gap-0'
              : 'size-10'
          )}
          tooltip={{
            content: t('nav.moreOptions'),
            placement: 'right',
            disabled: railExpanded(),
          }}
          draggable={false}
          data-sidebar-next-item="more"
        >
          <RailItemFace label={t('nav.more')}>
            <DotsThreeIcon class="size-5" />
          </RailItemFace>
        </Dropdown.Trigger>
        <Dropdown.Content class="min-w-[14rem]">
          <Show when={menuItems().length > 0}>
            <Dropdown.Group>
              <For each={menuItems()}>
                {(item) => (
                  <Dropdown.Item
                    class="gap-2"
                    onMouseEnter={() => preloadItem(item)}
                    onFocus={() => preloadItem(item)}
                    onPointerDown={captureSplitIntent}
                    onKeyDown={captureSplitIntent}
                    onSelect={() =>
                      navigateToItem(
                        item,
                        layout.openWithSplit,
                        analytics,
                        shiftHeld
                      )
                    }
                  >
                    <Dynamic
                      component={item.icon}
                      class="size-4 shrink-0 text-ink-muted"
                    />
                    <span class="flex-1 truncate text-ink">{item.label}</span>
                  </Dropdown.Item>
                )}
              </For>
            </Dropdown.Group>
          </Show>

          <Dropdown.Group>
            <Dropdown.Item onSelect={() => setRailExpanded(!railExpanded())}>
              <span class="flex-1 truncate text-ink">
                {railExpanded()
                  ? t('nav.collapseSidebar')
                  : t('nav.expandSidebar')}
              </span>
            </Dropdown.Item>
            <Dropdown.Item onSelect={() => setCustomizeSidebarOpen(true)}>
              <span class="flex-1 truncate text-ink">
                {t('nav.customizeSidebar')}
              </span>
            </Dropdown.Item>
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>

      <CustomizeSidebarModal
        gates={props.gates}
        open={customizeSidebarOpen()}
        onOpenChange={setCustomizeSidebarOpen}
      />
    </>
  );
}
