import { t } from '@app/lib/i18n';
import type { ImageCrop } from '@macro-inc/lexical-core';
import { cn } from '@ui';
import { For, onCleanup, onMount } from 'solid-js';
import {
  CROP_HANDLES,
  type CropHandle,
  cropHandleCursor,
  cropHandlePosition,
  moveCrop,
  resizeCrop,
} from './imageLayout';

/** Arrow key step, as a fraction of the image. */
const KEY_STEP = 0.01;

export type ImageCropOverlayProps = {
  /** The draft crop, as fractions of the full image. */
  crop: ImageCrop;
  onChange: (crop: ImageCrop) => void;
};

/**
 * Crop mode over the full picture: the area outside the draft is dimmed, the
 * draft moves by dragging or arrow keys, and 8 handles resize it (Shift with
 * arrow keys moves the bottom right corner). Applying and cancelling are the
 * caller's.
 */
export function ImageCropOverlay(props: ImageCropOverlayProps) {
  let overlayRef!: HTMLDivElement;
  let areaRef!: HTMLDivElement;

  onMount(() => areaRef.focus({ preventScroll: true }));

  // A drag cut off by unmounting (the image deselected or locked mid-drag)
  // gets no pointerup, so end it here.
  let endGesture: (() => void) | undefined;
  onCleanup(() => endGesture?.());

  const startDrag = (e: PointerEvent, handle: CropHandle | 'move') => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const target = e.currentTarget;
    if (!(target instanceof HTMLElement)) return;
    target.setPointerCapture(e.pointerId);
    const box = overlayRef.getBoundingClientRect();
    if (box.width <= 0 || box.height <= 0) return;
    const start = props.crop;
    const startX = e.clientX;
    const startY = e.clientY;
    const onMove = (move: PointerEvent) => {
      const dx = (move.clientX - startX) / box.width;
      const dy = (move.clientY - startY) / box.height;
      props.onChange(
        handle === 'move'
          ? moveCrop(start, dx, dy)
          : resizeCrop(start, handle, dx, dy)
      );
    };
    const onUp = () => {
      target.removeEventListener('pointermove', onMove);
      target.removeEventListener('pointerup', onUp);
      target.removeEventListener('pointercancel', onUp);
      endGesture = undefined;
    };
    target.addEventListener('pointermove', onMove);
    target.addEventListener('pointerup', onUp);
    target.addEventListener('pointercancel', onUp);
    endGesture = onUp;
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const delta = {
      ArrowLeft: [-KEY_STEP, 0],
      ArrowRight: [KEY_STEP, 0],
      ArrowUp: [0, -KEY_STEP],
      ArrowDown: [0, KEY_STEP],
    }[e.key];
    if (!delta) return;
    e.preventDefault();
    e.stopPropagation();
    const [dx, dy] = delta;
    props.onChange(
      e.shiftKey
        ? resizeCrop(props.crop, 'se', dx, dy)
        : moveCrop(props.crop, dx, dy)
    );
  };

  return (
    <div
      ref={overlayRef}
      class="absolute inset-0 overflow-hidden touch-none"
      data-image-crop
    >
      <div
        ref={areaRef}
        role="group"
        tabindex={0}
        aria-label={t('markdownImage.cropArea')}
        class="@container-size absolute cursor-move outline-1 outline-surface shadow-[0_0_0_9999px_var(--color-modal-overlay)] focus-visible:outline-2 focus-visible:outline-accent"
        style={{
          left: `${props.crop.x * 100}%`,
          top: `${props.crop.y * 100}%`,
          width: `${props.crop.width * 100}%`,
          height: `${props.crop.height * 100}%`,
        }}
        onPointerDown={(e) => startDrag(e, 'move')}
        on:keydown={onKeyDown}
      >
        <For each={CROP_HANDLES}>
          {(handle) => (
            <div
              aria-hidden="true"
              class={cn(
                'absolute size-2.5 rounded-[2px] border border-surface bg-accent',
                // A crop too small for three handles on a side keeps only
                // its corner handles there.
                (handle === 'n' || handle === 's') && '@max-[2.5rem]:hidden',
                (handle === 'w' || handle === 'e') &&
                  '[@container(max-height:2.5rem)]:hidden'
              )}
              style={{
                ...cropHandlePosition(handle, props.crop),
                cursor: cropHandleCursor(handle),
              }}
              onPointerDown={(e) => startDrag(e, handle)}
            />
          )}
        </For>
      </div>
    </div>
  );
}
