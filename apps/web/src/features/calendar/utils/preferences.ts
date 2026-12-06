import { createSharedRoot } from '@solid-primitives/rootless';
import { makePersisted } from '@solid-primitives/storage';
import type { Accessor } from 'solid-js';
import { createStore } from 'solid-js/store';
import {
  CALENDAR_PREFERENCES_KEY,
  getPreferredCalendarPeriodView,
} from '../calendar-preferences';
import type { EventEditorConferenceChoice } from '../components/composer/event-form-model';
import type {
  CalendarPeriodView,
  CalendarTimeFormat,
  CalendarWeekStart,
} from '../types';
import { getDefaultCalendarTimeFormat } from './time-format';

interface CalendarPreferences {
  periodView: CalendarPeriodView;
  hiddenSourceIds: string[];
  teamOooMemberSelections: Record<string, string[] | undefined>;
  sourceColors: Record<string, string | undefined>;
  accountColors: Record<string, string | undefined>;
  showWeekends: boolean;
  weekStartsOn: CalendarWeekStart;
  timeFormat: CalendarTimeFormat;
  showNextMeetingBadge: boolean;
  conferenceChoices: Record<string, EventEditorConferenceChoice | undefined>;
}

/** One persisted store, so preference changes reach invitation cards outside the calendar. */
export const useCalendarPreferences = createSharedRoot(() => {
  const defaultPreferences: CalendarPreferences = {
    periodView: getPreferredCalendarPeriodView(),
    hiddenSourceIds: [],
    teamOooMemberSelections: {},
    sourceColors: {},
    accountColors: {},
    showWeekends: true,
    weekStartsOn: 0,
    timeFormat: getDefaultCalendarTimeFormat(),
    showNextMeetingBadge: true,
    conferenceChoices: {},
  };
  const [preferences, setPreferences] = makePersisted(
    createStore<CalendarPreferences>(defaultPreferences),
    {
      name: CALENDAR_PREFERENCES_KEY,
      deserialize: (value) => ({
        ...defaultPreferences,
        ...(JSON.parse(value) as Partial<CalendarPreferences>),
      }),
    }
  );
  return [preferences, setPreferences] as const;
});

/** Call choices belong to a person, not to the last account signed into this browser. */
export function useCalendarConferencePreference(
  userId: Accessor<string | undefined>
) {
  const [preferences, setPreferences] = useCalendarPreferences();
  return {
    value: () => {
      const id = userId();
      const value = id ? preferences.conferenceChoices[id] : undefined;
      return value === 'macro' ||
        value === 'google_meet' ||
        value === 'microsoft_teams' ||
        value === 'none'
        ? value
        : undefined;
    },
    remember: (value: EventEditorConferenceChoice) => {
      const id = userId();
      // An imported event's existing meeting is not a reusable call type.
      if (!id || value === 'existing') return;
      setPreferences('conferenceChoices', id, value);
    },
  };
}
