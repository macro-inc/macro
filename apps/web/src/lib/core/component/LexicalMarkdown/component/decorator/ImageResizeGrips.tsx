import { cn } from '@ui';
import { For, onCleanup } from 'solid-js';
import { gripScale, type ImagePlacement } from './imageLayout';

type Corner = { vertical: 'top' | 'bottom'; horizontal: 'left' | 'right' };

const CORNERS: Corner[] = [
  { vertical: 'top', horizontal: 'left' },
  { vertical: 'top', horizontal: 'right' },
  { vertical: 'bottom', horizontal: 'left' },
  { vertical: 'bottom', horizontal: 'right' },
];

export type ImageResizeGripsProps = {
  /** The box showing the picture; its width is what the grips change. */
  box: HTMLElement;
  placement: ImagePlacement;
  /** Natural width of the visible (cropped) part of the image. */
  croppedWidth: number;
  /** Widest the image can be: its column. */
  columnWidth: () => number;
  onScale: (scale: number) => void;
  onResizingChange: (resizing: boolean) => void;
};

/**
 * Four corner grips that resize a selected image, keeping its aspect ratio.
 * They sit centered on the corners of the selection ring.
 */
export function ImageResizeGrips(props: ImageResizeGripsProps) {
  // A drag cut off by unmounting (the image deselected or locked mid-drag)
  // gets no pointerup, so end it here.
  let endGesture: (() => void) | undefined;
  onCleanup(() => endGesture?.());

  const startResize = (e: PointerEvent, corner: Corner) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const target = e.currentTarget;
    if (!(target instanceof HTMLElement)) return;
    target.setPointerCapture(e.pointerId);
    const startWidth = props.box.getBoundingClientRect().width;
    const startX = e.clientX;
    const columnWidth = props.columnWidth();
    const onResizingChange = props.onResizingChange;
    onResizingChange(true);
    const onMove = (move: PointerEvent) => {
      const scale = gripScale({
        startWidth,
        dx: move.clientX - startX,
        corner: corner.horizontal,
        placement: props.placement,
        columnWidth,
        croppedWidth: props.croppedWidth,
      });
      if (scale !== undefined) props.onScale(scale);
    };
    const onUp = () => {
      target.removeEventListener('pointermove', onMove);
      target.removeEventListener('pointerup', onUp);
      target.removeEventListener('pointercancel', onUp);
      onResizingChange(false);
      endGesture = undefined;
    };
    target.addEventListener('pointermove', onMove);
    target.addEventListener('pointerup', onUp);
    target.addEventListener('pointercancel', onUp);
    endGesture = onUp;
  };

  return (
    <For each={CORNERS}>
      {(corner) => (
        <div
          aria-hidden="true"
          data-image-grip={`${corner.vertical}-${corner.horizontal}`}
          class={cn(
            'absolute z-1 size-2.5 rounded-[2px] bg-accent touch-none',
            corner.vertical === 'top' ? '-top-2' : '-bottom-2',
            corner.horizontal === 'left' ? '-left-2' : '-right-2',
            (corner.vertical === 'top') === (corner.horizontal === 'left')
              ? 'cursor-nwse-resize'
              : 'cursor-nesw-resize'
          )}
          onPointerDown={(e) => startResize(e, corner)}
          onClick={(e) => e.stopPropagation()}
        />
      )}
    </For>
  );
}
