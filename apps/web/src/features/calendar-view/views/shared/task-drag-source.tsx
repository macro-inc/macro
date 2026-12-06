import { taskDragEventData } from '@app/features/calendar/core/calendar-session';
import { Draggable } from '@fullcalendar/interaction';
import { onCleanup } from 'solid-js';

/**
 * Lets the Tasks rows under `element` be dragged onto the grid, each shown as
 * the planned hour it would become. Loaded only where rows can be dropped, so
 * FullCalendar stays out of the lists that can't.
 */
export function TaskDragSource(props: {
  element: HTMLElement;
  titleOf: (taskId: string) => string;
}) {
  const draggable = new Draggable(props.element, {
    itemSelector: '[data-calendar-task]',
    eventData: (row) => {
      const id = row.dataset.calendarTask ?? '';
      return taskDragEventData({ id, title: props.titleOf(id) });
    },
  });
  onCleanup(() => draggable.destroy());
  return null;
}
