import { createPlugin } from '@fullcalendar/core';
import type {
  EventDef,
  EventInstance,
  ViewProps,
  ViewPropsTransformer,
} from '@fullcalendar/core/internal';
import { draggedTaskOf } from '../core/calendar-session';

const DAY_MS = 24 * 60 * 60 * 1000;

/**
 * A task from the Tasks list dragged over a day (the all-day row, or Month)
 * would set its due date there. FullCalendar gives that drag the hour the
 * drag carries for a time, which covers no whole day, so a day draws nothing;
 * this draws it over the whole day as an event the chip renderer shows as the
 * faded flag. Marked as the drag's mirror, it also hides the dragged row's
 * own copy, as the hour block does over a time.
 */
class TaskDayDragViewPropsTransformer implements ViewPropsTransformer {
  transform(viewProps: ViewProps) {
    const drag = viewProps.eventDrag;
    if (!drag || drag.isEvent) return {};
    const { defs, instances } = drag.mutatedEvents;
    const dragged = Object.values(instances).filter((instance) => {
      const def = defs[instance.defId];
      return def?.allDay && draggedTaskOf(def.extendedProps) !== undefined;
    });
    if (dragged.length === 0) return {};
    const flagDefs = Object.fromEntries(
      dragged.map((instance): [string, EventDef] => {
        const def = defs[instance.defId];
        return [
          instance.defId,
          {
            ...def,
            ui: {
              ...def.ui,
              display: 'block',
              startEditable: false,
              durationEditable: false,
              classNames: ['calendar-task-drop-due', 'fc-event-mirror'],
            },
          },
        ];
      })
    );
    const flagInstances = Object.fromEntries(
      dragged.map((instance): [string, EventInstance] => [
        instance.instanceId,
        {
          ...instance,
          range: {
            start: instance.range.start,
            end: new Date(instance.range.start.valueOf() + DAY_MS),
          },
        },
      ])
    );
    return {
      eventDrag: null,
      eventStore: {
        defs: { ...viewProps.eventStore.defs, ...flagDefs },
        instances: { ...viewProps.eventStore.instances, ...flagInstances },
      },
    };
  }
}

export const taskDayDragRenderingPlugin = createPlugin({
  name: 'calendar-task-day-drag-rendering',
  viewPropsTransformers: [TaskDayDragViewPropsTransformer],
});
