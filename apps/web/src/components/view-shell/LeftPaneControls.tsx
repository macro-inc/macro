import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import SidebarIcon from '@icon/system/regular/sidebar-simple.svg';
import { Button } from '@ui';
import {
  type Accessor,
  createContext,
  type JSX,
  Show,
  useContext,
} from 'solid-js';
import { TopBarIsland } from './touch-top-bar';
import { ViewSidebar } from './ViewSidebar';
import {
  useViewShellInternal,
  ViewShellContext,
  ViewShellPaneContext,
} from './view-shell-context';

/**
 * A collection's list says here whether something is open beside it, which
 * it needs before it can collapse.
 */
export const LeftPaneCanCollapseContext = createContext<Accessor<boolean>>();

/**
 * Whether this is a titled wide-touch left pane, where `ViewShell.PaneTitle`
 * names the view; false outside a shell.
 */
export function useLeftPaneTitled(): Accessor<boolean> {
  const ws = useContext(ViewShellContext);
  return () => ws?.leftPane.kind() !== undefined;
}

/**
 * The name of what a touch list shows (the current view, folder, or mailbox),
 * placed in its floating header after Show sidebar: in a titled wide-touch
 * left pane, and on a narrow touch shell whose navigation opens as a sheet.
 * Renders nothing elsewhere.
 */
export function LeftPaneTitle(props: { children: JSX.Element }) {
  const ws = useContext(ViewShellContext);
  const titled = useLeftPaneTitled();
  const shown = () =>
    titled() ||
    (isTouchDevice() &&
      !!ws?.atLayoutBreakpoint() &&
      !!ws?.aside.canCollapse());
  return (
    <Show when={shown()}>
      <ViewSidebar.Title
        caret={false}
        class="flex-initial px-1 text-base"
        data-view-shell-pane-title=""
      >
        {props.children}
      </ViewSidebar.Title>
    </Show>
  );
}

/**
 * Collapses a wide-touch left pane, as the last island of the pane's floating
 * header. Renders nothing where the pane can't collapse.
 */
export function LeftPaneHideButton() {
  const ws = useContext(ViewShellContext);
  const listCanCollapse = useContext(LeftPaneCanCollapseContext);
  if (!ws) return null;
  const canCollapse = () =>
    ws.leftPane.kind() !== undefined &&
    ws.leftPane.canCollapse() &&
    (listCanCollapse?.() ?? true);
  return (
    <Show when={canCollapse()}>
      <TopBarIsland class="pointer-events-auto shrink-0">
        <Button
          aria-label={t('nav.hideSidePane')}
          variant="ghost"
          size="icon-xs"
          class="shrink-0"
          data-view-shell-left-pane-toggle="collapse"
          onClick={() => {
            ws.leftPane.collapse();
            focusToggle(ws.root(), 'expand');
          }}
        >
          <SidebarIcon class="size-4 touch:size-6" />
        </Button>
      </TopBarIsland>
    </Show>
  );
}

/** The clicked control leaves with its pane: hand focus to the other one. */
function focusToggle(
  shell: HTMLElement | undefined,
  action: 'collapse' | 'expand'
) {
  queueMicrotask(() =>
    shell
      ?.querySelector<HTMLButtonElement>(
        `[data-view-shell-left-pane-toggle="${action}"]`
      )
      ?.focus({ preventScroll: true })
  );
}

/** The right pane's first island while the left pane is collapsed. */
export function LeftPaneExpandButton() {
  const ws = useViewShellInternal();
  return (
    <TopBarIsland class="pointer-events-auto">
      <Button
        aria-label={t('nav.showSidePane')}
        variant="ghost"
        size="icon-xs"
        class="shrink-0"
        data-view-shell-left-pane-toggle="expand"
        onClick={() => {
          ws.leftPane.expand();
          focusToggle(ws.root(), 'collapse');
        }}
      >
        <SidebarIcon class="size-4 touch:size-6" />
      </Button>
    </TopBarIsland>
  );
}

/**
 * Show side pane for a detail header that isn't a `ViewShell.TopBar` (which
 * adds it itself): renders only in the pane beside a collapsed left pane.
 */
export function LeftPaneShowButton() {
  const ws = useContext(ViewShellContext);
  const pane = useContext(ViewShellPaneContext);
  const shown = () => {
    const kind = ws?.leftPane.kind();
    if (!kind || !ws?.leftPane.isCollapsed()) return false;
    return pane === (kind === 'list' ? 'detail' : 'main');
  };
  return (
    <Show when={shown()}>
      <LeftPaneExpandButton />
    </Show>
  );
}
