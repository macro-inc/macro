import { ViewShell, ViewSidebar } from '@app/components/view-shell';

/**
 * The touch list's leading controls: Show sidebar and the name of the view
 * it shows. The Inbox's pills sit in the list below (`EmailInboxPills`).
 */
export function EmailMobileHeading(props: {
  /** The view, label, saved view, or search the list shows. */
  title: string;
}) {
  return (
    <div class="flex min-w-0 flex-1 items-center gap-2">
      <ViewSidebar.Toggle action="expand" presentation="pill" />
      <ViewShell.PaneTitle>{props.title}</ViewShell.PaneTitle>
    </div>
  );
}
