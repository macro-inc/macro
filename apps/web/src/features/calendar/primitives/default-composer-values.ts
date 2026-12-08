import { dateTimeRangeValue } from '@app/components/date-time-range/time-range';
import { addMinutes } from 'date-fns';
import {
  defaultEditorInitialValues,
  type EventEditorConferenceChoice,
} from '../components/composer/event-form-model';
import { NEW_DRAFT_MINUTES, nextDraftStart } from '../core/composer-timing';

/** New-menu drafts start at the next half hour and last thirty minutes. */
export function defaultComposerValues(
  reference: Date,
  macroCallsEnabled: boolean,
  conference?: EventEditorConferenceChoice
) {
  const start = nextDraftStart(reference);
  return {
    ...defaultEditorInitialValues(reference, macroCallsEnabled),
    ...(conference ? { conference } : {}),
    ...dateTimeRangeValue({
      allDay: false,
      start,
      end: addMinutes(start, NEW_DRAFT_MINUTES),
    }),
  };
}
