import { t } from '@app/lib/i18n';
import type { CalendarCapabilities } from '@service-calendar/generated/schemas/calendarCapabilities';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import type { EventEditorConferenceChoice } from '../components/composer/event-form-model';

interface ConferenceChoice {
  value: EventEditorConferenceChoice;
  label: string;
}
const MACRO: ConferenceChoice = {
  value: 'macro',
  get label() {
    return t('calendar.macroCall');
  },
};
const MEET: ConferenceChoice = { value: 'google_meet', label: 'Google Meet' };
const TEAMS: ConferenceChoice = {
  value: 'microsoft_teams',
  label: 'Microsoft Teams',
};
const EXISTING: ConferenceChoice = {
  value: 'existing',
  get label() {
    return t('calendar.currentConferencing');
  },
};
const NONE: ConferenceChoice = {
  value: 'none',
  get label() {
    return t('calendar.noMeetingLink');
  },
};

export function createComposerConference(options: {
  provider: Accessor<CalendarCapabilities['conferenceProvider'] | undefined>;
  value: Accessor<EventEditorConferenceChoice>;
  canKeepExisting: Accessor<boolean>;
  /** Offers only keeping the event's meeting or none, as on an Outlook Teams meeting. */
  keepOrRemoveOnly: Accessor<boolean>;
  disabled: Accessor<boolean>;
  keptOtherProvider?: Accessor<boolean>;
  onChange: (value: EventEditorConferenceChoice) => void;
}) {
  const provider = createMemo(options.provider);
  const keepExisting = createMemo(options.canKeepExisting);
  const keepOrRemoveOnly = createMemo(options.keepOrRemoveOnly);
  const disabled = createMemo(options.disabled);
  // A new editable interval retires an open request from before a save or lock.
  const editableScope = createMemo(() => (disabled() ? undefined : Symbol()));
  const [requestedScope, setRequestedScope] = createSignal<symbol>();
  const choices = createMemo(() => {
    if (keepOrRemoveOnly() || options.keptOtherProvider?.())
      return [keepExisting() ? EXISTING : TEAMS, NONE];
    const choices: ConferenceChoice[] = [];
    choices.push(MACRO);
    const currentProvider = provider();
    if (currentProvider === 'microsoft_teams') choices.push(TEAMS);
    else if (currentProvider !== null && currentProvider !== 'other')
      choices.push(MEET);
    if (keepExisting()) choices.push(EXISTING);
    choices.push(NONE);
    return choices;
  });
  return {
    opened: () =>
      editableScope() !== undefined && requestedScope() === editableScope(),
    open: () => setRequestedScope(editableScope()),
    close: () => setRequestedScope(undefined),
    choices,
    selected: () =>
      choices().find((choice) => choice.value === options.value()) ??
      choices()[0],
    choose: (value: string) => {
      if (options.disabled()) return;
      const choice = choices().find((choice) => choice.value === value);
      if (choice) options.onChange(choice.value);
    },
  };
}
