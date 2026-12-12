import ImageIcon from '@icon/system/regular/image.svg';
import { Show } from 'solid-js';

/**
 * Subtle themed drop-target feedback for editable Office document surfaces
 * (Slides, Spreadsheet, Word). Uses semantic tokens so both light and dark
 * themes stay legible, and `pointer-events-none` so drag leave/enter events
 * never flicker on child transitions.
 */
export function OfficeImageDropOverlay(props: {
  active: boolean;
  label?: string;
}) {
  return (
    <Show when={props.active}>
      <div
        data-office-image-drop-overlay=""
        aria-hidden="true"
        class="pointer-events-none absolute inset-0 z-modal flex items-center justify-center rounded-md border-2 border-dashed border-accent bg-accent/8"
      >
        <div class="max-w-[min(28rem,calc(100%-3rem))] min-w-0 flex items-center gap-2 rounded-full border border-edge bg-surface px-4 py-2 font-sans text-xs font-medium text-ink shadow-lg shadow-drop-shadow">
          <ImageIcon class="size-4 shrink-0 text-accent" />
          <span class="truncate">{props.label ?? 'Drop image to insert'}</span>
        </div>
      </div>
    </Show>
  );
}
