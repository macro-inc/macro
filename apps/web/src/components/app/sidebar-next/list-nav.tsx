import { isAgentsWorkspaceRoute } from '@app/features/agents-view/core/route';
import { NextMeetingBadgePill } from '@app/features/meetings/components/next-meeting-badge-pill';
import { unreadLabel } from '@app/features/notifications-inbox/core/inbox-unread';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { t } from '@app/lib/i18n';
import { useSplitRouter } from '@app/lib/split-router';
import { globalSplitManager } from '@app/signal/splitLayout';
import { isGoToLeaderActive } from '@components/app/app-sidebar/go-to-leader';
import {
  navigateToSidebarView,
  SidebarOpenInSplitMenu,
  sidebarContent,
} from '@components/app/app-sidebar/sidebar';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { MenuItem, MenuSeparator } from '@core/component/ContextMenu';
import { TOKENS } from '@core/hotkey/tokens';
import { fireAndForget } from '@core/util/fireAndForget';
import PhoneCallIcon from '@icon/system/fill/phone-call-fill.svg';
import { Button, cn, Hotkey } from '@ui';
import { Show } from 'solid-js';
import { unreadDescription } from '../unread-description';
import { NavGlyph } from './nav-glyph';
import type { SidebarNextNavItem } from './nav-items';
import { RailItemFace } from './rail-item-face';
import { SidebarUnreadDot } from './unread-dot';
import { useSidebarPrefs } from './use-sidebar-prefs';

async function returnAfter(cancelled: Promise<unknown>, then: () => void) {
  await cancelled;
  then();
}

export type ListNavProps = {
  item: SidebarNextNavItem;
  unread?: boolean;
  /** How many unread notifications the section holds, shown in place of the dot. */
  unreadCount?: number;
  activeCall?: boolean;
  /** A short status pill under the glyph, e.g. `Now` or `12m`. */
  badge?: string;
  onContextMenuOpenChange?: (open: boolean) => void;
};

/**
 * A SidebarRail nav button: an icon-only `@ui` Button, plus the behaviour
 * behind it — active detection, navigation, shift-click into a new split, the
 * open-in-split context menu.
 *
 * Collapsed, there is no room for a label in a 40px square, so it lives in the
 * tooltip along with the full `g`-leader shortcut; expanded, the label sits
 * beside the icon instead. After `g` is pressed, a small badge in the icon's
 * corner shows the destination key, as the legacy sidebar did.
 *
 * Named for the shape it grows into: each nav is expected to expand into a list
 * of its own live items (Email accounts, Chat channels, Drive files). The slot
 * for that is deliberately absent until there is a data source to fill it.
 */
export const ListNav = (props: ListNavProps) => {
  const { hideSidebarItem, railExpanded } = useSidebarPrefs();
  const analytics = useAnalytics();
  const layout = useSplitLayout();
  const router = useSplitRouter();

  const content = () => sidebarContent(props.item.id, props.item.params);
  const preload = () => layout.preloadContent(content());

  // Split content mirrors the router's current entry, including the owning
  // workspace for nested details. Never infer selection from the multi-pane URL.
  const isActive = () => {
    const activeContent = globalSplitManager()?.activeSplit()?.content();
    if (!activeContent) return false;
    const expected = content();
    if (
      props.item.id === 'agents' &&
      activeContent.type === 'component' &&
      isAgentsWorkspaceRoute(activeContent.id)
    )
      return true;
    return (
      activeContent.type === expected.type && activeContent.id === expected.id
    );
  };

  const navigate = (event: MouseEvent) => {
    // The row acts on mousedown to beat the focus change, so suppress the
    // default selection/focus behaviour.
    event.preventDefault();
    analytics.track('sidebar_click', { view: props.item.id });

    const split = globalSplitManager()?.activeSplit();
    const selected = isActive();
    // Whether this press interrupts a navigation; then it only cancels it.
    let interrupts = false;
    let cancelled: unknown;
    if (!event.shiftKey) {
      const pane = router.panes().find((pane) => pane.toString() === split?.id);
      interrupts = pane !== undefined && router.pending(pane) !== undefined;
      // A later ordinary press also supersedes a pending Shift-open from this
      // pane. Cancelling preserves the current entry and split-owned state.
      if (pane) cancelled = router.cancelNavigation(pane);
    }
    if (!selected || event.shiftKey) {
      navigateToSidebarView({
        viewId: props.item.id,
        params: props.item.params,
        shiftKey: event.shiftKey,
        openWithSplit: layout.openWithSplit,
        referredFrom: 'sidebar',
      });
    } else if (split && !interrupts) {
      // A second press on the shown view leaves its open item for its list,
      // as the item's Back does; at the list it changes nothing. A deferred
      // cancel would abort the return, so it goes once the cancel has run.
      const returnToList = () =>
        globalSplitManager()?.listReturns.returnToList(split.id);
      if (cancelled instanceof Promise) {
        fireAndForget(returnAfter(cancelled, returnToList), 'sidebar-nav');
        cancelled = undefined;
      } else returnToList();
    }
    fireAndForget(cancelled, 'sidebar-nav');
    globalSplitManager()?.returnFocus();
  };

  // A primary press navigates on mousedown. The click that follows is a no-op,
  // but a click with no preceding mousedown still has to navigate: keyboard
  // activation (`detail` is 0 for those), or a trackpad tap whose mousedown
  // never reached us.
  let pressHandled = false;
  const onMouseDown = (event: MouseEvent) => {
    if (event.button !== 0) return;
    pressHandled = true;
    navigate(event);
  };
  const onClick = (event: MouseEvent) => {
    const handled = pressHandled;
    pressHandled = false;
    if (event.button !== 0) return;
    if (handled && event.detail !== 0) return;
    navigate(event);
  };

  return (
    <SidebarOpenInSplitMenu
      content={content}
      onOpenChange={props.onContextMenuOpenChange}
      // The trigger defaults to `w-full h-7`, which clips the round button.
      triggerClass={railExpanded() ? 'h-10 w-full' : 'size-10'}
      additionalActions={
        <>
          <MenuSeparator />
          <MenuItem
            text={t('nav.hideFromSidebar')}
            onClick={() => hideSidebarItem(props.item.id)}
          />
        </>
      }
    >
      <Button
        aria-label={props.item.label}
        variant="ghost"
        size="icon-md"
        class={cn(
          'cursor-default rounded-xl',
          railExpanded()
            ? 'aspect-auto h-10 w-full justify-start gap-0'
            : 'size-10',
          isActive() && 'bg-hover text-ink'
        )}
        aria-description={
          [
            props.unread &&
              (unreadDescription(props.unreadCount) ?? t('nav.unreadItems')),
            props.activeCall && t('nav.activeCall'),
            props.badge && t('nav.nextMeeting', { time: props.badge }),
          ]
            .filter(Boolean)
            .join('. ') || undefined
        }
        tooltip={{
          content: t('nav.goTo', { label: props.item.label }),
          placement: 'right',
          disabled: railExpanded(),
          hotkey: props.item.hotkeyToken
            ? [TOKENS.sidebar.goToLeader, props.item.hotkeyToken]
            : undefined,
        }}
        draggable={false}
        aria-current={isActive() ? 'page' : undefined}
        // An attribute rather than a class-only state, so the styling can be
        // retargeted from CSS and tests can select the active item.
        data-active={isActive() ? '' : undefined}
        data-sidebar-next-item={props.item.id}
        data-unread={props.unread ? '' : undefined}
        data-unread-count={unreadLabel(props.unreadCount)}
        data-active-call={props.activeCall ? '' : undefined}
        data-badge={props.badge}
        onMouseEnter={preload}
        onFocus={preload}
        onMouseDown={onMouseDown}
        onClick={onClick}
      >
        <RailItemFace label={props.item.label}>
          <NavGlyph
            icon={props.item.icon}
            iconActive={props.item.iconActive}
            filled={isActive()}
            class="size-5"
          />
          <Show
            when={props.activeCall}
            fallback={
              <SidebarUnreadDot
                active={props.unread}
                count={unreadLabel(props.unreadCount)}
              />
            }
          >
            {/* Sits outside the icon square: the glyph is inset from the
                corner, so a badge flush to it lands on the icon. The rail's
                horizontal padding absorbs the overhang. */}
            <span
              aria-hidden="true"
              class="pointer-events-none absolute -top-0.5 -right-0.5 flex size-3 items-center justify-center text-accent"
            >
              <PhoneCallIcon class="size-full" />
            </span>
          </Show>
          <Show when={!isGoToLeaderActive() && props.badge}>
            {(badge) => <NextMeetingBadgePill label={badge()} />}
          </Show>
          <Show when={isGoToLeaderActive() && props.item.hotkeyToken}>
            {(token) => (
              <span
                aria-hidden="true"
                data-sidebar-goto-hint
                class="pointer-events-none absolute right-0.5 bottom-0.5 flex size-4 items-center justify-center overflow-hidden rounded-xs bg-page text-xs"
              >
                <span class="flex size-full items-center justify-center rounded-xs border border-accent/30 bg-accent/10 text-accent">
                  <Hotkey token={token()} />
                </span>
              </span>
            )}
          </Show>
        </RailItemFace>
      </Button>
    </SidebarOpenInSplitMenu>
  );
};
