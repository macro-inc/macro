import {
  useLeftPaneTitled,
  ViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { PillTabs } from '@components/app/mobile/PillTabs';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import { Show } from 'solid-js';
import {
  EMAIL_INBOX_TAB_IDS,
  EMAIL_TAB_LABELS,
  emailShownViewTitle,
} from '../../constants';
import { useEmailView } from '../../email-view-context';
import { useVisibleEmailTab } from '../../use-visible-email-tab';

/** The Inbox's pills on touch; any other view, or a search, shows its name. */
export function EmailMobileTabs(props: {
  /** Names the view in a titled wide-touch list, after Show sidebar. */
  paneTitle: string;
}) {
  const isVisible = useVisibleEmailTab();
  const { state, setTab, shownTab, showsInboxTabs, filterViewTitle } =
    useEmailView();
  const titled = useLeftPaneTitled();
  const tabs = () =>
    showsInboxTabs()
      ? EMAIL_INBOX_TAB_IDS.filter(isVisible).map((id) => ({
          value: id,
          label: EMAIL_TAB_LABELS[id],
        }))
      : [];

  return (
    <PillTabs
      scrollable
      class="-ml-(--mobile-chrome-gutter) min-w-0 flex-1"
      contentClass="px-(--mobile-chrome-gutter)"
      leading={
        <div class="flex min-w-0 items-center gap-2">
          <ViewSidebar.Toggle action="expand" presentation="pill" />
          <ViewShell.PaneTitle>{props.paneTitle}</ViewShell.PaneTitle>
        </div>
      }
      items={tabs()}
      trailing={
        <Show when={!showsInboxTabs() && !titled()}>
          <MobileHeader.Island>
            <span class="truncate text-sm font-medium">
              {filterViewTitle() ?? emailShownViewTitle(shownTab())}
            </span>
          </MobileHeader.Island>
        </Show>
      }
      value={state.tab}
      onChange={setTab}
    />
  );
}
