import { t } from '@app/lib/i18n';
import { PillTabs } from '@components/app/mobile/PillTabs';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { tourTarget } from '@ui/components/Tour';
import { type ParentProps, Show } from 'solid-js';
import { EMAIL_INBOX_TAB_IDS, EMAIL_TAB_LABELS } from '../constants';
import { useEmailView } from '../email-view-context';
import { EMAIL_TOUR } from '../tour';
import { useVisibleEmailTab } from '../use-visible-email-tab';

/** Whether the touch list leads with the Inbox's pills. */
export function useShowsEmailInboxPills() {
  const { showsInboxTabs } = useEmailView();
  return () => isTouchDevice() && showsInboxTabs();
}

/**
 * The Inbox's Focus, Signal and Noise on touch: a row at the top of the list
 * that scrolls with it, as Chat's sections do. The sidebar sheet lists only
 * Inbox, as the desktop sidebar does.
 */
export function EmailInboxPills(props: {
  ref?: (element: HTMLElement) => void;
}) {
  const isVisible = useVisibleEmailTab();
  const { state, setTab } = useEmailView();
  const shows = useShowsEmailInboxPills();
  return (
    <Show when={shows()}>
      <nav
        ref={(element) => {
          tourTarget(EMAIL_TOUR.signalNoise)(element);
          props.ref?.(element);
        }}
        aria-label={t('viewMenus.inbox')}
        // Over the top fade, which would wash out pills resting in its
        // falloff, and over the rows that follow, which would cut off the
        // pills' shadow.
        class="relative z-2 min-w-0 px-(--mobile-chrome-gutter) pb-3"
      >
        <PillTabs
          scrollable
          class="-ml-(--mobile-chrome-gutter) w-[calc(100%+2*var(--mobile-chrome-gutter))] max-w-none flex-none"
          contentClass="px-(--mobile-chrome-gutter)"
          items={EMAIL_INBOX_TAB_IDS.filter(isVisible).map((id) => ({
            value: id,
            label: EMAIL_TAB_LABELS[id],
          }))}
          value={state.tab}
          onChange={setTab}
        />
      </nav>
    </Show>
  );
}

/**
 * A list state that doesn't scroll (loading, empty, failed) keeps the pills
 * above it below the floating chrome, so the other views stay one tap away.
 */
export function EmailInboxPillsAbove(props: ParentProps) {
  const shows = useShowsEmailInboxPills();
  return (
    <Show when={shows()} fallback={props.children}>
      <div class="flex min-h-0 flex-1 flex-col">
        <div class="shrink-0 pt-(--mobile-content-inset-top)">
          <EmailInboxPills />
        </div>
        <div
          class="flex min-h-0 flex-1 flex-col"
          style={{ '--mobile-content-inset-top': '0px' }}
        >
          {props.children}
        </div>
      </div>
    </Show>
  );
}
