import { type Accessor, createSignal, onCleanup } from 'solid-js';
import {
  type StatusCategoryLayout,
  type StatusDropTarget,
  type StatusRowLayout,
  statusDropTarget,
} from '../core/status-drop';
import { STATUS_CATEGORIES, type StatusCategory } from '../core/status-editor';

export type StatusDrag = {
  id: string;
  target: StatusDropTarget;
  /** Where the lifted row is drawn, in viewport pixels. */
  top: number;
  left: number;
  width: number;
};

type DragStart = {
  container: HTMLElement;
  /** The pointer's last viewport y, to re-target when the page scrolls. */
  y: number;
  id: string;
  category: StatusCategory;
  pointerId: number;
  grabOffset: number;
  left: number;
  width: number;
  rows: StatusRowLayout[];
  categories: StatusCategoryLayout[];
};

/** Boxes relative to the card, so scrolling during a drag keeps them right. */
function measure<T>(
  container: HTMLElement,
  selector: string,
  read: (
    element: HTMLElement,
    box: { top: number; bottom: number }
  ) => T | undefined
) {
  const origin = container.getBoundingClientRect().top;
  return [...container.querySelectorAll<HTMLElement>(selector)].flatMap(
    (element) => {
      const rect = element.getBoundingClientRect();
      return (
        read(element, {
          top: rect.top - origin,
          bottom: rect.bottom - origin,
        }) ?? []
      );
    }
  );
}

/**
 * Drag a status by its handle with a mouse, a finger or a pen; solid-dnd's
 * sensor listens to the mouse only, and phones drag the same handles. The
 * card's rows and category groups are measured once when the drag starts.
 */
export function createStatusDrag(options: {
  container: Accessor<HTMLElement | undefined>;
  enabled: Accessor<boolean>;
  canChangeCategory: (id: string) => boolean;
  categoryOf: (id: string) => StatusCategory | undefined;
  onDrop: (id: string, target: StatusDropTarget) => void;
}) {
  const [drag, setDrag] = createSignal<StatusDrag>();
  let start: DragStart | undefined;

  const stop = () => {
    start = undefined;
    setDrag(undefined);
    window.removeEventListener('keydown', cancelOnEscape, true);
    window.removeEventListener('pointermove', onPointerMove);
    window.removeEventListener('pointerup', onPointerUp);
    window.removeEventListener('pointercancel', onPointerCancel);
    window.removeEventListener('scroll', onScroll, true);
  };

  function cancelOnEscape(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    stop();
  }

  const update = (y: number) => {
    if (!start) return;
    start.y = y;
    const target = statusDropTarget({
      id: start.id,
      y: y - start.container.getBoundingClientRect().top,
      category: start.category,
      canChangeCategory: options.canChangeCategory(start.id),
      rows: start.rows,
      categories: start.categories,
    });
    setDrag({
      id: start.id,
      target,
      top: y - start.grabOffset,
      left: start.left,
      width: start.width,
    });
  };

  const onPointerDown = (id: string, event: PointerEvent) => {
    const container = options.container();
    const category = options.categoryOf(id);
    if (!container || !category || !options.enabled()) return;
    if (event.pointerType === 'mouse' && event.button !== 0) return;
    const row = container.querySelector<HTMLElement>(
      `[data-status-row="${CSS.escape(id)}"]`
    );
    if (!row) return;
    event.preventDefault();
    const rect = row.getBoundingClientRect();
    start = {
      container,
      y: event.clientY,
      id,
      category,
      pointerId: event.pointerId,
      grabOffset: event.clientY - rect.top,
      left: rect.left,
      width: rect.width,
      rows: measure(container, '[data-status-row]', (element, box) => {
        const rowId = element.dataset.statusRow;
        const rowCategory = rowId ? options.categoryOf(rowId) : undefined;
        if (!rowId || !rowCategory) return undefined;
        return {
          id: rowId,
          category: rowCategory,
          top: box.top,
          bottom: box.bottom,
        };
      }),
      categories: measure(
        container,
        '[data-status-category]',
        (element, box) => {
          const value = STATUS_CATEGORIES.find(
            (category) => category === element.dataset.statusCategory
          );
          return value ? { category: value, ...box } : undefined;
        }
      ),
    };
    // The dragged row leaves the DOM for its drop slot, taking the handle
    // and any pointer capture with it, so the drag listens on the window.
    window.addEventListener('keydown', cancelOnEscape, true);
    window.addEventListener('pointermove', onPointerMove);
    window.addEventListener('pointerup', onPointerUp);
    window.addEventListener('pointercancel', onPointerCancel);
    window.addEventListener('scroll', onScroll, true);
    update(event.clientY);
  };

  function onPointerMove(event: PointerEvent) {
    if (start?.pointerId !== event.pointerId) return;
    event.preventDefault();
    update(event.clientY);
  }

  function onPointerUp(event: PointerEvent) {
    const current = drag();
    if (start?.pointerId !== event.pointerId) return;
    stop();
    if (current && !current.target.refused)
      options.onDrop(current.id, current.target);
  }

  function onScroll() {
    if (start) update(start.y);
  }

  function onPointerCancel(event: PointerEvent) {
    if (start?.pointerId === event.pointerId) stop();
  }

  onCleanup(stop);

  return {
    drag,
    handle: (id: string) => ({
      onPointerDown: (event: PointerEvent) => onPointerDown(id, event),
    }),
  };
}
