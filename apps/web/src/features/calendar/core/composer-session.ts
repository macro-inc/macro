import type { Accessor } from 'solid-js';
import type { EventEditorInitialValues } from '../components/composer/event-form-model';
import type { CalendarEvent } from '../types';
import type { CreatedCalendarEvent } from './composer';
import type { ComposerInitialMetadata } from './composer-metadata';

/** A failed optimistic create, retained only in local navigation state. */
export interface ComposerRecovery {
  id: string;
  initialValues: EventEditorInitialValues;
  initialMetadata: ComposerInitialMetadata;
  error: string;
}

import type { DayDraftRangeBinding } from './day-draft';

export type ComposerReturnFocus = HTMLElement | (() => HTMLElement | undefined);

export interface ComposerOpenRequest {
  event?: CalendarEvent;
  initialValues?: EventEditorInitialValues;
  initialMetadata?: ComposerInitialMetadata;
  initialError?: string;
  onCreateFailed?: (recovery: ComposerRecovery) => void;
  /** The source generated the conference value; an explicit draft or event choice never opts in. */
  useConferencePreference?: boolean;
  suggestedValues?: Promise<Partial<EventEditorInitialValues>>;
  initialDrawerHeight?: number;
  /** Only a phone Day-slot creation uses a resizable unsaved grid draft. */
  dayDraftRange?: DayDraftRangeBinding;
  anchorRect?: Accessor<DOMRectReadOnly | undefined>;
  returnFocus?: ComposerReturnFocus;
  onCalendarChange?: (calendarId: string, color: string) => void;
  onCreated?: (created: CreatedCalendarEvent) => void;
  onClose?: () => void;
}
