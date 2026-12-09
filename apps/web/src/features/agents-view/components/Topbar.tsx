import { ViewShell } from '@app/components/view-shell/ViewShell';
import { ViewSidebar } from '@app/components/view-shell/ViewSidebar';
import { SplitBackButton } from '@components/app/split-layout/components/SplitBackButton';
import { children, type JSX, Show } from 'solid-js';

/** Shared workspace chrome for conversation and new-session pages. */
export function Topbar(props: {
  title?: string;
  onBack?: () => void;
  titleContent?: JSX.Element;
  children?: JSX.Element;
}) {
  // Resolved once: reading a JSX prop again would build its elements again.
  const titleContent = children(() => props.titleContent);
  return (
    <ViewShell.TopBar
      class="touch:flex"
      navigation={
        props.onBack ? (
          <ViewShell.TopBarIsland>
            <SplitBackButton onBack={props.onBack} />
          </ViewShell.TopBarIsland>
        ) : undefined
      }
    >
      {/* Without a title (the new conversation page) the title island would
          render empty on touch, so leave it out. */}
      <Show when={titleContent() || props.title}>
        <ViewShell.TopBarTitle>
          <div class="flex min-w-0 items-center gap-1">
            {titleContent() ?? (
              <ViewSidebar.Title caret={false}>{props.title}</ViewSidebar.Title>
            )}
          </div>
        </ViewShell.TopBarTitle>
      </Show>
      <ViewShell.TopBarActions class="header-actions not-touch:gap-2">
        {props.children}
      </ViewShell.TopBarActions>
    </ViewShell.TopBar>
  );
}
