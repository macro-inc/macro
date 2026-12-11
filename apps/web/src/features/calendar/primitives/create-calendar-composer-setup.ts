import { useCalendarFirstSync } from '@queries/calendar/first-sync';
import { type Accessor, createSignal, mergeProps } from 'solid-js';
import {
  type CalendarEventFormController,
  type CreateCalendarEventFormControllerOptions,
  createCalendarEventFormController,
} from '../components/composer/create-calendar-event-form-controller';
import type { CalendarComposerOptions } from '../core/composer';
import { createCalendarComposer } from './create-calendar-composer';

export type ComposerSetupSource = {
  form: CreateCalendarEventFormControllerOptions;
};
/** Shared controller/model assembly; each host supplies its own transport and lifecycle. */
export function createCalendarComposerSetup(
  source: ComposerSetupSource,
  options: (
    controller: CalendarEventFormController
  ) => Omit<CalendarComposerOptions, 'controller'>
) {
  // The form reads its clock in the composer's zone, which the composer
  // built on the form owns.
  const [composerZone, setComposerZone] = createSignal<{
    timeZone: Accessor<string>;
    changed: Accessor<boolean>;
  }>();
  const controller = createCalendarEventFormController(
    mergeProps(source.form, {
      clockTimeZone: () => composerZone()?.timeZone(),
      // A zone picked here is the one a save moves the event to, with the
      // days its clock shows.
      recurrenceZone: (clockTimeZone: string | undefined) =>
        composerZone()?.changed()
          ? undefined
          : source.form.recurrenceZone?.(clockTimeZone),
    })
  );
  const calendarFirstSync = useCalendarFirstSync(
    () => !source.form.isEdit && controller.calendarOptions().length === 0
  );
  const model = createCalendarComposer(
    mergeProps(
      {
        controller,
        get calendarFirstSync() {
          return calendarFirstSync();
        },
      },
      options(controller)
    )
  );
  setComposerZone({
    timeZone: model.timeZone,
    changed: model.timeZoneChanged,
  });
  return { controller, model };
}
