/**
 * Panning the stage by dragging, as PowerPoint and Figma do: with the middle
 * button, or with the left button while Space is held. It scrolls the stage's
 * scroll host, so it only moves anything when the slide is zoomed past the
 * window. A pan never reaches the stage's own pointer handlers, so it changes
 * no selection.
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

export function createStagePan(options: {
  /** The element that scrolls the stage. */
  host: () => HTMLElement;
  /** Whether Space may arm panning now (not while typing or presenting). */
  canHoldSpace: () => boolean;
}) {
  const [spaceHeld, setSpaceHeld] = createSignal(false);
  const [grab, setGrab] = createSignal<Grab | null>(null);

  // Space may still be held after focus moved into a field: a left press
  // pans only while Space may arm panning now.
  const startsPan = (e: PointerEvent) =>
    e.button === MIDDLE_BUTTON ||
    (e.button === LEFT_BUTTON && spaceHeld() && options.canHoldSpace());

  const onPointerDown = (e: PointerEvent) => {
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
    /** The cursor the stage shows: an open hand while armed, a closed one while dragging. */
    cursor: () => {
      if (grab()) return 'grabbing';
      return spaceHeld() ? 'grab' : undefined;
    },
  };
}
