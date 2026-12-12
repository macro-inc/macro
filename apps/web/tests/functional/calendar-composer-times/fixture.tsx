import '../../../src/index.css';
import { createCalendarEventFormController } from '@app/features/calendar/components/composer/create-calendar-event-form-controller';
import { defaultEditorInitialValues } from '@app/features/calendar/components/composer/event-form-model';
import { PhoneComposerMenuRoot } from '@app/features/calendar/components/composer/phone-menu/PhoneComposerMenuRoot';
import { ComposerDateGroup } from '@app/features/calendar/components/composer/rows/ComposerDateGroup';
import { PhoneDateGroup } from '@app/features/calendar/components/composer/rows/PhoneDateGroup';
import { CalendarComposerContext } from '@app/features/calendar/context/calendar-composer-context';
import { createCalendarComposer } from '@app/features/calendar/primitives/create-calendar-composer';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarTaskCardsFixture } from './task-cards';

// The composer around the fields discards itself on an Escape that reaches it.
window.addEventListener('keydown', (event) => {
  if (event.key === 'Escape')
    document.documentElement.dataset.escapeReachedPage = 'true';
});

function CalendarComposerTimesFixture() {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  const params = new URLSearchParams(window.location.search);
  const surface = params.get('surface') === 'phone' ? 'phone' : 'desktop';
  const start = params.get('start') ?? '2026-12-09T23:00';
  const end = params.get('end') ?? '2026-12-10T01:30';

  const controller = createCalendarEventFormController({
    initialValue: {
      ...defaultEditorInitialValues(new Date('2026-12-09T12:00:00')),
      title: 'Typed time check',
      calendarId: 'calendar-1',
      start,
      end,
      allDay: false,
    },
    calendarOptions: () => [
      { id: 'calendar-1', label: 'Primary', color: '#e5533d' },
    ],
    guestOptions: () => [],
  });

  const composer = createCalendarComposer({
    controller,
    pending: false,
    timeFormat: '12-hour',
    onSubmit: () => {},
  });

  const [scrollElement, setScrollElement] = createSignal<HTMLElement>();

  return (
    <CalendarComposerContext.Provider value={composer}>
      <div
        ref={setScrollElement}
        class="portal-scope flex min-h-screen flex-col gap-4 bg-panel p-6 text-ink"
      >
        <Show
          when={surface === 'phone'}
          fallback={
            <div class="w-105">
              <ComposerDateGroup />
            </div>
          }
        >
          <div class="w-full max-w-sm">
            <PhoneComposerMenuRoot scrollElement={scrollElement}>
              <PhoneDateGroup scrollElement={scrollElement} defaultOpen />
            </PhoneComposerMenuRoot>
          </div>
        </Show>

        <div class="flex items-center gap-3 text-xs text-ink-muted">
          <output data-testid="range-start">{composer.state().start}</output>
          <output data-testid="range-end">{composer.state().end}</output>
          <output data-testid="time-zone">{composer.timeZone()}</output>
          <button
            type="button"
            disabled={!composer.canSave()}
            data-testid="create-event"
          >
            Create event
          </button>
        </div>
      </div>
    </CalendarComposerContext.Provider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(
  () => (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <Show
            when={
              new URLSearchParams(location.search).get('mode') === 'task-cards'
            }
            fallback={<CalendarComposerTimesFixture />}
          >
            <CalendarTaskCardsFixture />
          </Show>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  ),
  root
);
