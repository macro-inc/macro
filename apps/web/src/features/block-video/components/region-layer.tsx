/**
 * The frame's overlay: the regions threads are about, and the rectangle a
 * drag draws for a new one. It covers exactly the drawn frame, so a region's
 * fractions place it the same at any size. Opacity eases between playback's
 * time updates (a few a second), so a region's fade reads as smooth.
 */

import { t } from '@app/lib/i18n';
import { createSignal, For, Show } from 'solid-js';
import {
  type Point,
  type Rect,
  regionFromDrag,
  type VideoRegion,
} from '../core/comments';

export interface FrameRegion {
  /** `undefined` for the comment being written. */
  threadId: string | undefined;
  region: VideoRegion;
  /** Its thread is the open one, or it is being written. */
  open: boolean;
  /** From 0 to 1; a region fades in and out around its thread's moment. */
  opacity: () => number;
}

/** Below this opacity a fading region lets presses through to the frame. */
const PRESSABLE_OPACITY = 0.5;

function RegionBox(props: {
  region: VideoRegion;
  emphasized: boolean;
  /** From 0 to 1; 1 when absent. */
  opacity?: () => number;
  /** Opens the region's thread; absent for a region being drawn. */
  onClick?: () => void;
}) {
  const opacity = () => props.opacity?.() ?? 1;
  // A region only just fading in or nearly gone neither takes a press meant
  // for the frame (a drag, play/pause) nor a tab stop.
  const pressable = () => opacity() >= PRESSABLE_OPACITY;

  const place = () => ({
    left: `${props.region.x * 100}%`,
    top: `${props.region.y * 100}%`,
    width: `${props.region.width * 100}%`,
    height: `${props.region.height * 100}%`,
    opacity: opacity(),
  });

  return (
    <Show
      when={props.onClick}
      fallback={
        <div
          class="absolute rounded-sm border-2 border-accent transition-opacity duration-300 ease-linear"
          classList={{
            'bg-accent/15': props.emphasized,
            'bg-accent/5': !props.emphasized,
          }}
          style={place()}
          data-testid="video-region"
        />
      }
    >
      {(onClick) => (
        <button
          type="button"
          class="absolute rounded-sm border-2 border-accent outline-none transition-opacity duration-300 ease-linear focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-2"
          classList={{
            'bg-accent/15': props.emphasized,
            'bg-accent/5': !props.emphasized,
            'pointer-events-auto': pressable(),
            'pointer-events-none': !pressable(),
          }}
          style={place()}
          tabIndex={pressable() ? 0 : -1}
          aria-hidden={!pressable()}
          aria-label={t('video.regionComment')}
          data-testid="video-region"
          // A press on a region opens its thread; it never starts a drag on
          // the frame or toggles playback.
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => {
            event.stopPropagation();
            onClick()();
          }}
        />
      )}
    </Show>
  );
}

export function RegionLayer(props: {
  /** Where the frame is drawn in its stage, in CSS px. */
  frame: Rect | undefined;
  regions: FrameRegion[];
  /** A drag on the frame draws a region. */
  canDraw: boolean;
  onDraw: (region: VideoRegion) => void;
  /** The frame was clicked without drawing. */
  onClick: () => void;
  onSelect: (threadId: string) => void;
}) {
  // The drag in progress, in px of the frame; one component's pointer state.
  const [drag, setDrag] = createSignal<{ from: Point; to: Point }>();

  const local = (event: PointerEvent): Point => {
    const bounds = (event.currentTarget as HTMLElement).getBoundingClientRect();
    return { x: event.clientX - bounds.left, y: event.clientY - bounds.top };
  };

  const dragged = () => {
    const current = drag();
    const frame = props.frame;
    if (!current || !frame || !props.canDraw) return null;

    return regionFromDrag(current.from, current.to, frame);
  };

  return (
    <Show when={props.frame}>
      {(frame) => (
        <div
          class="absolute"
          classList={{
            'cursor-crosshair touch-none': props.canDraw,
          }}
          style={{
            left: `${frame().x}px`,
            top: `${frame().y}px`,
            width: `${frame().width}px`,
            height: `${frame().height}px`,
          }}
          data-testid="video-frame"
          onPointerDown={(event) => {
            if (event.button !== 0) return;

            event.currentTarget.setPointerCapture(event.pointerId);
            const at = local(event);
            setDrag({ from: at, to: at });
          }}
          onPointerMove={(event) => {
            const current = drag();
            if (current) setDrag({ from: current.from, to: local(event) });
          }}
          onPointerUp={() => {
            const region = dragged();
            const started = drag() !== undefined;
            setDrag(undefined);
            if (!started) return;

            if (region) props.onDraw(region);
            else props.onClick();
          }}
          onPointerCancel={() => setDrag(undefined)}
        >
          <For each={props.regions}>
            {(shown) => {
              const threadId = shown.threadId;
              return (
                <RegionBox
                  region={shown.region}
                  emphasized={shown.open}
                  opacity={shown.opacity}
                  onClick={
                    threadId === undefined
                      ? undefined
                      : () => props.onSelect(threadId)
                  }
                />
              );
            }}
          </For>
          <Show when={dragged()}>
            {(region) => <RegionBox region={region()} emphasized />}
          </Show>
        </div>
      )}
    </Show>
  );
}
