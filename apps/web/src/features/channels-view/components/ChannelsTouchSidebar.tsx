import {
  useLeftPaneTitled,
  ViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { MobileListLayout } from '@app/components/view-shell/MobileListLayout';
import { t } from '@app/lib/i18n';
import type { ParentProps } from 'solid-js';

/**
 * The phone conversation feed, docked beside a preview on wide touch panes.
 * Like the phone feed, it has no header: the feed starts below the safe area.
 * A titled wide-touch pane floats Chat's name and Hide side pane over it.
 */
export function ChannelsTouchSidebar(props: ParentProps) {
  const titled = useLeftPaneTitled();
  return (
    <ViewSidebar.Root
      aria-label="Chat navigation"
      style={{ '--mobile-content-inset-top': 'var(--safe-top, 0px)' }}
    >
      <MobileListLayout
        header={
          titled() ? (
            <div class="flex min-h-10 min-w-0 flex-1 items-center justify-between gap-2">
              <ViewShell.PaneTitle>{t('nav.chat')}</ViewShell.PaneTitle>
              <ViewShell.HidePaneButton />
            </div>
          ) : undefined
        }
      >
        {props.children}
      </MobileListLayout>
    </ViewSidebar.Root>
  );
}
