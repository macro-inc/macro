/**
 * The latest prompt, pinned over the top of the transcript while the reply
 * below it is read. One truncated line; tapping it scrolls back to the
 * prompt, which hides the banner again.
 */
import ArrowUpIcon from '@icon/system/regular/arrow-up.svg?component-solid';
import { Layer } from '@ui';

export function PinnedPrompt(props: {
  text: string;
  /** Distance from the transcript's top, below any floating header. */
  top: number;
  onSelect: () => void;
}) {
  return (
    <Layer depth={3}>
      <div
        class="absolute inset-x-0 z-10 flex justify-center px-(--mobile-chrome-gutter) pointer-events-none"
        style={{ top: `${props.top}px` }}
      >
        <button
          type="button"
          data-pinned-prompt
          aria-label={`Scroll to the latest prompt: ${props.text}`}
          class="pointer-events-auto macro-message-width flex w-full min-w-0 items-center gap-2 rounded-full bg-surface border border-edge-muted shadow-lg px-3 py-1.5 text-sm text-ink-muted not-touch:hover:overlay-hover not-touch:active:overlay-active"
          onClick={() => props.onSelect()}
        >
          <ArrowUpIcon class="size-3.5 shrink-0" />
          <span class="truncate min-w-0">{props.text}</span>
        </button>
      </div>
    </Layer>
  );
}
