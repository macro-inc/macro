import {
  createPriorityCollapseController,
  PriorityCollapseOverflowSensor,
} from '@app/components/priority-collapse/PriorityCollapseOverflowSensor';
import { t } from '@app/lib/i18n';
import { SidePanel } from '@components/app/side-panel';
import { HeaderIsland } from '@components/app/split-layout/components/HeaderIsland';
import { cn } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  type Accessor,
  children,
  type JSX,
  type ParentProps,
  Show,
} from 'solid-js';
import { ViewBreadcrumbs, ViewShell } from '../view-shell';
import { createDetailTopBarCollapse } from './detail-top-bar-collapse';

/** The shared Tasks detail chrome for tasks and native projects. */
export function EntityDetailTopBar(
  props: ParentProps<{
    /** Collapses while `compact`, so the title keeps its room. */
    navigation?: (compact: Accessor<boolean>) => JSX.Element;
    titleMenu?: JSX.Element;
    /**
     * A phone's bar keeps its room for the open entity's name: crumbs that
     * can compact (the view's return crumb, an editable icon) do.
     */
    compact?: boolean;
    /** Trailing actions; receives `copyLinkHidden` when the bar needs more room. */
    actions?: (state: { copyLinkHidden: Accessor<boolean> }) => JSX.Element;
  }>
) {
  const titleMenu = children(() => props.titleMenu);
  const collapse = createPriorityCollapseController();
  const barCollapse = createDetailTopBarCollapse(collapse.collapser, {
    hasNavigation: () => Boolean(props.navigation),
    hasCopyLink: () => Boolean(props.actions),
    compactLocation: () => Boolean(props.compact),
  });
  return (
    <ViewShell.TopBar
      ref={collapse.setRow}
      class={cn(
        'not-touch:py-0 touch:flex touch:h-auto touch:min-h-12 touch:pt-[calc(var(--mobile-content-inset-top,var(--safe-top,0px))+0.75rem)]',
        props.navigation && 'gap-3'
      )}
    >
      {/* Reserve room for the tab outline inside the clipped, measured region. */}
      <PriorityCollapseOverflowSensor
        controller={collapse}
        truncateAsLastResort
        class="relative h-full min-w-0 shrink overflow-hidden"
        contentClass="flex h-full items-center gap-3 not-touch:pr-1"
      >
        <ViewShell.TopBarTitle>
          <ViewBreadcrumbs.Outlet
            aria-label={t('tasksView.projectLocation')}
            activeItem={titleMenu()}
            data-compact={barCollapse.compactLocation() ? '' : undefined}
            class={cn(
              'group/location',
              // A crumb compacted to a back arrow needs no separator after it.
              barCollapse.compactLocation() &&
                '[&>:has([data-compact-back])~svg:first-of-type]:hidden'
            )}
            fallback={<Skeleton.Breadcrumb label={t('common.loading')} />}
          />
        </ViewShell.TopBarTitle>
        <Show when={props.navigation}>
          {(navigation) => (
            <HeaderIsland class="px-1">
              {navigation()(barCollapse.compactTabs)}
            </HeaderIsland>
          )}
        </Show>
      </PriorityCollapseOverflowSensor>
      <ViewShell.TopBarActions class="not-touch:gap-2">
        <div
          class="group/header-labels contents"
          data-labels-hidden={barCollapse.labelsHidden() ? '' : undefined}
        >
          <SidePanel.HeaderActionsOutlet />
          {props.actions
            ? props.actions({ copyLinkHidden: barCollapse.copyLinkHidden })
            : props.children}
          <SidePanel.Toggle />
        </div>
      </ViewShell.TopBarActions>
    </ViewShell.TopBar>
  );
}
