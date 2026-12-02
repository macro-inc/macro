import {
  useLeftPaneTitled,
  ViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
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
      {/* The same name at every width: the pane's title on wide touch, and
          the same plain heading beside Show sidebar on a phone. */}
      <Show
        when={titled()}
        fallback={
          <ViewSidebar.Title
            caret={false}
            class="flex-initial px-1 text-base"
            data-email-mobile-title=""
          >
            {props.title}
          </ViewSidebar.Title>
        }
      >
        <ViewShell.PaneTitle>{props.title}</ViewShell.PaneTitle>
      </Show>
    </div>
  );
}
