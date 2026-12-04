import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { themeCssVars } from '../../theme/utils/themeCssVars';
import { BookingPageFallback } from '../components/booking-page-fallback';
import { BookingLanguageProvider } from '../context/booking-language';
import { createBookingLanguage } from '../primitives/booking-language';
import { BookingReceiptView } from '../views/booking-receipt-view';
import { FixtureCalendars } from './calendars';
import '@fontsource-variable/inter';
import '@fontsource-variable/roboto-mono';
import '@fontsource-variable/playfair-display';
import '../../../index.css';
import { ViewShell } from '@app/components/view-shell';
import { interfaceLanguageReady } from '@app/lib/i18n';
import type { SettingsTab } from '@core/constant/SettingsState';
import { SETTINGS_TAB_GROUPS } from '@core/constant/settingsTabsConfig';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  createMemo,
  createSignal,
  onCleanup,
  onMount,
  type ParentProps,
  Show,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { render } from 'solid-js/web';
import { SettingsSearchTarget } from '../../settings/components/settings-search-target';
import { SettingsSidebar } from '../../settings/components/settings-sidebar';
import {
  type SettingsSearchResult,
  searchSettings,
} from '../../settings/core/settings-search';
import { SettingsPage } from '../../settings/primitives';
import type { BookingLinksState } from '../booking-links-search';
import {
  type SchedulingCapabilities,
  SchedulingProvider,
} from '../context/scheduling-context';
import { bookingLinkAgentSeed } from '../core/booking-agent';
import type { ChangeStatus } from '../core/booking-change';
import {
  BookingRejectedError,
  type LinkFailure,
  RescheduleRefusedError,
  TimeTakenError,
} from '../core/booking-error';
import {
  type Booking,
  type BookingReceipt,
  newEventType,
  newSchedule,
  type PublicProfile,
  type SchedulingProfile,
  schedulingProfileForSave,
} from '../core/types';
import { BookingWorkspaceView } from '../views/booking-workspace-view';
import { PublicBookingView } from '../views/public-booking-view';

/** `?calendar=none`: a new account that has connected no calendar yet. */
const NO_CALENDAR =
  new URLSearchParams(location.search).get('calendar') === 'none';

function Fixture() {
  const [settingsTab, setSettingsTab] = createSignal<SettingsTab>('Calendar');
  const [settingsSearch, setSettingsSearch] = createSignal('');
  const [selectedResult, setSelectedResult] =
    createSignal<SettingsSearchResult>();
  const settingsGroups = SETTINGS_TAB_GROUPS.map((group) => ({
    ...group,
    items: group.items.filter((item) => item.tab === 'Calendar'),
  })).filter((group) => group.items.length > 0);
  const settingsResults = createMemo(() =>
    searchSettings(settingsGroups, settingsSearch())
  );
  const [lostAnswers, setLostAnswers] = createSignal(0);
  const [timesFailures, setTimesFailures] = createSignal(0);
  const [answerProcessing, setAnswerProcessing] = createSignal(false);
  const [refuseBookings, setRefuseBookings] = createSignal(false);
  // Someone else takes the next time sent; it is gone from the times after.
  const [takeNext, setTakeNext] = createSignal(false);
  const [taken, setTaken] = createSignal<string[]>([]);
  const takeIfAsked = (startsAt: string) => {
    if (!takeNext()) return;
    setTakeNext(false);
    setTaken([...taken(), startsAt]);
    throw new TimeTakenError();
  };
  const [receiptUnavailable, setReceiptUnavailable] = createSignal(false);
  const [receiptLinkInvalid, setReceiptLinkInvalid] = createSignal(false);
  const receiptFailure = (): LinkFailure | undefined => {
    if (receiptLinkInvalid()) return 'invalid-link';
    if (receiptUnavailable()) return 'unreachable';
    return undefined;
  };
  const [pageUnavailable, setPageUnavailable] = createSignal(false);
  const [pageLinkInvalid, setPageLinkInvalid] = createSignal(false);
  const pageFailure = (): LinkFailure | undefined => {
    if (pageLinkInvalid()) return 'invalid-link';
    if (pageUnavailable()) return 'unreachable';
    return undefined;
  };
  const [loseCancelAnswer, setLoseCancelAnswer] = createSignal(false);
  const [refuseChanges, setRefuseChanges] = createSignal(false);
  const [change, setChange] = createSignal<ChangeStatus>();
  const receipts = new Map<string, BookingReceipt>();
  const [narrow, setNarrow] = createSignal(false);
  const [dark, setDark] = createSignal(false);
  const applyTheme = (isDark: boolean) => {
    setDark(isDark);
    const base = isDark ? macroDarkTheme : macroLightTheme;
    const vars = themeCssVars({
      ...base,
      colorTokens: {
        ...base.colorTokens,
        'surface-0': isDark ? '#111111' : '#fafafa',
        'surface-1': isDark ? '#202020' : '#f7f7f8',
        'surface-2': isDark ? '#202020' : '#ffffff',
        'surface-3': isDark ? '#292929' : '#ffffff',
        'surface-4': isDark ? '#333333' : '#ffffff',
        panel: isDark ? '#181818' : '#ffffff',
        accent: isDark ? '#eeeeee' : '#171717',
        edge: isDark ? '#3a3a3a' : '#dedede',
        'edge-muted': isDark ? '#2e2e2e' : '#e5e5e5',
      },
    });
    for (const [key, value] of Object.entries(vars))
      document.documentElement.style.setProperty(key, value);
    // Match the contrast token to the fixture's neutral accent.
    document.documentElement.style.setProperty(
      '--color-accent-contrast',
      isDark ? '#171717' : '#ffffff'
    );
    document.documentElement.style.colorScheme = isDark ? 'dark' : 'light';
    document.documentElement.dataset.themeLight = String(!isDark);
  };
  onMount(() => applyTheme(false));
  const [screen, setScreen] = createSignal<
    'workspace' | 'settings' | 'public' | 'receipt'
  >('workspace');
  const [workspaceSearch, setWorkspaceSearch] = createStore<BookingLinksState>({
    tab: 'links',
    owner: 'me',
  });
  const [slug, setSlug] = createSignal<string>();
  const schedule = newSchedule('America/New_York');
  const event = {
    ...newEventType(schedule.id, ['macro|alex@example.com'], false),
    title: '30 minute meeting',
    slug: '30-minute-meeting',
    enabled: true,
    description:
      'A little time to connect, share ideas, and talk through what’s next.',
  };
  const [profileStore, setProfiles] = createStore<
    Record<string, SchedulingProfile>
  >({
    me: NO_CALENDAR
      ? {
          id: '00000000-0000-4000-8000-000000000001',
          name: 'Alex Morgan',
          description: '',
          schedules: [],
          eventTypes: [],
          revision: 0,
        }
      : {
          id: '00000000-0000-4000-8000-000000000001',
          name: 'Alex Morgan',
          description: 'Find a time that works for you.',
          schedules: [schedule],
          defaultScheduleId: schedule.id,
          eventTypes: [event],
          revision: 1,
        },
    team: {
      id: '00000000-0000-4000-8000-000000000002',
      name: 'Design team',
      description: 'Meet the team.',
      schedules: [schedule],
      defaultScheduleId: schedule.id,
      eventTypes: [
        {
          ...event,
          id: crypto.randomUUID(),
          title: 'Team introduction',
          slug: 'team-introduction',
          mode: 'collective',
          hosts: ['macro|alex@example.com', 'macro|sam@example.com'],
        },
      ],
      revision: 1,
    },
    operations: {
      id: '00000000-0000-4000-8000-000000000003',
      name: 'Operations team',
      description: 'Meet the operations team.',
      schedules: [schedule],
      defaultScheduleId: schedule.id,
      eventTypes: [
        {
          ...event,
          id: crypto.randomUUID(),
          title: 'Operations introduction',
          slug: 'operations-introduction',
          mode: 'collective',
          hosts: ['macro|alex@example.com', 'macro|sam@example.com'],
        },
      ],
      revision: 1,
    },
  });
  // Match the reactive store data returned by Solid Query in the real app.
  const profiles = () => profileStore;
  const [active, setActive] = createSignal('me');
  type PreviewBooking = Booking & { profileId: string };
  const sampleBookings = Object.values(profiles()).flatMap((profile, owner) =>
    Array.from(
      { length: profile.eventTypes.length ? 34 : 0 },
      (_, i): PreviewBooking => {
        const date = new Date();
        date.setUTCHours(14 + (i % 5), 0, 0, 0);
        date.setUTCDate(date.getUTCDate() - 12 + Math.floor(i / 2));
        const cancelled = i % 9 === 0;
        return {
          id: `sample-${owner}-${i}`,
          profileId: profile.id,
          eventTypeId: profile.eventTypes[0].id,
          title: profile.eventTypes[0].title,
          name: ['Jordan Lee', 'Taylor Chen', 'Casey Williams', 'Morgan Patel'][
            i % 4
          ],
          email: `guest${i}@example.com`,
          startsAt: date.toISOString(),
          endsAt: new Date(date.getTime() + 1800000).toISOString(),
          timeZone: 'America/New_York',
          hosts: profile.eventTypes[0].hosts,
          status: cancelled
            ? 'cancelled'
            : i > 28 && i % 2 === 0
              ? 'pending'
              : 'confirmed',
          location: 'Google Meet',
          answers: {},
          rescheduleCount: i % 7 === 0 ? 1 : 0,
          rescheduledAt:
            i % 7 === 0
              ? new Date(date.getTime() - 86400000).toISOString()
              : null,
          attendance:
            date < new Date() && !cancelled
              ? i % 11 === 0
                ? 'guestNoShow'
                : i % 13 === 0
                  ? 'hostNoShow'
                  : 'attended'
              : 'unknown',
        };
      }
    )
  );
  const [bookings, setBookings] =
    createSignal<PreviewBooking[]>(sampleBookings);
  const [notice, setNotice] = createSignal('');
  let focusSearch: (() => boolean) | undefined;
  const [receipt, setReceipt] = createSignal<BookingReceipt>();
  const updateReceipt = (booking: Booking) => {
    setBookings(
      bookings().map((b) => (b.id === booking.id ? { ...b, ...booking } : b))
    );
    setReceipt((r) => (r ? { ...r, booking } : r));
  };
  const sampleSlots = (date: string) =>
    [14, 15, 16]
      .map((hour) => ({
        startsAt: `${date}T${hour}:00:00Z`,
        endsAt: `${date}T${hour}:30:00Z`,
      }))
      .filter((slot) => !taken().includes(slot.startsAt));
  const current = () => profiles()[active()];
  const publicProfile = (): PublicProfile => ({
    ...current(),
    eventTypes: current().eventTypes.filter((e) => e.enabled),
  });
  onMount(() => {
    const followPreview = () => {
      const parts = location.hash.slice(1).split('/');
      // `#receipt`: an upcoming booking's receipt, opened from its private link.
      if (parts[0] === 'receipt') {
        const booking = bookings().find(
          (b) => b.status === 'confirmed' && new Date(b.startsAt) > new Date()
        );
        if (!booking) return;
        setReceipt({
          booking,
          token: 'sample',
          scheduleTimeZone: 'America/New_York',
        });
        setScreen('receipt');
        return;
      }
      if (parts[0] !== 'preview') return;
      const entry = Object.entries(profiles()).find(
        ([, p]) => p.id === parts[1]
      );
      if (!entry) return;
      setActive(entry[0]);
      setSlug(parts[2] || undefined);
      setScreen('public');
    };
    followPreview();
    window.addEventListener('hashchange', followPreview);
    onCleanup(() => window.removeEventListener('hashchange', followPreview));
  });
  const [readOnlyTeam, setReadOnlyTeam] = createSignal(false);
  const capabilities: SchedulingCapabilities = {
    userId: () => 'macro|alex@example.com',
    canTakeBookings: () => !NO_CALENDAR,
    connectCalendar: () =>
      setNotice('Connect calendar selected (preview only)'),
    bookingAccounts: () => [
      {
        emailLinkId: 'fixture-personal-inbox',
        emailAddress: 'alex@example.com',
        primary: true,
        needsReconnect: false,
        videoMeetings: true,
      },
      {
        emailLinkId: 'fixture-work-inbox',
        emailAddress: 'alex@work.example',
        primary: false,
        needsReconnect: false,
        videoMeetings: true,
      },
    ],
    scopes: () => [
      { id: 'me', name: 'Personal', canEdit: true, canManageBookings: true },
      {
        id: 'team',
        teamId: 'team',
        name: 'Design team',
        canEdit: !readOnlyTeam(),
        canManageBookings: !readOnlyTeam(),
      },
      {
        id: 'operations',
        teamId: 'operations',
        name: 'Operations team',
        canEdit: true,
        canManageBookings: true,
      },
    ],
    members: () => [
      {
        id: 'macro|alex@example.com',
        name: 'Alex Morgan',
        email: 'alex@example.com',
      },
      {
        id: 'macro|sam@example.com',
        name: 'Sam Rivera',
        email: 'sam@example.com',
      },
    ],
    link: (p, s) => `#preview/${p.id}/${s ?? ''}`,
    copyLink: async () => {
      setNotice('Booking link copied (isolated preview)');
    },
    manageBooking: async (id) => {
      const booking = bookings().find((b) => b.id === id);
      if (booking) {
        setReceipt({
          booking,
          token: 'sample',
          scheduleTimeZone: 'America/New_York',
        });
        setScreen('receipt');
      }
    },
    openTeamSettings: () => setNotice('Macro team settings shortcut selected'),
    createBookingLinkWithAgent: async (scope) => {
      setNotice(`Agent draft (not sent): ${bookingLinkAgentSeed(scope).input}`);
    },
    createSource: (scope, range) => {
      return {
        profile: () => profiles()[scope().id],
        bookings: () =>
          bookings().filter(
            (b) =>
              b.profileId === profiles()[scope().id].id &&
              b.startsAt >= range().from &&
              b.startsAt < range().to
          ),
        loadInsights: async (from, to) =>
          bookings().filter(
            (b) =>
              b.profileId === profiles()[scope().id].id &&
              b.startsAt >= from &&
              b.startsAt < to
          ),
        setAttendance: async (id, attendance) => {
          const booking = bookings().find((b) => b.id === id);
          if (
            !booking ||
            (!scope().canManageBookings &&
              !booking.hosts.includes('macro|alex@example.com'))
          )
            throw new Error('Forbidden');
          if (
            booking.status !== 'confirmed' ||
            new Date(booking.endsAt) > new Date()
          )
            throw new Error('Attendance is available after the meeting ends.');
          setBookings(
            bookings().map((b) => (b.id === id ? { ...b, attendance } : b))
          );
        },
        loading: () => false,
        error: () => undefined,
        saving: () => false,
        reload: () => {},
        save: async (p) => {
          if (!scope().canEdit) throw new Error('Forbidden');
          setProfiles({
            ...profiles(),
            [scope().id]: {
              ...schedulingProfileForSave(p),
              revision: p.revision + 1,
            },
          });
          setActive(scope().id);
        },
        approve: async (id) => {
          setBookings(
            bookings().map((b) =>
              b.id === id ? { ...b, status: 'confirmed' } : b
            )
          );
        },
        cancel: async (id) => {
          setBookings(
            bookings().map((b) =>
              b.id === id ? { ...b, status: 'cancelled' } : b
            )
          );
        },
      };
    },
  };
  return (
    <div class="flex h-screen flex-col bg-panel text-ink">
      <div class="flex flex-wrap items-center gap-3 shrink-0 border-b border-edge-muted bg-panel px-5 py-3 text-xs">
        <strong>Isolated scheduling preview</strong>
        <span class="text-ink-muted">
          Sample data only · no invitations sent
        </span>
        <button type="button" onClick={() => setScreen('workspace')}>
          Booking workspace
        </button>
        <button type="button" onClick={() => setScreen('settings')}>
          Settings
        </button>
        <button
          type="button"
          onClick={() => {
            setSlug(undefined);
            setScreen('public');
          }}
        >
          Public booking page
        </button>
        <button type="button" onClick={() => setReadOnlyTeam(!readOnlyTeam())}>
          {readOnlyTeam() ? 'Enable team editing' : 'Read-only team'}
        </button>
        <button type="button" onClick={() => applyTheme(!dark())}>
          {dark() ? 'Light preview' : 'Dark preview'}
        </button>
        <button type="button" onClick={() => setNarrow(!narrow())}>
          {narrow() ? 'Full width' : 'Mobile width'}
        </button>
        <button type="button" onClick={() => setLostAnswers(lostAnswers() + 1)}>
          {lostAnswers()
            ? `Losing ${lostAnswers()} booking answers`
            : 'Simulate lost booking response'}
        </button>
        <button
          type="button"
          onClick={() => setTimesFailures(timesFailures() + 1)}
        >
          {timesFailures()
            ? `Failing ${timesFailures()} times reads`
            : 'Fail loading times'}
        </button>
        <button
          type="button"
          aria-pressed={answerProcessing()}
          onClick={() => setAnswerProcessing(!answerProcessing())}
        >
          Book as still processing
        </button>
        <button
          type="button"
          aria-pressed={refuseBookings()}
          onClick={() => setRefuseBookings(!refuseBookings())}
        >
          Refuse the booking
        </button>
        <button
          type="button"
          aria-pressed={takeNext()}
          onClick={() => setTakeNext(!takeNext())}
        >
          Take the next chosen time
        </button>
        <button
          type="button"
          aria-pressed={pageUnavailable()}
          onClick={() => setPageUnavailable(!pageUnavailable())}
        >
          Booking page unavailable
        </button>
        <button
          type="button"
          aria-pressed={pageLinkInvalid()}
          onClick={() => setPageLinkInvalid(!pageLinkInvalid())}
        >
          Booking page link not valid
        </button>
        <button
          type="button"
          aria-pressed={receiptUnavailable()}
          onClick={() => setReceiptUnavailable(!receiptUnavailable())}
        >
          Receipt unavailable
        </button>
        <button
          type="button"
          aria-pressed={receiptLinkInvalid()}
          onClick={() => setReceiptLinkInvalid(!receiptLinkInvalid())}
        >
          Receipt link not valid
        </button>
        <button
          type="button"
          aria-pressed={loseCancelAnswer()}
          onClick={() => setLoseCancelAnswer(!loseCancelAnswer())}
        >
          Lose the cancel answer
        </button>
        <button
          type="button"
          aria-pressed={refuseChanges()}
          onClick={() => setRefuseChanges(!refuseChanges())}
        >
          Refuse cancels and new times
        </button>
        <button
          type="button"
          onClick={() =>
            setNotice(
              focusSearch?.()
                ? 'Search shortcut focused the search'
                : 'Search shortcut found no search'
            )
          }
        >
          Search shortcut
        </button>
        <span role="status">{notice()}</span>
      </div>
      <div
        class="min-h-0 flex-1 mx-auto w-full"
        style={{ 'max-width': narrow() ? '390px' : undefined }}
      >
        <Show when={screen() === 'workspace'}>
          <SchedulingProvider value={capabilities}>
            <BookingWorkspaceView
              search={workspaceSearch}
              onSearchChange={(patch) => {
                setWorkspaceSearch(patch);
                if (patch.owner) setActive(patch.owner);
              }}
              registerSearchFocus={(focus) => (focusSearch = focus)}
            />
          </SchedulingProvider>
        </Show>
        <Show when={screen() === 'settings'}>
          <SchedulingProvider value={capabilities}>
            <ViewShell.Root asidePreferenceKey="scheduling-preview" resizable>
              <ViewShell.Aside>
                <SettingsSidebar
                  groups={settingsGroups}
                  results={settingsResults()}
                  selectedResultId={selectedResult()?.id}
                  searchable
                  searchQuery={settingsSearch()}
                  onSearchQueryChange={setSettingsSearch}
                  isItemActive={(tab) => settingsTab() === tab}
                  onSelect={(tab) => {
                    setSettingsTab(tab);
                    setSelectedResult(undefined);
                  }}
                  onSelectResult={(result) => {
                    setSettingsTab(result.tab);
                    setSelectedResult({ ...result });
                  }}
                />
              </ViewShell.Aside>
              <ViewShell.Main>
                <ViewShell.TopBar />
                <SettingsSearchTarget result={selectedResult()}>
                  <SettingsPage
                    title="Calendar"
                    description="Manage your connected accounts, calendar visibility, and colors."
                  >
                    <FixtureCalendars notify={setNotice} />
                  </SettingsPage>
                </SettingsSearchTarget>
              </ViewShell.Main>
            </ViewShell.Root>
          </SchedulingProvider>
        </Show>
        <Show when={screen() === 'public' || screen() === 'receipt'}>
          <FixtureBookingLanguage>
            <Show when={screen() === 'public' && pageFailure()}>
              {(failure) => (
                <BookingPageFallback
                  failure={failure()}
                  onRetry={() => setPageUnavailable(false)}
                />
              )}
            </Show>
            <Show when={screen() === 'public' && !pageFailure()}>
              <PublicBookingView
                embedded={framedFixture()}
                profile={publicProfile()}
                event={publicProfile().eventTypes.find(
                  (e) => e.slug === slug()
                )}
                onEvent={setSlug}
                onReceipt={(r) => {
                  setReceipt(r);
                  setScreen('receipt');
                }}
                source={{
                  slots: async (_p, _e, date) => {
                    if (timesFailures()) {
                      setTimesFailures(timesFailures() - 1);
                      throw new TypeError('Failed to fetch');
                    }
                    return sampleSlots(date);
                  },
                  book: async (_p, eventId, r) => {
                    if (refuseBookings()) throw new BookingRejectedError();
                    takeIfAsked(r.startsAt);
                    const lose = () => {
                      if (!lostAnswers()) return;
                      setLostAnswers(lostAnswers() - 1);
                      throw new TypeError('Failed to fetch');
                    };
                    const existing = receipts.get(r.requestId);
                    if (existing) {
                      lose();
                      return existing;
                    }
                    const e = current().eventTypes.find(
                      (e) => e.id === eventId
                    )!;
                    const booking: PreviewBooking = {
                      profileId: current().id,
                      attendance: 'unknown',
                      rescheduleCount: 0,
                      rescheduledAt: null,
                      id: crypto.randomUUID(),
                      eventTypeId: eventId,
                      title: e.title,
                      name: r.name,
                      email: r.email,
                      startsAt: r.startsAt,
                      endsAt: new Date(
                        new Date(r.startsAt).getTime() +
                          e.durationMinutes * 60000
                      ).toISOString(),
                      timeZone: r.timeZone,
                      hosts: e.hosts,
                      status: answerProcessing()
                        ? 'processing'
                        : e.requiresConfirmation
                          ? 'pending'
                          : 'confirmed',
                      location: e.macroCall
                        ? 'https://macro.com/app/meet/join/0123456789abcdef0123456789abcdef'
                        : e.googleMeet
                          ? 'Google Meet'
                          : e.location,
                      answers: r.answers,
                    };
                    setBookings([...bookings(), booking]);
                    const receipt = {
                      booking,
                      token: crypto.randomUUID(),
                      scheduleTimeZone: 'America/New_York',
                    };
                    receipts.set(r.requestId, receipt);
                    lose();
                    return receipt;
                  },
                }}
              />
            </Show>
            <Show when={screen() === 'receipt'}>
              <BookingReceiptView
                receipt={
                  receiptUnavailable() || receiptLinkInvalid()
                    ? undefined
                    : receipt()
                }
                failure={receiptFailure()}
                onRetry={() => setReceiptUnavailable(false)}
                change={change()}
                cancel={async () => {
                  const r = receipt();
                  if (!r) throw new Error('No booking to cancel');
                  if (refuseChanges()) throw new Error('Cancel refused');
                  setChange(undefined);
                  const booking = {
                    ...r.booking,
                    status: 'cancelled' as const,
                  };
                  if (loseCancelAnswer()) {
                    // The server finishes the cancel; the receipt reads it 2 s later.
                    updateReceipt({ ...r.booking, status: 'processing' });
                    setChange({ kind: 'cancel', progress: 'in-flight' });
                    setTimeout(() => {
                      updateReceipt(booking);
                      setChange({ kind: 'cancel', progress: 'applied' });
                    }, 2000);
                    return undefined;
                  }
                  updateReceipt(booking);
                  return booking;
                }}
                loadSlots={async (date) => sampleSlots(date)}
                reschedule={async (start) => {
                  if (refuseChanges()) throw new RescheduleRefusedError();
                  takeIfAsked(start);
                  const r = receipt();
                  if (r) {
                    const duration =
                      new Date(r.booking.endsAt).getTime() -
                      new Date(r.booking.startsAt).getTime();
                    updateReceipt({
                      ...r.booking,
                      startsAt: start,
                      rescheduleCount: (r.booking.rescheduleCount ?? 0) + 1,
                      rescheduledAt: new Date().toISOString(),
                      attendance: 'unknown',
                      endsAt: new Date(
                        new Date(start).getTime() + duration
                      ).toISOString(),
                    });
                  }
                }}
              />
            </Show>
          </FixtureBookingLanguage>
        </Show>
      </div>
    </div>
  );
}

/** Framed, the fixture's booking page is embedded, as the booking route makes it. */
const framedFixture = () => window.parent !== window;

/** The booking pages' language for as long as they show, as the booking shell keeps it. */
function FixtureBookingLanguage(props: ParentProps) {
  const language = createBookingLanguage({ framed: framedFixture() });
  return (
    <BookingLanguageProvider value={language}>
      {props.children}
    </BookingLanguageProvider>
  );
}
document.documentElement.dataset.touchDevice = String(isTouchDevice());
const root = document.getElementById('root');
// Like the app's boot, paint once the browser language's messages are in.
await interfaceLanguageReady(1000);
if (root) render(() => <Fixture />, root);
