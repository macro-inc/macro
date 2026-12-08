import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CALENDAR_PREFERENCES_KEY } from '../calendar-preferences';
import { createCalendarEventFormController } from '../components/composer/create-calendar-event-form-controller';
import { defaultEditorInitialValues } from '../components/composer/event-form-model';
import { conferenceForAccount } from '../core/call-preference';

afterEach(() => {
  localStorage.clear();
  vi.resetModules();
});

describe('account call choices', () => {
  it('distinguishes first use from an explicit no-link selection', () => {
    const setup = createRoot((dispose) => ({
      dispose,
      controller: createCalendarEventFormController({
        initialValue: defaultEditorInitialValues(),
        conferenceIsDefault: true,
        calendarOptions: () => [],
        guestOptions: () => [],
      }),
    }));
    expect(setup.controller.state().conference).toBe('none');
    expect(setup.controller.conferenceHasChoice()).toBe(false);
    setup.controller.setField('conference', 'none');
    expect(setup.controller.conferenceHasChoice()).toBe(true);
    setup.dispose();
  });
  it('starts with no call and maps provider choices across accounts', () => {
    expect(
      defaultEditorInitialValues(new Date('2026-12-04T14:00'), true).conference
    ).toBe('none');
    expect(
      conferenceForAccount({
        current: 'google_meet',
        available: ['macro', 'microsoft_teams'],
        remembered: 'none',
        initial: false,
      })
    ).toBe('microsoft_teams');
    expect(
      conferenceForAccount({
        current: 'macro',
        available: ['macro', 'microsoft_teams'],
        remembered: 'none',
        initial: false,
      })
    ).toBe('macro');
    expect(
      conferenceForAccount({
        current: 'macro',
        available: ['microsoft_teams'],
        remembered: 'microsoft_teams',
        initial: false,
      })
    ).toBe('microsoft_teams');
    expect(
      conferenceForAccount({
        current: 'macro',
        available: [],
        remembered: 'google_meet',
        initial: false,
      })
    ).toBe('none');
    expect(
      conferenceForAccount({
        current: 'none',
        available: ['macro', 'google_meet'],
        remembered: 'google_meet',
        initial: false,
      })
    ).toBe('none');
  });

  it('reconciles a late account switch without overriding a subsequent explicit choice', () => {
    const setup = createRoot((dispose) => {
      const [ready, setReady] = createSignal(false);
      const controller = createCalendarEventFormController({
        initialValue: {
          ...defaultEditorInitialValues(),
          title: 'Planning',
          calendarId: 'google',
          conference: 'google_meet',
        },
        calendarOptions: () => [
          {
            id: 'google',
            accountId: 'google-account',
            label: 'Google',
            color: '#000',
          },
          {
            id: 'outlook',
            accountId: 'outlook-account',
            label: 'Outlook',
            color: '#000',
            capabilities: ready()
              ? {
                  conferenceProvider: 'microsoft_teams',
                  autoDecline: false,
                  customRecurrence: true,
                  emailReminders: false,
                  guestPolicy: false,
                  removeConference: false,
                  resetRsvp: false,
                }
              : undefined,
          },
        ],
        guestOptions: () => [],
      });
      return { controller, setReady, dispose };
    });
    setup.controller.setField('calendarId', 'outlook');
    expect(setup.controller.canSave()).toBe(false);
    setup.setReady(true);
    expect(setup.controller.canSave()).toBe(true);
    expect(setup.controller.state().conference).toBe('microsoft_teams');
    setup.controller.setField('conference', 'none');
    setup.setReady(false);
    setup.setReady(true);
    expect(setup.controller.state().conference).toBe('none');
    setup.dispose();
  });
  it('seeds an untouched draft from its account and records even an unchanged no-link choice', () => {
    const remembered = new Map([['work-account', 'google_meet' as const]]);
    const changes: Array<[string | undefined, string]> = [];
    const controller = createRoot((dispose) => {
      const controller = createCalendarEventFormController({
        initialValue: { ...defaultEditorInitialValues(), calendarId: 'work' },
        conferenceIsDefault: true,
        calendarOptions: () => [
          {
            id: 'work',
            accountId: 'work-account',
            label: 'Work',
            color: '#000',
            capabilities: {
              conferenceProvider: 'google_meet',
              autoDecline: true,
              customRecurrence: true,
              emailReminders: true,
              guestPolicy: true,
              removeConference: true,
              resetRsvp: true,
            },
          },
        ],
        guestOptions: () => [],
        conferencePreference: {
          value: (account) => (account ? remembered.get(account) : undefined),
          remember: (account, choice) => changes.push([account, choice]),
        },
      });
      return { controller, dispose };
    });
    expect(controller.controller.state().conference).toBe('google_meet');
    expect(controller.controller.isDirty()).toBe(false);
    controller.controller.setField('conference', 'none');
    controller.controller.setField('conference', 'none');
    expect(changes).toEqual([
      ['work-account', 'none'],
      ['work-account', 'none'],
    ]);
    controller.dispose();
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
  it('isolates remembered choices by person and connected account across reloads', async () => {
    const { useCalendarConferencePreference } = await import('./preferences');
    createRoot((dispose) => {
      const [userId, setUserId] = createSignal<string | undefined>('user-one');
      const preference = useCalendarConferencePreference(userId);
      expect(preference.value('account-one')).toBeUndefined();
      preference.remember('account-one', 'none');
      preference.remember('account-two', 'google_meet');
      expect(preference.value('account-one')).toBe('none');
      expect(preference.value('account-two')).toBe('google_meet');
      setUserId('user-two');
      expect(preference.value('account-one')).toBeUndefined();
      preference.remember('account-one', 'macro');
      setUserId(undefined);
      preference.remember('account-one', 'none');
      expect(preference.value('account-one')).toBeUndefined();
      dispose();
    });
    vi.resetModules();
    const restored = await import('./preferences');
    createRoot((dispose) => {
      const first = restored.useCalendarConferencePreference(() => 'user-one');
      expect(first.value('account-one')).toBe('none');
      expect(first.value('account-two')).toBe('google_meet');
      expect(
        restored
          .useCalendarConferencePreference(() => 'user-two')
          .value('account-one')
      ).toBe('macro');
      dispose();
    });
  });

  it('ignores unknown stored call types without rewriting other calendar preferences', async () => {
    localStorage.setItem(
      CALENDAR_PREFERENCES_KEY,
      JSON.stringify({
        periodView: 'agenda',
        conferenceChoicesByAccount: {
          'user-one': { 'account-one': 'unsupported' },
        },
      })
    );
    const { useCalendarConferencePreference, useCalendarPreferences } =
      await import('./preferences');
    createRoot((dispose) => {
      expect(
        useCalendarConferencePreference(() => 'user-one').value('account-one')
      ).toBeUndefined();
      expect(useCalendarPreferences()[0].periodView).toBe('agenda');
      dispose();
    });
  });
});
