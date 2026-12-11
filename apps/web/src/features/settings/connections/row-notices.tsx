import ArrowsClockwiseIcon from '@icon/system/regular/arrows-clockwise.svg';
import ProhibitIcon from '@icon/system/regular/prohibit.svg';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import { cn } from '@ui';
import { For, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { type NoticeKind, noticeText, type RowNotice } from './notices';

const TONES: Record<NoticeKind, { icon: typeof WarningIcon; class: string }> = {
  outage: { icon: WarningIcon, class: 'text-amber-ink' },
  upgradeAvailable: { icon: ArrowsClockwiseIcon, class: 'text-ink-muted' },
  mustReconnect: { icon: WarningIcon, class: 'text-failure-ink' },
  unavailable: { icon: ProhibitIcon, class: 'text-ink-muted' },
};

/**
 * A row's notices, one line each under its description. The text wraps
 * rather than truncating, so a narrow row grows instead of hiding it.
 */
export function RowNotices(props: {
  notices: readonly RowNotice[];
  /** The app's name, for the default text. */
  app: string;
  class?: string;
}) {
  return (
    <Show when={props.notices.length > 0}>
      <ul class={cn('flex min-w-0 flex-col gap-0.5', props.class)}>
        <For each={props.notices}>
          {(notice) => {
            const tone = () => TONES[notice.kind];
            return (
              <li
                data-notice={notice.kind}
                class={cn(
                  'flex min-w-0 items-start gap-1 text-xs text-pretty break-words',
                  tone().class
                )}
              >
                <Dynamic
                  component={tone().icon}
                  class="mt-px size-3.5 shrink-0"
                  aria-hidden="true"
                />
                <span class="min-w-0">{noticeText(notice, props.app)}</span>
              </li>
            );
          }}
        </For>
      </ul>
    </Show>
  );
}
