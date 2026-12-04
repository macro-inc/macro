/**
 * The slide as pixels: the rendered bitmap, or a backdrop plus the shape
 * being dragged or edited as its own layer.
 *
 * The layer is a second canvas, drawn once per bitmap and carried by a CSS
 * transform while a drag moves, scales or turns it, so a drag repaints
 * nothing on the main thread: the compositor moves the shape as one piece.
 */

import { createEffect, createMemo, type JSX, on } from 'solid-js';
import { boxToBoxAffine } from '../core/geometry';
import type { StageImages } from '../primitives/create-slide-editor';

export function SlideStage(props: {
  images: StageImages;
  /** Slide width in points (the layer's transform is in points). */
  slideWidth: number;
  /** CSS size of the slide. */
  cssWidth: number;
  cssHeight: number;
  /** Backing-store width in pixels. */
  pixelWidth: number;
  children?: JSX.Element;
}) {
  let canvas!: HTMLCanvasElement;
  let layerCanvas!: HTMLCanvasElement;
  const size = createMemo(
    () => {
      const width = Math.max(1, Math.round(props.pixelWidth));
      const height = Math.max(
        1,
        Math.round(
          (props.pixelWidth * props.cssHeight) / Math.max(1, props.cssWidth)
        )
      );
      return { width, height };
    },
    undefined,
    { equals: (a, b) => a.width === b.width && a.height === b.height }
  );
  // Each canvas redraws only when its own bitmap or the size changes; a
  // placement change during a drag only restyles the layer canvas.
  // The layer shows only over its backdrop: over the base, which still has
  // the shape, it would draw the shape twice.
  const layered = () => !!(props.images.backdrop && props.images.layer);
  const under = createMemo(() =>
    layered() ? props.images.backdrop : props.images.base
  );
  const layer = createMemo(() => (layered() ? props.images.layer : undefined));

  const draw = (
    target: HTMLCanvasElement,
    bitmap: ImageBitmap | undefined,
    keepOld: boolean
  ) => {
    const ctx = target.getContext('2d');
    if (!ctx) return;
    const { width, height } = size();
    if (target.width !== width) target.width = width;
    if (target.height !== height) target.height = height;
    // A missing base keeps what is on screen until the next one lands.
    if (!bitmap && keepOld) return;
    ctx.clearRect(0, 0, width, height);
    if (!bitmap) return;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(bitmap, 0, 0, width, height);
  };

  // Painting is a DOM side effect of the bitmaps changing.
  createEffect(on([under, size], ([bitmap]) => draw(canvas, bitmap, true)));
  createEffect(
    on([layer, size], ([bitmap]) => draw(layerCanvas, bitmap, false))
  );

  const layerTransform = () => {
    const placement = props.images.placement;
    if (!placement) return undefined;
    const [a, b, c, d, e, f] = boxToBoxAffine(placement.from, placement.to);
    const cssPerPoint = props.cssWidth / Math.max(1, props.slideWidth);
    return `matrix(${a}, ${b}, ${c}, ${d}, ${e * cssPerPoint}, ${f * cssPerPoint})`;
  };

  return (
    <div
      class="relative shrink-0 bg-panel shadow-[0_1px_4px_rgba(0,0,0,0.25)]"
      style={{ width: `${props.cssWidth}px`, height: `${props.cssHeight}px` }}
    >
      <canvas
        ref={canvas}
        data-testid="pptx-slide-canvas"
        class="absolute inset-0 size-full"
      />
      {/* Clipped to the slide, as the committed render will be. */}
      <div class="pointer-events-none absolute inset-0 overflow-hidden">
        <canvas
          ref={layerCanvas}
          data-testid="pptx-layer-canvas"
          class="absolute inset-0 size-full origin-top-left will-change-transform"
          hidden={!layer()}
          style={{ transform: layerTransform() }}
        />
      </div>
      {props.children}
    </div>
  );
}
