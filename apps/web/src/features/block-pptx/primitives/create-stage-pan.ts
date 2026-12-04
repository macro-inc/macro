/**
 * Panning the stage by dragging, as PowerPoint and Figma do: with the middle
 * button, or with the left button while Space is held. It scrolls the stage's
 * scroll host, so it only moves anything when the slide is zoomed past the
 * window. A pan never reaches the stage's own pointer handlers, so it changes
 * no selection.
 *
 * On touch, as in PowerPoint and Google Slides on phones and tablets: two
 * fingers pinch to zoom and pan; one finger dragged from outside every shape
 * pans a zoomed slide or, at fit, swipes to the next or previous slide; a
 * double tap outside the shapes fits the slide again. A finger that starts on
 * a shape is the stage's (select, move, resize).
 */

import { createSignal, onCleanup, onMount } from 'solid-js';

const MIDDLE_BUTTON = 1;
const LEFT_BUTTON = 0;

interface Grab {
  pointer: number;
  x: number;
  y: number;
}

interface Finger {
  x: number;
  y: number;
  startX: number;
  startY: number;
}

/** A finger must move this far (CSS px) before it pans or swipes. */
const TOUCH_SLOP = 10;
/** A swipe must cover this much (CSS px), mostly sideways, to turn the slide. */
const SWIPE_DISTANCE = 60;
/** Two taps this close together (ms) are a double tap. */
const DOUBLE_TAP_MS = 300;

/** What touch gestures need from the editor. */
export interface StageTouch {
  /** Whether a finger landed on a shape or its handles: it is then the stage's. */
  onContent: (e: PointerEvent) => boolean;
  /** Whether the slide is zoomed past the stage (a finger then pans). */
  zoomed: () => boolean;
  /** Zooms by `factor` keeping the client point under the fingers. */
  zoomAt: (factor: number, x: number, y: number) => void;
  /** Fits the slide to the stage. */
  fit: () => void;
  /** Turns to the next (1) or previous (-1) slide. */
  swipe: (direction: 1 | -1) => void;
  /** Abandons what the stage started for a finger that became a gesture. */
  cancelStage: () => void;
}

export function createStagePan(options: {
  /** The element that scrolls the stage. */
  host: () => HTMLElement;
  /** Whether Space may arm panning now (not while typing or presenting). */
  canHoldSpace: () => boolean;
  touch?: StageTouch;
}) {
  const [spaceHeld, setSpaceHeld] = createSignal(false);
  const [grab, setGrab] = createSignal<Grab | null>(null);
  /** The last press on the stage was a finger (handles grow for it). */
  const [touching, setTouching] = createSignal(false);

  // ---- touch -----------------------------------------------------------------

  const fingers = new Map<number, Finger>();
  /** The gesture the fingers make: a pinch, or one finger panning or swiping. */
  let gesture: 'pinch' | 'pan' | 'swipe' | 'stage' | 'pending' | null = null;
  let pinchFrom = 0;
  let lastTap = 0;
  const spread = () => {
    const [a, b] = [...fingers.values()];
    if (!a || !b) return { d: 0, x: 0, y: 0 };
    return {
      d: Math.hypot(a.x - b.x, a.y - b.y),
      x: (a.x + b.x) / 2,
      y: (a.y + b.y) / 2,
    };
  };

  /** Returns whether the touch pointer event is the gesture's (not the stage's). */
  const touchDown = (e: PointerEvent, touch: StageTouch) => {
    fingers.set(e.pointerId, {
      x: e.clientX,
      y: e.clientY,
      startX: e.clientX,
      startY: e.clientY,
    });
    if (fingers.size === 2) {
      // A second finger turns whatever the first started into a pinch.
      if (gesture === 'stage') touch.cancelStage();
      gesture = 'pinch';
      pinchFrom = spread().d;
      return true;
    }
    if (fingers.size > 2) return true;
    gesture = touch.onContent(e) ? 'stage' : 'pending';
    if (gesture === 'pending') {
      const now = e.timeStamp;
      if (now - lastTap < DOUBLE_TAP_MS) {
        lastTap = 0;
        touch.fit();
        return true;
      }
      lastTap = now;
    }
    return false;
  };

  const touchMove = (e: PointerEvent, touch: StageTouch) => {
    const finger = fingers.get(e.pointerId);
    if (!finger) return false;
    const before = spread();
    const dx = e.clientX - finger.x;
    const dy = e.clientY - finger.y;
    finger.x = e.clientX;
    finger.y = e.clientY;
    if (gesture === 'pinch') {
      const after = spread();
      if (pinchFrom > 0 && after.d > 0)
        touch.zoomAt(after.d / before.d, after.x, after.y);
      options.host().scrollBy(before.x - after.x, before.y - after.y);
      return true;
    }
    if (gesture === 'pending') {
      const moved = Math.hypot(
        e.clientX - finger.startX,
        e.clientY - finger.startY
      );
      if (moved < TOUCH_SLOP) return false;
      // The stage began a marquee for this finger; it is a pan or swipe now.
      touch.cancelStage();
      gesture = touch.zoomed() ? 'pan' : 'swipe';
    }
    if (gesture === 'pan') {
      options.host().scrollBy(-dx, -dy);
      return true;
    }
    return gesture === 'swipe';
  };

  const touchUp = (e: PointerEvent, touch: StageTouch) => {
    const finger = fingers.get(e.pointerId);
    if (!finger) return false;
    fingers.delete(e.pointerId);
    const was = gesture;
    if (was === 'swipe') {
      const dx = finger.x - finger.startX;
      const dy = finger.y - finger.startY;
      if (Math.abs(dx) >= SWIPE_DISTANCE && Math.abs(dx) > 2 * Math.abs(dy))
        touch.swipe(dx < 0 ? 1 : -1);
    }
    if (fingers.size === 0) gesture = null;
    else if (was === 'pinch') gesture = 'pinch';
    return was === 'pinch' || was === 'pan' || was === 'swipe';
  };

  const startsPan = (e: PointerEvent) =>
    e.button === MIDDLE_BUTTON || (e.button === LEFT_BUTTON && spaceHeld());

  const onPointerDown = (e: PointerEvent) => {
    setTouching(e.pointerType === 'touch');
    const touch = options.touch;
    if (e.pointerType === 'touch' && touch) {
      if (touchDown(e, touch)) {
        e.preventDefault();
        e.stopPropagation();
      }
      return;
    }
    if (!startsPan(e)) return;
    // Captured before the stage sees it: no selection, no text editing.
    e.preventDefault();
    e.stopPropagation();
    options.host().setPointerCapture(e.pointerId);
    setGrab({ pointer: e.pointerId, x: e.clientX, y: e.clientY });
  };

  const onPointerMove = (e: PointerEvent) => {
    const touch = options.touch;
    if (e.pointerType === 'touch' && touch) {
      if (touchMove(e, touch)) e.stopPropagation();
      return;
    }
    const current = grab();
    if (!current || current.pointer !== e.pointerId) return;
    e.stopPropagation();
    options.host().scrollBy(current.x - e.clientX, current.y - e.clientY);
    setGrab({ pointer: e.pointerId, x: e.clientX, y: e.clientY });
  };

  const onPointerEnd = (e: PointerEvent) => {
    const touch = options.touch;
    if (e.pointerType === 'touch' && touch) {
      if (touchUp(e, touch)) e.stopPropagation();
      return;
    }
    if (grab()?.pointer !== e.pointerId) return;
    e.stopPropagation();
    setGrab(null);
  };

  // The middle button's autoscroll (and paste on Linux) start from these.
  const onMouseDown = (e: MouseEvent) => {
    if (e.button === MIDDLE_BUTTON) e.preventDefault();
  };
  const onAuxClick = (e: MouseEvent) => {
    if (e.button === MIDDLE_BUTTON) e.preventDefault();
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== ' ' || !options.canHoldSpace()) return;
    // Held Space would otherwise scroll the page or press a button.
    e.preventDefault();
    if (!e.repeat) setSpaceHeld(true);
  };
  const onKeyUp = (e: KeyboardEvent) => {
    if (e.key === ' ') setSpaceHeld(false);
  };
  const release = () => {
    setSpaceHeld(false);
    setGrab(null);
  };

  onMount(() => {
    const host = options.host();
    const capture = { capture: true };
    host.addEventListener('pointerdown', onPointerDown, capture);
    host.addEventListener('pointermove', onPointerMove, capture);
    host.addEventListener('pointerup', onPointerEnd, capture);
    host.addEventListener('pointercancel', onPointerEnd, capture);
    host.addEventListener('mousedown', onMouseDown, capture);
    host.addEventListener('auxclick', onAuxClick, capture);
    document.addEventListener('keydown', onKeyDown, capture);
    document.addEventListener('keyup', onKeyUp, capture);
    window.addEventListener('blur', release);
    onCleanup(() => {
      host.removeEventListener('pointerdown', onPointerDown, capture);
      host.removeEventListener('pointermove', onPointerMove, capture);
      host.removeEventListener('pointerup', onPointerEnd, capture);
      host.removeEventListener('pointercancel', onPointerEnd, capture);
      host.removeEventListener('mousedown', onMouseDown, capture);
      host.removeEventListener('auxclick', onAuxClick, capture);
      document.removeEventListener('keydown', onKeyDown, capture);
      document.removeEventListener('keyup', onKeyUp, capture);
      window.removeEventListener('blur', release);
    });
  });

  return {
    touching,
    /** The cursor the stage shows: an open hand while armed, a closed one while dragging. */
    cursor: () => {
      if (grab()) return 'grabbing';
      return spaceHeld() ? 'grab' : undefined;
    },
  };
}
