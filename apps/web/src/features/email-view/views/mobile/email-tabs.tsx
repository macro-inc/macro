import {
  useLeftPaneTitled,
  ViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import { Show } from 'solid-js';

/**
 * The touch list's leading controls: Show sidebar and the name of the view
 * it shows. The Inbox's pills sit in the list below (`EmailInboxPills`).
 */
export function EmailMobileHeading(props: {
  /** The view, label, saved view, or search the list shows. */
  title: string;
}) {
  const titled = useLeftPaneTitled();
  return (
    <div class="flex min-w-0 flex-1 items-center gap-2">
      <ViewSidebar.Toggle action="expand" presentation="pill" />
      <ViewShell.PaneTitle>{props.title}</ViewShell.PaneTitle>
      <Show when={!titled()}>
        <MobileHeader.Island class="min-w-0">
          <span data-email-mobile-title class="truncate text-sm font-medium">
            {props.title}
          </span>
        </MobileHeader.Island>
      </Show>
    </div>
  );
}
