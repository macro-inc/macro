import { DateTimeRangeFields } from '@app/components/date-time-range/date-time-range-fields';
import { createDeviceTimeZone } from '@app/features/calendar-time-zone/device-time-zone';
import { formatLocale, t } from '@app/lib/i18n';
import { MarkdownTextarea } from '@core/component/LexicalMarkdown/component/core/MarkdownTextarea';
import { fireAndForget } from '@core/util/fireAndForget';
import { isValid, parseISO } from 'date-fns';
import {
  COMMAND_PRIORITY_HIGH,
  KEY_ENTER_COMMAND,
  type LexicalEditor,
} from 'lexical';
import {
  createEffect,
  createMemo,
  createUniqueId,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import {
  EventComposerCalendarPill,
  EventComposerGuestsPill,
  EventComposerLocationPill,
  EventComposerRecurrencePill,
} from '../../calendar/components/composer/EventPropertyPills';
import { EventTitleInput } from '../../calendar/components/composer/EventTitleInput';
import {
  createEventEditorState,
  type EventEditorInitialValues,
  guestEmail,
} from '../../calendar/components/composer/event-form-model';
import { CustomRecurrence } from '../../calendar/components/composer/recurrence/CustomRecurrence';
import { useCalendarTimeZoneSettingFlag } from '../../calendar/hooks/use-calendar-ui-flag';
import { composerTimeZoneLabel } from '../../calendar/primitives/composer-time-zone';
import { useCalendarPreferences } from '../../calendar/utils/preferences';
import { buildRecurrenceLines } from '../../calendar/utils/recurrence';
import { formatCalendarTime } from '../../calendar/utils/time-format';
import type { InputDisplay } from '../context/capabilities';
import { formatRecipientTerms } from '../core/recipients';
import { parseRecurrenceDraft } from '../core/recurrence';
import { createRecipientSelection } from '../primitives/recipient-selection';
import type { UniversalInputController } from '../primitives/universal-input';
import { composerRecipients } from '../queries/composer-recipients';

/** Reuse the calendar composer's date/time menus and editable property pills. */
export function CalendarDraft(props: {
  state: UniversalInputController;
  actions: InputDisplay;
}) {
  const s = props.state;
  const a = props.actions;
  const hintId = createUniqueId();
  const [preferences] = useCalendarPreferences();
  const namesPlace = useCalendarTimeZoneSettingFlag();
  const deviceZone = createDeviceTimeZone();
  onCleanup(() => a.captureCalendarEditor?.(undefined));
  // The description is an editor whose own Enter would add a paragraph first,
  // so it takes Ctrl/Cmd+Enter itself and leaves Enter and Shift+Enter alone.
  const submitFromDescription = (editor: LexicalEditor) =>
    editor.registerCommand(
      KEY_ENTER_COMMAND,
      (event) => {
        if (!event || !(event.metaKey || event.ctrlKey) || event.isComposing)
          return false;
        event.preventDefault();
        event.stopPropagation();
        fireAndForget(s.submit(), 'universal-input');
        return true;
      },
      COMMAND_PRIORITY_HIGH
    );
  let stopSubmitFromDescription = () => {};
  onCleanup(() => stopSubmitFromDescription());
  const calendars = createMemo(() =>
    a.calendars().map((calendar) => ({
      id: calendar.id,
      label: `${calendar.name} · ${calendar.emailAddress}`,
      color: 'var(--color-accent)',
    }))
  );
  const selection = createRecipientSelection(
    () => s.fields().guests,
    (text) => composerRecipients(text, a.person),
    (guests) => formatRecipientTerms(guests.map(guestEmail)),
    (text) => s.edit('guests', text)
  );
  const guests = selection.selected;
  const options = createMemo(() =>
    guests().filter((person) => person.kind !== 'custom')
  );
  const recurrenceValues = (): EventEditorInitialValues => {
    const fields = s.fields();
    const config = parseRecurrenceDraft(fields.recurrence);
    return {
      title: fields.title,
      description: fields.body,
      allDay: false,
      start: fields.start,
      end: fields.end,
      guests: fields.guests,
      location: fields.location,
      conference: 'none',
      recurrenceLines: config ? buildRecurrenceLines(config, false) : [],
    };
  };
  // The draft's clock times are already in the person's zone, so the repeat
  // rule reads them as they are; the submission puts both in that zone.
  const repetition = createEventEditorState({
    initialValues: recurrenceValues(),
    state: recurrenceValues,
  });
  createEffect(
    on(
      [() => s.fields().recurrence, () => s.fields().start.slice(0, 10)],
      ([, day], previous) => {
        // Reclassify a fixed manual rule against the new start day so the pill
        // cannot describe a recomputed preset while submission retains the old rule.
        if (
          day !== previous?.[1] ||
          !s.draft().edited.calendar.includes('recurrence')
        )
          repetition.replaceInitialValues(recurrenceValues());
      }
    )
  );
  const saveRepetition = () => {
    const config = repetition.recurrenceConfig();
    const value = config ? JSON.stringify(config) : '';
    if (value !== s.fields().recurrence) s.edit('recurrence', value);
  };
  const assumption = () => {
    const phrase = s.fields().start_assumption;
    if (s.draft().edited.calendar.includes('start') || !phrase) return;
    const start = parseISO(s.fields().start);
    if (!isValid(start)) return;
    return t('calendar.draftAssumedStart', {
      time: formatCalendarTime(start, preferences.timeFormat),
      phrase,
    });
  };
  // Ctrl/Cmd+Enter creates the event from any field, its popovers too: Solid
  // hands their keys to this root through their portals.
  const submitOnModEnter = (event: KeyboardEvent) => {
    if (
      event.key !== 'Enter' ||
      !(event.metaKey || event.ctrlKey) ||
      event.isComposing
    )
      return;
    event.preventDefault();
    fireAndForget(s.submit(), 'universal-input');
  };
  const changeStart = (start: string) => {
    const duration =
      new Date(s.fields().end).getTime() - new Date(s.fields().start).getTime();
    s.edit('start', start);
    if (duration > 0 && Number.isFinite(new Date(start).getTime())) {
      const end = new Date(new Date(start).getTime() + duration);
      const local = new Date(end.getTime() - end.getTimezoneOffset() * 60000)
        .toISOString()
        .slice(0, 16);
      s.edit('end', local);
    }
  };
  return (
    <div class="space-y-4" onKeyDown={submitOnModEnter}>
      <DateTimeRangeFields
        subject="event"
        labels={{
          startDate: t('calendar.composerEditStartDate'),
          endDate: t('calendar.composerEditEndDate'),
          startTime: t('calendar.startTime'),
          endTime: t('calendar.endTime'),
          to: t('calendar.timeRangeTo'),
        }}
        locale={formatLocale()}
        start={s.fields().start}
        end={s.fields().end}
        allDay={false}
        onStartChange={changeStart}
        onEndChange={(end) => s.edit('end', end)}
        startDisabled={s.sending()}
        endDisabled={s.sending()}
        describedBy={assumption() ? hintId : undefined}
        timeFormat={preferences.timeFormat}
      />
      <Show when={assumption()}>
        {(hint) => (
          <p
            id={hintId}
            role="note"
            class="rounded-md bg-accent/8 px-2.5 py-2 text-xs text-ink"
          >
            {hint()}
          </p>
        )}
      </Show>
      <p class="text-xs text-ink-muted" aria-label={t('calendar.timeZone')}>
        {composerTimeZoneLabel(a.eventTimeZone(), deviceZone(), namesPlace())}
      </p>
      <EventTitleInput
        value={s.fields().title}
        onChange={(title) => s.edit('title', title)}
        disabled={s.sending()}
      />
      <MarkdownTextarea
        type="calendar"
        value={s.fields().body}
        editable={() => !s.sending()}
        onChange={(value) => {
          if (value !== s.fields().body) s.edit('body', value);
        }}
        captureEditor={(editor) => {
          a.captureCalendarEditor?.(editor);
          stopSubmitFromDescription();
          stopSubmitFromDescription = submitFromDescription(editor);
        }}
        resolveAppLink={a.resolveAppLink}
        placeholder={t('calendar.addDescription')}
        portalScope="local"
        floatingFormatMenu
        domRef={(element) =>
          element.setAttribute('aria-label', t('calendar.description'))
        }
        class="h-auto min-h-12 [&>[contenteditable]]:min-h-12"
      />
      <div class="flex flex-wrap items-center gap-2">
        <EventComposerCalendarPill
          options={calendars()}
          value={calendars().find(
            (calendar) => calendar.id === a.selectedCalendar(s.fields())?.id
          )}
          onChange={(id) => s.edit('calendarId', id)}
          disabled={s.sending()}
        />
        <EventComposerRecurrencePill
          options={repetition.recurrenceOptions()}
          value={repetition.selectedRecurrenceOption()}
          onChange={(value) => {
            if (value === repetition.recurrenceChoice()) return;
            repetition.changeRecurrenceChoice(value);
            saveRepetition();
          }}
          disabled={s.sending()}
        />
        <EventComposerGuestsPill
          options={options}
          selected={guests()}
          onChange={selection.select}
          disabled={s.sending()}
        />
        <EventComposerLocationPill
          value={s.fields().location}
          onChange={(value) => s.edit('location', value)}
          disabled={s.sending()}
        />
      </div>
      <Show when={repetition.recurrenceChoice() === 'custom'}>
        <div class="rounded-xl bg-control p-3">
          <CustomRecurrence
            value={repetition.customConfig()}
            start={repetition.startForRecurrence()}
            allDay={false}
            disabled={s.sending()}
            onChange={(value) => {
              repetition.setCustomConfig(value);
              saveRepetition();
            }}
          />
        </div>
      </Show>
    </div>
  );
}
