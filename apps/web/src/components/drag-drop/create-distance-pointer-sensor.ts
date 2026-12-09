import { useDragDropContext } from '@thisbeyond/solid-dnd';
import { onCleanup, onMount } from 'solid-js';

/** The stock pointer sensor activates after 250ms or 10px. This one has no timer. */
export function createDistancePointerSensor(
  distance: number,
  onCancel: () => void,
  options: { id?: string; manual?: boolean } = {}
) {
  const context = useDragDropContext();
  if (!context)
    throw new Error('Distance pointer sensor requires DragDropProvider');
  const [state, actions] = context;
  const id = options.id ?? 'distance-pointer-sensor';
  let pendingId: string | number | undefined;
  let origin = { x: 0, y: 0 };
  let cancelled = false;
  let attached = false;
  const isActive = () => state.active.sensorId === id;
  const clearSelection = () => window.getSelection()?.removeAllRanges();

  const detach = () => {
    document.removeEventListener('mousemove', move);
    document.removeEventListener('mouseup', up);
    document.removeEventListener('selectionchange', clearSelection);
    document.removeEventListener('keydown', cancelOnEscape, true);
    window.removeEventListener('blur', cancelOnBlur);
    attached = false;
    pendingId = undefined;
    cancelled = false;
  };
  const attach = (event: MouseEvent, draggableId: string | number) => {
    if (event.button !== 0 || attached) return;
    origin = { x: event.clientX, y: event.clientY };
    pendingId = draggableId;
    attached = true;
    document.addEventListener('mousemove', move);
    document.addEventListener('mouseup', up);
    if (options.manual) {
      document.addEventListener('keydown', cancelOnEscape, true);
      window.addEventListener('blur', cancelOnBlur);
    }
  };
  const move = (event: MouseEvent) => {
    // A release over an iframe or outside the window never reaches mouseup
    // here, so a move with no button held ends the press or drag instead of
    // leaving it for the next click to drop. Synthetic moves can omit buttons,
    // so before activation only real input is checked.
    if (event.buttons === 0 && (isActive() || event.isTrusted)) {
      cancel(true);
      return;
    }
    if (cancelled) return;
    const coordinates = { x: event.clientX, y: event.clientY };
    if (!state.active.sensor && pendingId !== undefined) {
      if (
        Math.hypot(coordinates.x - origin.x, coordinates.y - origin.y) >
        distance
      ) {
        actions.sensorStart(id, origin);
        actions.dragStart(pendingId);
        clearSelection();
        document.addEventListener('selectionchange', clearSelection);
      }
    } else if (state.active.sensor && !isActive()) {
      detach();
      return;
    }
    if (isActive()) {
      event.preventDefault();
      actions.sensorMove(coordinates);
    }
  };
  const up = (event: MouseEvent) => {
    if (event.button !== 0) return;
    const active = isActive();
    detach();
    if (active) {
      event.preventDefault();
      if (state.active.draggable) {
        // The pointer can rest over another target after a scroll with no
        // mousemove, so drop on what is under the release, not the last move.
        actions.sensorMove({ x: event.clientX, y: event.clientY });
        actions.detectCollisions();
        actions.dragEnd();
      }
      actions.sensorEnd();
    }
  };
  /** Escape keeps the active sensor claimed until mouseup. Blur releases it immediately. */
  const cancel = (release = false) => {
    if (!attached) return false;
    const active = isActive();
    if (active) {
      const firstCancellation = !cancelled;
      cancelled = true;
      if (firstCancellation && state.active.draggable) {
        onCancel();
        actions.dragEnd();
      }
      if (release) {
        detach();
        actions.sensorEnd();
      }
    } else {
      detach();
    }
    return true;
  };
  const cancelOnEscape = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || !cancel()) return;
    event.preventDefault();
    event.stopPropagation();
  };
  const cancelOnBlur = () => cancel(true);

  onMount(() =>
    actions.addSensor({
      id,
      activators: options.manual ? {} : { mousedown: attach },
    })
  );
  onCleanup(() => {
    cancel(true);
    actions.removeSensor(id);
  });
  return { cancel, start: attach };
}
