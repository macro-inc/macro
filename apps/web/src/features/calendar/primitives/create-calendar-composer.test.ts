import { createRoot } from 'solid-js';
import { afterEach, expect, it } from 'vitest';
import { createCalendarEventFormController } from '../components/composer/create-calendar-event-form-controller';
import { defaultEditorInitialValues } from '../components/composer/event-form-model';
import { createCalendarComposer } from './create-calendar-composer';

const disposers: (() => void)[] = [];

afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
});

function composer(options: { isEdit: boolean; eventColor?: string }) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    const controller = createCalendarEventFormController({
      initialValue: {
        ...defaultEditorInitialValues(new Date(), true),
        calendarId: 'work',
      },
      isEdit: options.isEdit,
      calendarOptions: () => [
        { id: 'work', label: 'Work', color: '#039be5' },
        { id: 'home', label: 'Home', color: '#0b8043' },
      ],
      guestOptions: () => [],
    });
    const model = createCalendarComposer({
      controller,
      pending: false,
      isEdit: options.isEdit,
      eventColor: options.eventColor,
      onSubmit: () => {},
    });
    return { controller, model };
  });
}

it("shows a saved event's own color over its calendar's", () => {
  const { model } = composer({ isEdit: true, eventColor: '#f4511e' });
  expect(model.eventColor()).toBe('#f4511e');
});

it("shows the calendar's color for a saved event without its own", () => {
  const { model } = composer({ isEdit: true });
  expect(model.eventColor()).toBe('#039be5');
});

it('follows the calendar a new event is saved to', () => {
  const { controller, model } = composer({ isEdit: false });
  controller.setField('calendarId', 'home');
  expect(model.eventColor()).toBe('#0b8043');
});
