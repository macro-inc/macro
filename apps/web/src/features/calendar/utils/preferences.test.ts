import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CALENDAR_PREFERENCES_KEY } from '../calendar-preferences';
import { createCalendarEventFormController } from '../components/composer/create-calendar-event-form-controller';
import { defaultEditorInitialValues } from '../components/composer/event-form-model';
import { withComposerConferencePreference } from '../core/composer-session';

afterEach(() => {
  localStorage.clear();
  vi.resetModules();
});

describe('composer conference defaults', () => {
  it('applies remembered choices only to generated defaults without changing the supplied range', () => {
    const initialValues = defaultEditorInitialValues(
      new Date('2026-12-04T14:00'),
      true
    );
    const explicit = { initialValues };
    expect(withComposerConferencePreference(explicit, 'none')).toBe(explicit);
    const defaults = { initialValues, useConferencePreference: true };
    const preferred = withComposerConferencePreference(defaults, 'none');
    expect(preferred.initialValues).toEqual({
      ...initialValues,
      conference: 'none',
    });
    expect(defaults.initialValues.conference).toBe('macro');
    expect(withComposerConferencePreference(defaults, undefined)).toBe(
      defaults
    );
  });
});

describe('late calendar conference capabilities', () => {
  it('reconciles only generated defaults and preserves unrelated edits and later explicit choices', () => {
    createRoot((dispose) => {
      const initialValue = {
        ...defaultEditorInitialValues(new Date('2026-12-04T14:00'), true),
        conference: 'google_meet' as const,
      };
      const controller = createCalendarEventFormController({
        initialValue,
        conferenceIsDefault: true,
        calendarOptions: () => [],
        guestOptions: () => [],
      });
      controller.setField('title', 'Planning');
      controller.seedConferenceDefault('google_meet', 'microsoft_teams');
      expect(controller.state().conference).toBe('macro');
      expect(controller.initialValue().conference).toBe('macro');
      expect(controller.state().title).toBe('Planning');
      expect(controller.isDirty()).toBe(true);
      controller.setField('title', '');
      expect(controller.isDirty()).toBe(false);
      controller.setField('conference', 'none');
      controller.seedConferenceDefault('google_meet', 'google_meet');
      expect(controller.state().conference).toBe('none');
      dispose();
    });
  });

  it.each([
    [true, true],
    [true, false],
    [false, true],
    [false, false],
  ])(
    'keeps the selected calendar conference (initial=%s, late=%s)',
    (resolved, late) => {
      createRoot((dispose) => {
        const [capabilitiesReady, setCapabilitiesReady] = createSignal(!late);
        const controller = createCalendarEventFormController({
          initialValue: {
            ...defaultEditorInitialValues(new Date('2026-12-04T14:00'), true),
            calendarId: 'google',
            conference: 'google_meet',
          },
          conferenceIsDefault: true,
          calendarOptions: () => [
            { id: 'google', label: 'Google', color: '#000000' },
            {
              id: 'teams',
              label: 'Teams',
              color: '#000000',
              capabilities: capabilitiesReady()
                ? {
                    conferenceProvider: 'microsoft_teams',
                    autoDecline: true,
                    customRecurrence: true,
                    emailReminders: true,
                    guestPolicy: true,
                    removeConference: true,
                    resetRsvp: true,
                  }
                : undefined,
            },
          ],
          guestOptions: () => [],
        });
        if (resolved)
          controller.seedConferenceDefault('google_meet', 'google_meet');
        controller.setField('calendarId', 'teams');
        expect(controller.state().conference).toBe(
          late ? 'google_meet' : 'microsoft_teams'
        );
        setCapabilitiesReady(true);
        controller.seedConferenceDefault('google_meet', 'microsoft_teams');
        expect(controller.state().conference).toBe('microsoft_teams');
        expect(controller.initialValue().conference).toBe('google_meet');
        dispose();
      });
    }
  );

  it('does not normalize explicit drafts or existing events', () => {
    createRoot((dispose) => {
      const initialValue = {
        ...defaultEditorInitialValues(new Date('2026-12-04T14:00'), true),
        conference: 'google_meet' as const,
      };
      const explicit = createCalendarEventFormController({
        initialValue,
        calendarOptions: () => [],
        guestOptions: () => [],
      });
      explicit.seedConferenceDefault('google_meet', 'microsoft_teams');
      expect(explicit.state().conference).toBe('google_meet');
      const edit = createCalendarEventFormController({
        initialValue,
        isEdit: true,
        conferenceIsDefault: true,
        calendarOptions: () => [],
        guestOptions: () => [],
      });
      edit.seedConferenceDefault('google_meet', 'microsoft_teams');
      expect(edit.state().conference).toBe('google_meet');
      dispose();
    });
  });
});
describe('calendar preferences', () => {
  it('restores the saved Agenda preference', async () => {
    localStorage.setItem(
      CALENDAR_PREFERENCES_KEY,
      JSON.stringify({ periodView: 'agenda' })
    );
    const { getPreferredCalendarPeriodView } = await import(
      '../calendar-preferences'
    );
    expect(getPreferredCalendarPeriodView()).toBe('agenda');
  });
  it('keeps a saved team out-of-office hide across reloads', async () => {
    localStorage.setItem(
      CALENDAR_PREFERENCES_KEY,
      JSON.stringify({ hiddenSourceIds: ['team-ooo', 'holidays'] })
    );
    const { useCalendarPreferences } = await import('./preferences');

    const hidden = createRoot((dispose) => {
      const [preferences] = useCalendarPreferences();
      const ids = [...preferences.hiddenSourceIds];
      dispose();
      return ids;
    });

    expect(hidden).toEqual(['team-ooo', 'holidays']);
  });

  it('shows the next meeting badge for saved preferences without the setting', async () => {
    localStorage.setItem(
      CALENDAR_PREFERENCES_KEY,
      JSON.stringify({ hiddenSourceIds: [] })
    );
    const { useCalendarPreferences } = await import('./preferences');

    const show = createRoot((dispose) => {
      const [preferences] = useCalendarPreferences();
      const value = preferences.showNextMeetingBadge;
      dispose();
      return value;
    });

    expect(show).toBe(true);
  });

  it('keeps the next meeting badge off across reloads', async () => {
    localStorage.setItem(
      CALENDAR_PREFERENCES_KEY,
      JSON.stringify({ showNextMeetingBadge: false })
    );
    const { useCalendarPreferences } = await import('./preferences');

    const show = createRoot((dispose) => {
      const [preferences] = useCalendarPreferences();
      const value = preferences.showNextMeetingBadge;
      dispose();
      return value;
    });

    expect(show).toBe(false);
  });
  it('keeps call choices isolated between people and preserves the last reusable choice', async () => {
    const { useCalendarConferencePreference } = await import('./preferences');
    createRoot((dispose) => {
      const [userId, setUserId] = createSignal<string | undefined>('user-one');
      const preference = useCalendarConferencePreference(userId);
      expect(preference.value()).toBeUndefined();
      preference.remember('none');
      setUserId('user-two');
      expect(preference.value()).toBeUndefined();
      preference.remember('google_meet');
      preference.remember('existing');
      expect(preference.value()).toBe('google_meet');
      setUserId(undefined);
      preference.remember('macro');
      expect(preference.value()).toBeUndefined();
      setUserId('user-one');
      expect(preference.value()).toBe('none');
      dispose();
    });

    vi.resetModules();
    const restored = await import('./preferences');
    createRoot((dispose) => {
      expect(
        restored.useCalendarConferencePreference(() => 'user-one').value()
      ).toBe('none');
      expect(
        restored.useCalendarConferencePreference(() => 'user-two').value()
      ).toBe('google_meet');
      dispose();
    });
  });

  it('ignores unknown stored call types without rewriting other calendar preferences', async () => {
    localStorage.setItem(
      CALENDAR_PREFERENCES_KEY,
      JSON.stringify({
        periodView: 'agenda',
        conferenceChoices: { 'user-one': 'unsupported' },
      })
    );
    const { useCalendarConferencePreference, useCalendarPreferences } =
      await import('./preferences');
    createRoot((dispose) => {
      expect(
        useCalendarConferencePreference(() => 'user-one').value()
      ).toBeUndefined();
      expect(useCalendarPreferences()[0].periodView).toBe('agenda');
      dispose();
    });
  });
});
