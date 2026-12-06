import type { Accessor } from 'solid-js';
import type {
  EventEditorConferenceChoice,
  EventEditorInitialValues,
} from '../components/composer/event-form-model';
import type { CalendarEvent } from '../types';
import type { CreatedCalendarEvent } from './composer';
import type { DayDraftRangeBinding } from './day-draft';

export interface ComposerOpenRequest {
  event?: CalendarEvent;
  initialValues?: EventEditorInitialValues;
  /** The source generated the conference value; an explicit draft or event choice never opts in. */
  useConferencePreference?: boolean;
  suggestedValues?: Promise<Partial<EventEditorInitialValues>>;
  initialDrawerHeight?: number;
  /** Only a phone Day-slot creation uses a resizable unsaved grid draft. */
  dayDraftRange?: DayDraftRangeBinding;
  anchorRect?: Accessor<DOMRectReadOnly | undefined>;
  returnFocus?: HTMLElement;
  onCalendarChange?: (calendarId: string, color: string) => void;
  onCreated?: (created: CreatedCalendarEvent) => void;
  onClose?: () => void;
}

/** Only generated creation defaults opt in; supplied event and draft choices are authoritative. */
export function withComposerConferencePreference(
  request: ComposerOpenRequest,
  preferred: Exclude<EventEditorConferenceChoice, 'existing'> | undefined
): ComposerOpenRequest {
  if (
    !request.useConferencePreference ||
    request.event ||
    !request.initialValues ||
    !preferred
  )
    return request;
  return {
    ...request,
    initialValues: { ...request.initialValues, conference: preferred },
  };
}
