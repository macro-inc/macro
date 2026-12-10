import MinusIcon from '@icon/system/regular/minus.svg';
import XIcon from '@icon/system/regular/x.svg';
import {
  createElementSize,
  createWindowSize,
} from '@solid-primitives/resize-observer';
import { Button } from '@ui';
import { children, createSignal, For, type JSX, Show } from 'solid-js';
import { type Point, placeInside, type Size } from '../core/floating';

export type FloatingWindowRect = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type FloatingWindowState = FloatingWindowRect & {
  minimized: boolean;
  /**
   * Where the user dragged the pill. Until they do, the pill sits at the
   * window's top left corner.
   */
  pill?: Point;
};

const MIN_SIZE: Size = { width: 320, height: 200 };
/** How wide the strip along an edge that starts a resize is, in px. */
const GRIP = 6;
/** How far the pill stays from the viewport's edges, in px. */
const PILL_GAP = 8;
/** How far the pointer moves on the pill before a press is a drag, in px. */
const DRAG_SLOP = 4;

/**
 * Each resize grip, and which way it pulls on x and y. The id is also the
 * grip's CSS cursor (`nw-resize`). Corners come last, so they lie over the
 * ends of the edges.
 */
const GRIPS = [
  { id: 'n', x: 0, y: -1 },
  { id: 's', x: 0, y: 1 },
  { id: 'w', x: -1, y: 0 },
  { id: 'e', x: 1, y: 0 },
  { id: 'nw', x: -1, y: -1 },
  { id: 'ne', x: 1, y: -1 },
  { id: 'sw', x: -1, y: 1 },
  { id: 'se', x: 1, y: 1 },
] as const;

type Grip = (typeof GRIPS)[number];

/** A pointer press on a handle. */
type Press = PointerEvent & { currentTarget: HTMLElement };

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/** `rect` no larger than the viewport, and moved inside it. */
function fitToViewport(
  rect: FloatingWindowRect,
  viewport: Size
): FloatingWindowRect {
  const width = clamp(rect.width, MIN_SIZE.width, viewport.width);
  const height = clamp(rect.height, MIN_SIZE.height, viewport.height);

  return { width, height, ...placeInside(rect, { width, height }, viewport) };
}

/**
 * `start` after `grip` moved by (`dx`, `dy`). The opposite edge stays where
 * it is, and the moved edge stops at the minimum size and at the viewport.
 */
function resized(
  start: FloatingWindowRect,
  grip: Grip,
  dx: number,
  dy: number,
  viewport: Size
): FloatingWindowRect {
  const right = start.x + start.width;
  const bottom = start.y + start.height;
  const maxWidth = grip.x < 0 ? right : viewport.width - start.x;
  const maxHeight = grip.y < 0 ? bottom : viewport.height - start.y;
  const width = clamp(start.width + grip.x * dx, MIN_SIZE.width, maxWidth);
  const height = clamp(start.height + grip.y * dy, MIN_SIZE.height, maxHeight);

  return {
    width,
    height,
    x: grip.x < 0 ? right - width : start.x,
    y: grip.y < 0 ? bottom - height : start.y,
  };
}

/** An edge grip runs the length of its side. A corner grip is a square. */
function gripStyle(grip: Grip): JSX.CSSProperties {
  const corner = grip.x !== 0 && grip.y !== 0;
  const thickness = `${corner ? GRIP * 2 : GRIP}px`;

  return {
    cursor: `${grip.id}-resize`,
    left: grip.x > 0 ? undefined : '0',
    right: grip.x < 0 ? undefined : '0',
    top: grip.y > 0 ? undefined : '0',
    bottom: grip.y < 0 ? undefined : '0',
    width: grip.x === 0 ? undefined : thickness,
    height: grip.y === 0 ? undefined : thickness,
  };
}

/**
 * A window that floats over the app. Drag it by its header, resize it from
 * its edges and corners, or minimize it to a pill, which drags to a place of
 * its own. Both always stay inside the viewport. The owner keeps `state`, so
 * it can persist it. `quick` shows under the header and beside the pill.
 */
export function FloatingWindow(props: {
  title: string;
  state: FloatingWindowState;
  onChange: (change: Partial<FloatingWindowState>) => void;
  onClose: () => void;
  quick?: JSX.Element;
  children: JSX.Element;
}) {
  const viewport = createWindowSize();
  // Made once: the same row moves between the window and the pill.
  const quick = children(() => props.quick);
  // The stored place can be outside a viewport that has shrunk since.
  const rect = () => fitToViewport(props.state, viewport);

  /**
   * Tells `moved` how far the pointer is from where it pressed a handle,
   * until its release.
   */
  const followPointer = (
    press: Press,
    moved: (dx: number, dy: number) => void
  ) => {
    if (press.button !== 0) return;
    // Without this the drag selects the app's text.
    press.preventDefault();

    const handle = press.currentTarget;
    const released = new AbortController();
    const listen = { signal: released.signal };
    handle.setPointerCapture(press.pointerId);

    handle.addEventListener(
      'pointermove',
      (move: PointerEvent) => {
        if (move.pointerId !== press.pointerId) return;
        moved(move.clientX - press.clientX, move.clientY - press.clientY);
      },
      listen
    );
    // The capture can end with no pointerup: a switch to another app.
    for (const end of ['pointerup', 'pointercancel', 'lostpointercapture'])
      handle.addEventListener(end, () => released.abort(), listen);
  };

  /** Moves or resizes the window as the pointer moves from a press. */
  const changeRect = (
    press: Press,
    next: (
      start: FloatingWindowRect,
      dx: number,
      dy: number
    ) => FloatingWindowRect
  ) => {
    const start = rect();
    followPointer(press, (dx, dy) =>
      props.onChange(fitToViewport(next(start, dx, dy), viewport))
    );
  };

  const [pill, setPill] = createSignal<HTMLElement>();
  const measuredPill = createElementSize(pill);
  const pillSize = (): Size => ({
    width: measuredPill.width ?? 0,
    height: measuredPill.height ?? 0,
  });
  const pillPlace = () =>
    placeInside(props.state.pill ?? rect(), pillSize(), viewport, PILL_GAP);

  // The release that ends a drag also clicks the pill. That click must not
  // open the window.
  let dragged = false;
  const dragPill = (press: Press) => {
    const start = pillPlace();
    dragged = false;
    followPointer(press, (dx, dy) => {
      if (!dragged && Math.hypot(dx, dy) < DRAG_SLOP) return;
      dragged = true;
      const moved = { x: start.x + dx, y: start.y + dy };
      props.onChange({
        pill: placeInside(moved, pillSize(), viewport, PILL_GAP),
      });
    });
  };
  const clickPill = (click: MouseEvent) => {
    // A click from the keyboard has `detail` 0, and it never ends a drag.
    const endsDrag = dragged && click.detail > 0;
    dragged = false;
    if (!endsDrag) props.onChange({ minimized: false });
  };

  return (
    <Show
      when={!props.state.minimized}
      fallback={
        <div
          ref={setPill}
          // As wide as its content: near the right edge it moves left, and
          // its row does not wrap.
          class="fixed z-float pointer-events-auto flex w-max max-w-[calc(100vw-1rem)] items-center gap-1"
          classList={{ 'menu-surface rounded-full pr-1': !!quick() }}
          style={{ left: `${pillPlace().x}px`, top: `${pillPlace().y}px` }}
        >
          <Button
            variant="secondary"
            size="sm"
            class="touch-none"
            data-testid="floating-window-pill"
            onPointerDown={dragPill}
            onClick={clickPill}
          >
            {props.title}
          </Button>
          {quick()}
        </div>
      }
    >
      <section
        aria-label={props.title}
        data-testid="floating-window"
        class="menu-surface fixed z-float pointer-events-auto flex flex-col overflow-hidden"
        style={{
          left: `${rect().x}px`,
          top: `${rect().y}px`,
          width: `${rect().width}px`,
          height: `${rect().height}px`,
        }}
      >
        <header class="flex shrink-0 items-center gap-1 border-b border-edge-muted py-1 pl-3 pr-1">
          <div
            data-testid="floating-window-title"
            class="min-w-0 flex-1 cursor-move touch-none select-none truncate text-sm font-medium"
            onPointerDown={(press) =>
              changeRect(press, (start, dx, dy) => ({
                ...start,
                x: start.x + dx,
                y: start.y + dy,
              }))
            }
          >
            {props.title}
          </div>
          {/* Above the resize grips, which reach over the header's edge. */}
          <div class="relative z-10 flex items-center gap-1">
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label="Minimize"
              onClick={() => props.onChange({ minimized: true })}
            >
              <MinusIcon class="size-3.5" />
            </Button>
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label="Close"
              onClick={props.onClose}
            >
              <XIcon class="size-3.5" />
            </Button>
          </div>
        </header>
        <Show when={quick()}>
          <div class="shrink-0 border-b border-edge-muted px-2 py-1">
            {quick()}
          </div>
        </Show>
        <div class="flex min-h-0 flex-1 flex-col">{props.children}</div>
        <For each={GRIPS}>
          {(grip) => (
            <div
              data-testid={`floating-window-grip-${grip.id}`}
              class="absolute touch-none"
              style={gripStyle(grip)}
              onPointerDown={(press) =>
                changeRect(press, (start, dx, dy) =>
                  resized(start, grip, dx, dy, viewport)
                )
              }
            />
          )}
        </For>
      </section>
    </Show>
  );
}
