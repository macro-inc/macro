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
 * a shape is the stage's (select, move, resize). Panels over the stage (find
 * and replace, the equation editor) keep their own touches.
 */

import { createSignal, onCleanup, onMount } from 'solid-js';

const MIDDLE_BUTTON = 1;
const LEFT_BUTTON = 0;

/** `PointerEvent.buttons` bits of the buttons that pan. */
const MIDDLE_BUTTONS = 4;
const LEFT_BUTTONS = 1;

interface Grab {
  pointer: number;
  /** The `buttons` bit of the button that started the pan. */
  button: number;
  x: number;
  y: number;
}

interface Finger {
  x: number;
  y: number;
  startX: number;
  startY: number;
  /** What the finger first touched, to replay a tap or long press there. */
  target: EventTarget;
  pointerId: number;
}

/** A finger must move this far (CSS px) before it pans or swipes. */
const TOUCH_SLOP = 10;
/** A swipe must cover this much (CSS px), mostly sideways, to turn the slide. */
const SWIPE_DISTANCE = 60;
/** Two taps this close in time (ms) and place (CSS px) are a double tap. */
export const DOUBLE_TAP_MS = 300;
const DOUBLE_TAP_DISTANCE = 30;
/** A still finger held this long (ms) outside the shapes is a long press. */
const LONG_PRESS_MS = 400;

/** What touch gestures need from the editor. */
export interface StageTouch {
  /** Whether a touch on this target is the stage's to read (not a panel's over it). */
  ownsTarget: (target: EventTarget | null) => boolean;
  /**
   * The slide's stage, where a tap or hold on the background around it is
   * replayed (the background itself has no handlers).
   */
  stage: () => Element;
  /** A held finger outside the shapes is about to open the slide's menu. */
  holdCanvas: () => void;
  /** Whether a finger landed on a shape or its handles: it is then the stage's. */
  onContent: (e: PointerEvent) => boolean;
  /** Whether the slide is zoomed past the stage (a finger then pans). */
  zoomed: () => boolean;
  /** Zooms by `factor` keeping the client point under the fingers. */
  zoomAt: (factor: number, x: number, y: number) => void;
  /** Fits the slide to the stage. */
  fit: () => void;
  /**
   * A finger held still on the stage's content: returns true when it took the
   * press (a word selected in the text being edited), so the stage's own
   * long press (its menu) is cancelled.
   */
  holdText: (e: PointerEvent) => boolean;
  /** After a pinch: a slide pinched smaller than the stage fits again. */
  settle: () => void;
  /** Turns to the next (1) or previous (-1) slide. */
  swipe: (direction: 1 | -1) => void;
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
  //
  // A finger that starts on a shape goes to the stage at once. A finger that
  // starts outside the shapes is held back until it shows what it is: a tap
  // (replayed to the stage, which deselects), a long press (replayed, so the
  // slide's menu opens), or a pan or swipe (the stage never sees it, so the
  // selection and the text being edited stay). A second finger makes a
  // pinch, and the stage is told the first finger's press is cancelled.

  const fingers = new Map<number, Finger>();
  let gesture: 'pinch' | 'pan' | 'swipe' | 'stage' | 'pending' | 'held' | null =
    null;
  let longPress: ReturnType<typeof setTimeout> | undefined;
  let lastTap: { time: number; x: number; y: number } | null = null;
  /** Events this primitive dispatched, which its listeners let through. */
  const replayed = new WeakSet<Event>();

  const replay = (
    type: 'pointerdown' | 'pointerup' | 'pointercancel',
    finger: Finger
  ) => {
    const event = new PointerEvent(type, {
      bubbles: true,
      cancelable: true,
      composed: true,
      pointerId: finger.pointerId,
      pointerType: 'touch',
      isPrimary: true,
      clientX: finger.x,
      clientY: finger.y,
      button: type === 'pointerdown' ? LEFT_BUTTON : -1,
      buttons: type === 'pointerdown' ? 1 : 0,
    });
    replayed.add(event);
    finger.target.dispatchEvent(event);
  };
  const stopLongPress = () => {
    clearTimeout(longPress);
    longPress = undefined;
  };
  const spread = () => {
    const [a, b] = [...fingers.values()];
    if (!a || !b) return { d: 0, x: 0, y: 0 };
    return {
      d: Math.hypot(a.x - b.x, a.y - b.y),
      x: (a.x + b.x) / 2,
      y: (a.y + b.y) / 2,
    };
  };

  /** Returns whether the event is the gesture's (kept from the stage). */
  const touchDown = (e: PointerEvent, touch: StageTouch) => {
    if (e.isPrimary) {
      // A fresh first finger: forget fingers whose lift was never seen.
      fingers.clear();
      gesture = null;
      stopLongPress();
    }
    // Every finger, the second too: a panel over the stage keeps its touches.
    if (!touch.ownsTarget(e.target)) return false;
    const stage = touch.stage();
    const finger: Finger = {
      x: e.clientX,
      y: e.clientY,
      startX: e.clientX,
      startY: e.clientY,
      target:
        e.target instanceof Node && stage.contains(e.target) ? e.target : stage,
      pointerId: e.pointerId,
    };
    const first = [...fingers.values()][0];
    fingers.set(e.pointerId, finger);
    if (fingers.size === 2) {
      // A second finger turns whatever the first started into a pinch.
      if (gesture === 'stage' && first) replay('pointercancel', first);
      stopLongPress();
      gesture = 'pinch';
      return true;
    }
    if (fingers.size > 2) return true;
    if (touch.onContent(e)) {
      gesture = 'stage';
      const down = e;
      longPress = setTimeout(() => {
        longPress = undefined;
        const moved = Math.hypot(
          finger.x - finger.startX,
          finger.y - finger.startY
        );
        if (gesture !== 'stage' || moved >= TOUCH_SLOP) return;
        if (!touch.holdText(down)) return;
        // The press is the word's now: the stage forgets it (and its menu).
        replay('pointercancel', finger);
        gesture = 'held';
      }, LONG_PRESS_MS);
      return false;
    }
    gesture = 'pending';
    longPress = setTimeout(() => {
      longPress = undefined;
      if (gesture !== 'pending') return;
      // Still and held: the slide's menu, not the menu of whatever was
      // right-clicked before. It opens now, as a right-click would: a
      // replayed press would start the menu's own, second hold timer.
      gesture = 'held';
      touch.holdCanvas();
      finger.target.dispatchEvent(
        new MouseEvent('contextmenu', {
          bubbles: true,
          cancelable: true,
          composed: true,
          clientX: finger.x,
          clientY: finger.y,
          button: 2,
        })
      );
    }, LONG_PRESS_MS);
    return true;
  };

  const touchMove = (e: PointerEvent, touch: StageTouch) => {
    const finger = fingers.get(e.pointerId);
    if (!finger) return false;
    if (gesture === 'held') return true;
    const before = spread();
    const dx = e.clientX - finger.x;
    const dy = e.clientY - finger.y;
    finger.x = e.clientX;
    finger.y = e.clientY;
    // A finger on content that moved past the slop is dragging, not holding,
    // even if it comes back before the hold would fire.
    if (
      gesture === 'stage' &&
      longPress &&
      Math.hypot(finger.x - finger.startX, finger.y - finger.startY) >=
        TOUCH_SLOP
    )
      stopLongPress();
    if (gesture === 'pinch') {
      const after = spread();
      // Zoom about where the fingers were, then follow them.
      if (before.d > 0 && after.d > 0)
        touch.zoomAt(after.d / before.d, before.x, before.y);
      options.host().scrollBy(before.x - after.x, before.y - after.y);
      return true;
    }
    if (gesture === 'pending') {
      const moved = Math.hypot(
        e.clientX - finger.startX,
        e.clientY - finger.startY
      );
      if (moved < TOUCH_SLOP) return true;
      stopLongPress();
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
    const cancelled = e.type === 'pointercancel';
    const was = gesture;
    if (was === 'stage' || was === 'held') stopLongPress();
    if (was === 'pending') {
      stopLongPress();
      if (!cancelled) {
        const tap = { time: e.timeStamp, x: finger.x, y: finger.y };
        if (
          lastTap &&
          tap.time - lastTap.time < DOUBLE_TAP_MS &&
          Math.hypot(tap.x - lastTap.x, tap.y - lastTap.y) < DOUBLE_TAP_DISTANCE
        ) {
          lastTap = null;
          touch.fit();
        } else {
          lastTap = tap;
          // A tap outside the shapes: the stage deselects, as for a click.
          replay('pointerdown', finger);
          replay('pointerup', finger);
        }
      }
    }
    if (was === 'swipe' && !cancelled) {
      const dx = finger.x - finger.startX;
      const dy = finger.y - finger.startY;
      if (Math.abs(dx) >= SWIPE_DISTANCE && Math.abs(dx) > 2 * Math.abs(dy))
        touch.swipe(dx < 0 ? 1 : -1);
    }
    if (fingers.size === 0) {
      if (was === 'pinch' || was === 'pan') touch.settle();
      gesture = null;
    } else if (was === 'pinch' && fingers.size === 1) {
      // The pinch is over: a slide pinched below fit fits again, and the
      // finger left on the glass pans. Two or more left keep pinching.
      touch.settle();
      gesture = 'pan';
    }
    return was !== 'stage';
  };

  // Space may still be held after focus moved into a field: a left press
  // pans only while Space may arm panning now.
  const startsPan = (e: PointerEvent) =>
    e.button === MIDDLE_BUTTON ||
    (e.button === LEFT_BUTTON && spaceHeld() && options.canHoldSpace());

  const onPointerDown = (e: PointerEvent) => {
    if (replayed.has(e)) return;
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
    setGrab({
      pointer: e.pointerId,
      button: e.button === MIDDLE_BUTTON ? MIDDLE_BUTTONS : LEFT_BUTTONS,
      x: e.clientX,
      y: e.clientY,
    });
  };

  const onPointerMove = (e: PointerEvent) => {
    if (replayed.has(e)) return;
    const touch = options.touch;
    if (e.pointerType === 'touch' && touch) {
      if (touchMove(e, touch)) e.stopPropagation();
      return;
    }
    const current = grab();
    if (!current || current.pointer !== e.pointerId) return;
    e.stopPropagation();
    // The button that started the pan was let go while another stays down
    // (no pointerup comes then): the pan ends.
    if (!(e.buttons & current.button)) {
      options.host().releasePointerCapture(e.pointerId);
      setGrab(null);
      return;
    }
    options.host().scrollBy(current.x - e.clientX, current.y - e.clientY);
    setGrab({ ...current, x: e.clientX, y: e.clientY });
  };

  const onPointerEnd = (e: PointerEvent) => {
    if (replayed.has(e)) return;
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
    // Held Space would otherwise scroll the page or press a button, and the
    // stage would type it into a selected text shape.
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) setSpaceHeld(true);
  };
  const onKeyUp = (e: KeyboardEvent) => {
    if (e.key !== ' ') return;
    setSpaceHeld(false);
    // A pan Space started ends with it; a middle-button pan goes on.
    const current = grab();
    if (current?.button === LEFT_BUTTONS) {
      if (options.host().hasPointerCapture(current.pointer))
        options.host().releasePointerCapture(current.pointer);
      setGrab(null);
    }
  };
  const release = () => {
    setSpaceHeld(false);
    setGrab(null);
    fingers.clear();
    gesture = null;
    stopLongPress();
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
      stopLongPress();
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
