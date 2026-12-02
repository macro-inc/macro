import {
  useViewShell,
  ViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import EmptyStateInboxTrayGraphic from '@design/empty-state-inbox-tray.svg';
import { EmptyStatePanel } from '@ui';
import { Show } from 'solid-js';

/**
 * The content area's top bar while the list is collapsed, like Home's idle
 * pane, so the shared toggle can bring the list back.
 */
export function CollapsedListTopBar() {
  const shell = useViewShell();
  return (
    <Show when={shell.aside.isCollapsed() || shell.aside.isOverlay()}>
      <ViewShell.TopBar>
        <ViewSidebar.Title caret={false}>
          {t('nav.notifications')}
        </ViewSidebar.Title>
      </ViewShell.TopBar>
    </Show>
  );
}

/** The preview with nothing chosen, under the collapsed list's top bar. */
export function NotificationsNoneSelected() {
  return (
    <>
      <CollapsedListTopBar />
      <EmptyStatePanel
        centered
        class="min-h-0 flex-1"
        graphic={EmptyStateInboxTrayGraphic}
        title={t('notificationsInbox.noneSelectedTitle')}
        description={t('notificationsInbox.noneSelectedDescription')}
      />
    </>
  );
}
