import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  type CalendarOccurrenceQueryRange,
  createCalendarOccurrenceQueryRange,
} from '@queries/calendar/occurrences';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarEmbed } from '../components/CalendarEmbed';
import { ConnectedCalendars } from '../components/connected-calendars';
import { SourceControls } from '../components/SourceControls';
import { useSetCalendarColor } from '../hooks/use-calendar-color';
import { useCalendarOccurrenceData } from '../hooks/use-calendar-occurrence-data';
import { useCalendarSources } from '../hooks/use-calendar-sources';
import { groupCalendarSourcesByAccount } from '../utils/calendar-source-groups';
import { useCalendarPreferences } from '../utils/preferences';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const PARAMS = new URLSearchParams(location.search);
/** `?surface=settings` shows Settings → Calendar's list instead of the sidebar. */
const SETTINGS = PARAMS.get('surface') === 'settings';
/** `?top=<px>` moves the calendar list down, to put a row anywhere in the window. */
const LIST_TOP = `${Number(PARAMS.get('top') ?? 0)}px`;
/** `?view=month` shows the month instead of the week. */
const INITIAL_VIEW =
  PARAMS.get('view') === 'month' ? 'dayGridMonth' : 'timeGridWeek';

/** The week, or month, of 2 January 2030 over the real occurrence query. */
function Grid(props: {
  sources: ReturnType<typeof useCalendarSources>;
  isVisible: (id: string) => boolean;
}) {
  const [range, setRange] = createSignal<CalendarOccurrenceQueryRange>();
  const data = useCalendarOccurrenceData({
    range,
    sourceById: props.sources.sourceById,
    sourcesReady: props.sources.sourcesReady,
    isSourceVisible: (id) => props.isVisible(id),
  });
  return (
    <section class="min-w-0 flex-1">
      <CalendarEmbed
        initialDate={new Date(2030, 0, 2)}
        events={data.visibleEvents()}
        eventsById={data.eventsById()}
        settings={{
          initialView: INITIAL_VIEW,
          showDayHeaders: true,
          showWeekends: true,
          weekStartsOn: 0,
          timeFormat: '12-hour',
        }}
        selection={{ color: '#609fe2' }}
        onDatesSet={(info) =>
          setRange(createCalendarOccurrenceQueryRange(info.start, info.end))
        }
      />
    </section>
  );
}

/**
 * The calendar sidebar's calendar list beside the week of 2 January 2030, over
 * the real calendar list, occurrence and color queries: a color picked in the
 * list reaches the calendar's events on the grid.
 */
function Fixture() {
  const calendarSources = useCalendarSources();
  const setCalendarColor = useSetCalendarColor();
  const [hidden, setHidden] = createSignal<string[]>([]);
  const isVisible = (id: string) => !hidden().includes(id);
  const changeVisibility = (ids: string[], visible: boolean) =>
    setHidden((current) =>
      visible
        ? current.filter((id) => !ids.includes(id))
        : [...current.filter((id) => !ids.includes(id)), ...ids]
    );
  return (
    <main class="flex h-dvh gap-4 bg-page p-4 text-ink">
      <aside class="w-64 shrink-0" style={{ 'padding-top': LIST_TOP }}>
        <SourceControls
          sources={calendarSources.sources()}
          isVisible={isVisible}
          onVisibilityChange={(id, visible) => changeVisibility([id], visible)}
          onGroupVisibilityChange={changeVisibility}
          onColorChange={setCalendarColor}
        />
      </aside>
      <Grid sources={calendarSources} isVisible={isVisible} />
    </main>
  );
}

/**
 * Settings → Calendar's connected calendars over the same calendar list,
 * beside the same week: an account's default color is kept in this browser,
 * as the settings page keeps it.
 */
function SettingsFixture() {
  const calendarSources = useCalendarSources();
  const setCalendarColor = useSetCalendarColor();
  const [preferences, setPreferences] = useCalendarPreferences();
  return (
    <main
      class="flex h-dvh gap-4 overflow-y-auto bg-page p-4 text-ink"
      style={{ 'padding-top': LIST_TOP }}
    >
      <div class="w-[36rem] shrink-0">
        <ConnectedCalendars
          accounts={groupCalendarSourcesByAccount(
            calendarSources.sources()
          ).map((group) => ({
            id: group.key,
            email: group.emailAddress,
            calendars: group.calendars,
            needsPermission: false,
            canManage: false,
          }))}
          loading={false}
          error={false}
          connecting={false}
          canConnect={false}
          onRetry={() => {}}
          onConnect={() => {}}
          onEnable={() => {}}
          onDisconnect={() => {}}
          isVisible={() => true}
          onVisibilityChange={() => {}}
          accountColor={(id) => preferences.accountColors[id]}
          onAccountColor={(id, color) =>
            setPreferences('accountColors', id, color)
          }
          onSourceColor={setCalendarColor}
          countsAsBusy={() => true}
          onCountsAsBusyChange={() => {}}
          busyError={false}
          onBusyRetry={() => {}}
        />
      </div>
      <Grid sources={calendarSources} isVisible={() => true} />
    </main>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        {SETTINGS ? <SettingsFixture /> : <Fixture />}
      </QueryClientProvider>
    ),
    root
  );
