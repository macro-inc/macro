/**
 * The bar over text selected by touch, as iOS and Android show it: Cut,
 * Copy, Paste and Select all. Pressing it leaves the keyboard on the text.
 */

import { Button } from '@ui';

/** Keeps the press from taking focus (and the keyboard) from the text. */
const keepFocus = (e: Event) => e.preventDefault();

export function TextTouchBar(props: {
  /** Where the bar's bottom centre sits, in the stage's CSS pixels. */
  x: number;
  y: number;
  readonly: boolean;
  onCut: () => void;
  onCopy: () => void;
  onPaste: () => void;
  onSelectAll: () => void;
}) {
  return (
    <div
      role="toolbar"
      aria-label="Text"
      data-testid="pptx-text-touch-bar"
      // Its own taps: the stage's touch gestures leave it alone.
      data-stage-panel
      class="menu-surface absolute z-20 flex -translate-x-1/2 -translate-y-full items-center gap-0.5 p-1"
      style={{ left: `${props.x}px`, top: `${props.y - 12}px` }}
      onPointerDown={(e) => {
        e.stopPropagation();
        keepFocus(e);
      }}
      onMouseDown={keepFocus}
    >
      <Button
        size="sm"
        variant="ghost"
        disabled={props.readonly}
        onClick={props.onCut}
      >
        Cut
      </Button>
      <Button size="sm" variant="ghost" onClick={props.onCopy}>
        Copy
      </Button>
      <Button
        size="sm"
        variant="ghost"
        disabled={props.readonly}
        onClick={props.onPaste}
      >
        Paste
      </Button>
      <Button size="sm" variant="ghost" onClick={props.onSelectAll}>
        Select all
      </Button>
    </div>
  );
}
