import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { channelTheme } from '@core/component/LexicalMarkdown/theme';
import type { JSX } from 'solid-js';

/**
 * One notification on a card: who sent it, when, and all of what it says. Its
 * links and mentions are inert, as in the list's rows.
 */
export function FeedMessage(props: {
  /** Who it is from; a reply the reader just sent has none. */
  icon?: JSX.Element;
  /** Who did what. */
  by: string;
  /** When it arrived, already formatted; a reply just sent has none. */
  time?: string;
  /** What was said, as Markdown. */
  text: string;
}) {
  return (
    <div data-feed-message="" class="flex gap-2.5">
      <span class="flex size-6 shrink-0 items-center justify-center">
        {props.icon}
      </span>
      <div class="min-w-0 flex-1">
        <div class="flex items-baseline gap-2 text-xs leading-5">
          <span class="min-w-0 truncate font-medium text-ink">{props.by}</span>
          <span class="shrink-0 text-ink-extra-muted">{props.time}</span>
        </div>
        <div class="text-sm leading-5 text-ink wrap-anywhere">
          <StaticMarkdown inert markdown={props.text} theme={channelTheme} />
        </div>
      </div>
    </div>
  );
}
