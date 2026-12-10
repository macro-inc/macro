import type { CalendarUpdateScope } from '@service-email/client';
import type { CalendarAttendee } from '@service-storage/generated/schemas/calendarAttendee';
import type { CalendarEventFormController } from '../components/composer/create-calendar-event-form-controller';
import type {
  EventEditorDisabledFields,
  EventEditorSubmitValues,
} from '../components/composer/event-form-model';
import type { CalendarEvent, CalendarTimeFormat } from '../types';
import type {
  ComposerInitialMetadata,
  ComposerMetadataChanges,
} from './composer-metadata';

/** A newly created event and the time accepted by the write adapter. */
export interface CreatedCalendarEvent {
  eventId: string;
  time: EventEditorSubmitValues['time'];
}

/** Host-owned data and actions for the new calendar composer, without UI slots. */
export interface CalendarComposerOptions {
  controller: CalendarEventFormController;
  pending: boolean;
  macroCallsEnabled?: boolean;
  /** Original saved link, never a draft link generated before save. */
  existingConference?: {
    url: string;
    /** The saved event's span, so Join stands out as it starts. */
    start?: string;
    end?: string;
    /** The calendar's account, which Join signs in as. */
    accountEmail?: string;
    /** The saved provider meeting, also on an event with a Macro call. */
    provider?: CalendarEvent['conferenceProvider'];
  };
  disabled?: boolean;
  isEdit?: boolean;
  /** The edited event's own color, which wins over its calendar's. */
  eventColor?: string;
  /** A new event waiting for its first writable calendar to finish importing. */
  calendarFirstSync?: boolean;
  /** No calendar to offer: the host explains why instead of an empty choice. */
  calendarChoiceHidden?: boolean;
  timeFormat?: CalendarTimeFormat;
  initialMetadata?: ComposerInitialMetadata;
  disabledFields?: EventEditorDisabledFields;
  addOnlyGuests?: boolean;
  organizer?: { email: string; name?: string };
  attendees?: CalendarAttendee[];
  guestsReadOnlyReason?: string;
  guestListHidden?: boolean;
  guestPolicyEditable?: boolean;
  detailsReadOnlyReason?: string;
  visibilityReadOnlyReason?: string;
  showRecurringEditNotice?: boolean;
  onCalendarChange?: (calendarId: string, color: string) => void;
  onDirtyChange?: (dirty: boolean) => void;
  onSubmit: (
    values: EventEditorSubmitValues,
    scope?: CalendarUpdateScope,
    metadata?: ComposerMetadataChanges
  ) => void;
}
