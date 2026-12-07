import '@fontsource-variable/inter';
import '../../../index.css';
import { EventComposerSplit } from '@app/features/block-calendar/components/EventComposerSplit';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import type { ComponentMeta } from '@components/app/split-layout/componentRegistry';
import { PopoverSplitRenderer } from '@components/app/split-layout/components/PopoverSplitRenderer';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { initializeLexical } from '@core/component/LexicalMarkdown/init';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { lazy } from '@core/util/lazy';
import { authKeys } from '@queries/auth/keys';
import {
  createCalendarOccurrenceQueryRange,
  useCalendarOccurrencesQuery,
} from '@queries/calendar/occurrences';
import { handleRefreshCalendar } from '@queries/calendar/sync';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { queryReadyGate } from '@queries/gate';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import { render } from 'solid-js/web';
import { CalendarEmbed } from '../components/CalendarEmbed';
import {
  calendarSelectionToEditorInitialValues,
  type EventEditorInitialValues,
} from '../components/composer/event-form-model';
import { useCalendarSources } from '../hooks/use-calendar-sources';
import { type CalendarEvent, mapCalendarOccurrence } from '../types';
import { consumeSuppressedCalendarDateSelection } from '../utils/open-event-outside-press';
import type { PlanTaskSlot } from '../views/composer/ComposerTaskTab';
import { VIEWER_ID } from './stubs/user-context';

type PlannedTask = { taskId: string; start: string; end: string };

declare global {
  interface Window {
    calendarFixture: {
      /** Hands the app a `refresh_calendar` frame, as its socket does. */
      refreshCalendar: (payload: unknown) => void;
    };
    composerFixture: {
      /** Lets the popover's composer chunk arrive (`?popover`). */
      loadComposer: () => void;
    };
    /** What a new event's Task tab planned. */
    plannedTasks?: PlannedTask[];
  }
}
window.calendarFixture = { refreshCalendar: handleRefreshCalendar };
let loadComposer = () => {};
const composerChunk = new Promise<void>((resolve) => (loadComposer = resolve));
window.composerFixture = { loadComposer: () => loadComposer() };
initializeLexical();
document.documentElement.dataset.touchDevice = String(isTouchDevice());
// Account-scoped reads (the viewer's inboxes) check the signed-in identity.
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  authenticated: true,
});

// The week the tests' events are in, read as the calendar reads a viewport.
const WEEK = createCalendarOccurrenceQueryRange(
  new Date(2030, 0, 1),
  new Date(2030, 0, 8)
);

// `?grid` puts that week beside the composer as a selectable grid: a
// selection the dismissing press armed is dropped, and any other replaces the
// open draft with a new event there, as a selection on the calendar page does.
const params = new URLSearchParams(location.search);
const showGrid = params.has('grid');
// `?popover` opens a new event in the app's popover split, as `b` on an email
// thread does, with the composer's chunk arriving after the dialog opened.
const showPopover = params.has('popover');

// `?plan` gives a new event's popover its Task tab, recording what it plans;
// `?plan=refuse` refuses every plan, as the server does without edit access,
// `?plan=too-long` refuses every slot before it is sent, and `?plan=hold`
// never answers.
const planMode = params.get('plan');
const planTask: PlanTaskSlot | undefined =
  planMode === null
    ? undefined
    : {
        plan: (taskId, slot) => {
          if (planMode === 'hold') return new Promise(() => {});
          if (planMode === 'refuse')
            return Promise.resolve(
              'You need edit access to plan time on this task'
            );
          window.plannedTasks = [
            ...(window.plannedTasks ?? []),
            {
              taskId,
              start: slot.start.toISOString(),
              end: slot.end.toISOString(),
            },
          ];
          return Promise.resolve(undefined);
        },
        refusal: () =>
          planMode === 'too-long' ? 'A session is at most 24 hours' : undefined,
      };

type Draft = {
  event?: CalendarEvent;
  initialValues?: EventEditorInitialValues;
};

/**
 * One week's events as a list; an event opens in the real composer split,
 * which saves through the real editor and mutations.
 */
function Fixture() {
  const userId = useUserId();
  const { sourceById } = useCalendarSources();
  const occurrences = useCalendarOccurrencesQuery(() => ({
    userId: userId(),
    range: WEEK,
  }));
  const events = () =>
    queryReadyGate(occurrences)
      ? occurrences.data.items.map((item) =>
          mapCalendarOccurrence(item, { sourceById: sourceById() })
        )
      : [];
  const [editing, setEditing] = createSignal<Draft>();
  const [created, setCreated] = createSignal<string[]>([]);
  const [saved, setSaved] = createSignal(0);
  const [dirty, setDirty] = createSignal(false);
  // The split's panel, reduced to what a composer asks of it: closing, and
  // on touch the sheet's pinned chrome.
  const [drawerHeader, setDrawerHeader] = createSignal<HTMLElement>();
  const panel = {
    handle: { close: () => setEditing(undefined), setDisplayName: () => {} },
    panelRef: () => null,
    drawerHeader: isTouchDevice() ? drawerHeader : undefined,
  } as unknown as SplitPanelContextType;

  return (
    <main class="flex h-dvh flex-col gap-4 overflow-y-auto bg-page p-4 text-ink sm:flex-row">
      <section aria-label="Events" class="flex shrink-0 flex-col gap-2 sm:w-56">
        <For each={events()}>
          {(event) => (
            <Button
              variant="secondary"
              size="md"
              fullWidth
              onClick={() => setEditing({ event })}
            >
              {event.title}
            </Button>
          )}
        </For>
        <Show when={saved() > 0}>
          <p role="status" aria-label="Saves" class="text-sm text-ink-muted">
            Saved {saved()}
          </p>
        </Show>
        <Show when={dirty()}>
          <p role="status" aria-label="Draft" class="text-sm text-ink-muted">
            Unsaved
          </p>
        </Show>
      </section>
      <Show when={editing()} keyed>
        {(draft) => (
          <section
            aria-label="Event composer"
            class="portal-scope relative flex w-120 max-w-full flex-col self-start rounded-xl bg-surface"
          >
            <div ref={setDrawerHeader} />
            <SplitPanelContext.Provider value={panel}>
              <EventComposerSplit
                event={draft.event}
                initialValues={draft.initialValues}
                planTask={planTask}
                onDirtyChange={setDirty}
                onSaveSuccess={() => setSaved((count) => count + 1)}
              />
            </SplitPanelContext.Provider>
          </section>
        )}
      </Show>
      <Show when={showGrid}>
        <section
          aria-label="Week"
          class="calendar-view flex min-h-0 min-w-0 flex-1 flex-col gap-2"
        >
          <ul aria-label="New events" class="flex gap-2 text-sm">
            <For each={created()}>{(start) => <li>{start}</li>}</For>
          </ul>
          <div class="min-h-0 flex-1">
            <CalendarEmbed
              initialDate={new Date(2030, 0, 2)}
              events={[]}
              eventsById={new Map()}
              settings={{
                initialView: 'timeGridWeek',
                showDayHeaders: true,
                showWeekends: true,
                weekStartsOn: 0,
                timeFormat: '12-hour',
              }}
              selection={{
                color: '#609fe2',
                onDateSelect: (selection) => {
                  selection.view.calendar.unselect();
                  if (consumeSuppressedCalendarDateSelection()) return;
                  setCreated((list) => [...list, selection.startStr]);
                  setEditing({
                    initialValues:
                      calendarSelectionToEditorInitialValues(selection),
                  });
                },
              }}
            />
          </div>
        </section>
      </Show>
    </main>
  );
}

const LateEventComposerSplit = lazy(async () => {
  await composerChunk;
  return { default: EventComposerSplit };
});

/** A new event in the real popover split renderer. */
function PopoverFixture() {
  const [open, setOpen] = createSignal(true);
  const [meta, setMeta] = createStore<ComponentMeta>({});
  const content = { type: 'component' as const, id: 'event-composer' };
  const popover = () => ({
    id: 'popover-1',
    content,
    mount: {
      kind: 'component' as const,
      name: 'event-composer',
      element: () => <LateEventComposerSplit />,
      meta,
      updateMeta: (data: Omit<ComponentMeta, 'kind'>) => setMeta(data),
    },
    isOpen: open(),
    options: { content },
  });
  return (
    <main class="h-dvh bg-page p-4 text-ink">
      <PopoverSplitRenderer
        popovers={() => new Map([['popover-1', popover()]])}
        onClosePopover={() => setOpen(false)}
      />
    </main>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <AnalyticsContextProvider>
        <QueryClientProvider client={queryClient}>
          {/* The guest picker reads the app's channel directory. */}
          <ChannelDirectoryProvider
            directory={staticChannelDirectory(() => [])}
          >
            {showPopover ? <PopoverFixture /> : <Fixture />}
          </ChannelDirectoryProvider>
        </QueryClientProvider>
      </AnalyticsContextProvider>
    ),
    root
  );
