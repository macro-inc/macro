import { useViewShell, ViewSidebar } from '@app/components/view-shell';
import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { CopyAvailabilityButton } from '@app/features/calendar/availability/CopyAvailabilityButton';
import { CalendarSwatch } from '@app/features/calendar/components/CalendarSwatch';
import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import { CalendarColorPicker } from '@app/features/calendar/components/calendar-color-picker';
import { CalendarSourceLabel } from '@app/features/calendar/components/SourceControls';
import { useCalendarNavigation } from '@app/features/calendar/context/calendar-navigation-context';
import { useSetCalendarColor } from '@app/features/calendar/hooks/use-calendar-color';
import { useConnectCalendar } from '@app/features/calendar/hooks/use-connect-calendar';
import { useHasTeammates } from '@app/features/calendar/hooks/use-team-ooo';
import { useCalendarTasksFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { TEAM_OOO_SOURCE_ID } from '@app/features/calendar/types';
import { calendarPeriodLabel } from '@app/features/calendar/utils/calendar-label';
import { groupCalendarSourcesByAccount } from '@app/features/calendar/utils/calendar-source-groups';
import { copyBookingLink } from '@app/features/scheduling/booking-link';
import {
  bookingLinksSearch,
  bookingLinksSearchCodec,
} from '@app/features/scheduling/booking-links-search';
import { usePersonalBookingProfile } from '@app/features/scheduling/queries/source';
import { ShowFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useNavigate } from '@app/lib/split-router';
import { bookingLinksRoute, calendarSettingsRoute } from '@app/routes/routes';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { ScrollIndicators } from '@core/component/VerticalScrollIndicators';
import { enableCalendarTeamOoo } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { touchHandler } from '@core/directive/touchHandler';
import { useAddInboxFlow } from '@core/email-link';
import { fireAndForget } from '@core/util/fireAndForget';
import BackIcon from '@icon/system/regular/caret-left.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import GearIcon from '@icon/system/regular/gear.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Button, Checkbox, CopyFeedback } from '@ui';
import { createCopyState } from '@ui/utils/create-copy-state';
import { batch, createSignal, For, Show } from 'solid-js';
import { CalendarTasksList } from '../shared/calendar-tasks-list';

const VIEWS = [
  'agenda',
  'timeGridDay',
  'timeGridThreeDay',
  'timeGridWeek',
  'dayGridMonth',
] as const;

function MobileCalendarTasks() {
  const enabled = useCalendarTasksFlag();
  return (
    <Show when={enabled()}>
      <section aria-label={t('calendar.tasks')} class="flex flex-col gap-2">
        <div class="flex items-center justify-between px-3 text-xs font-medium text-ink-extra-muted">
          <span>{t('calendar.tasks')}</span>
          <span class="font-normal">{t('calendar.tasksAssignedToMe')}</span>
        </div>
        <CalendarTasksList />
      </section>
    </Show>
  );
}

function MobileBookingLinks() {
  const user = useUserId();
  const navigate = useNavigate();
  const connectCalendar = useConnectCalendar();
  const personal = usePersonalBookingProfile(() => user() ?? '');
  const source = personal.profile;
  const profile = () => (source.isSuccess ? source.data : undefined);
  const copy = async (slug: string) => {
    const owner = profile();
    if (!owner?.revision) return false;
    return copyBookingLink(owner, slug, { silent: true });
  };
  return (
    <section
      aria-label={t('calendar.bookingLinks')}
      class="flex flex-col gap-2"
    >
      <div class="flex items-center justify-between px-3 text-xs font-medium text-ink-extra-muted">
        <span>{t('calendar.bookingLinks')}</span>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={t('calendar.newBookingLink')}
          onClick={() =>
            fireAndForget(
              navigate(
                { route: bookingLinksRoute },
                {
                  search: {
                    [bookingLinksSearch.namespace]:
                      bookingLinksSearchCodec.serialize({
                        ...bookingLinksSearch.defaults,
                        createBookingLink: true,
                      }),
                  },
                }
              ),
              'calendar-booking-links'
            )
          }
        >
          <PlusIcon class="size-5" />
        </Button>
      </div>
      <Show when={source.isLoading}>
        <ListSkeleton.Root
          class="px-3"
          label={t('calendar.loadingBookingLinks')}
        >
          <ListSkeleton.Row>
            <ListSkeleton.Bar class="h-4 w-32" />
          </ListSkeleton.Row>
          <ListSkeleton.Row>
            <ListSkeleton.Bar class="h-4 w-40" />
          </ListSkeleton.Row>
        </ListSkeleton.Root>
      </Show>
      <Show when={source.isError}>
        <Button
          variant="ghost"
          onClick={() =>
            fireAndForget(source.refetch(), 'calendar-booking-links')
          }
        >
          {t('calendar.retryBookingLinks')}
        </Button>
      </Show>
      <Show
        when={personal.canTakeBookings() !== false}
        fallback={
          <ViewSidebar.Item
            onClick={(e) => {
              e.preventDefault();
              fireAndForget(connectCalendar(), 'calendar-connect');
            }}
          >
            <span class="min-w-0 flex-1 truncate">
              {t('calendar.connectCalendar')}
            </span>
            <PlusIcon class="size-5" />
          </ViewSidebar.Item>
        }
      >
        <For
          each={profile()?.eventTypes.filter((event) => event.enabled) ?? []}
        >
          {(event) => (
            <BookingLinkCopyItem
              title={event.title}
              onCopy={() => copy(event.slug)}
            />
          )}
        </For>
      </Show>
      <CopyAvailabilityButton
        class="w-full justify-start"
        size="lg"
        label={t('calendar.copyAvailability')}
      />
      <ViewSidebar.Item
        onClick={() =>
          fireAndForget(
            navigate({ route: bookingLinksRoute }),
            'calendar-booking-links'
          )
        }
      >
        {t('calendar.manageBookingLinks')}
      </ViewSidebar.Item>
    </section>
  );
}

/** A booking link row that copies it and turns its icon into a check. */
function BookingLinkCopyItem(props: {
  title: string;
  onCopy: () => Promise<boolean>;
}) {
  const { copy, copied } = createCopyState();
  return (
    <ViewSidebar.Item
      onClick={(e) => {
        e.preventDefault();
        fireAndForget(copy(props.onCopy), 'calendar-booking-copy');
      }}
    >
      <span class="min-w-0 flex-1 truncate">{props.title}</span>
      <CopyFeedback copied={copied()}>
        <CopyIcon class="size-5" />
      </CopyFeedback>
    </ViewSidebar.Item>
  );
}

/** Calendar navigation is hosted by the shell's NavigationSheet, never its own drawer. */
export function MobileCalendarSidebar() {
  const view = useCalendarView();
  const navigation = useCalendarNavigation();
  const hasTeammates = useHasTeammates();
  const changeVisibility = (id: string, visible: boolean) => {
    view.closeEventDetails();
    view.setSourceVisibility(id, visible);
  };
  const shell = useViewShell();
  const navigate = useNavigate();
  const connect = useAddInboxFlow();
  const setCalendarColor = useSetCalendarColor();
  const [scroll, setScroll] = createSignal<HTMLDivElement>();
  const [selectedId, setSelectedId] = createSignal<string>();
  const selected = () =>
    view.sources().find((source) => source.id === selectedId());
  const groups = () =>
    groupCalendarSourcesByAccount(
      view.sources().filter((source) => source.emailLinkId)
    );
  return (
    <ViewSidebar.Root aria-label={t('calendar.navigation')} class="bg-menu">
      <ViewSidebar.Header>
        <div class="flex min-w-0 items-center gap-1">
          <ViewSidebar.CloseButton class="shrink-0" />
          <ViewSidebar.Title>
            {t('calendar.composerCalendar')}
          </ViewSidebar.Title>
        </div>
      </ViewSidebar.Header>
      <div class="relative flex min-h-0 flex-1 flex-col">
        <ViewSidebar.Content ref={setScroll} class="gap-5 pt-0 pb-4">
          <Show
            when={selected()}
            fallback={
              <>
                <ViewSidebar.Nav aria-label={t('calendar.views')}>
                  <For each={VIEWS}>
                    {(item) => (
                      <ViewSidebar.Item
                        active={navigation.periodView() === item}
                        onClick={() => navigation.changeView(item)}
                      >
                        {calendarPeriodLabel(item)}
                      </ViewSidebar.Item>
                    )}
                  </For>
                </ViewSidebar.Nav>
                <MobileCalendarTasks />
                <section
                  aria-label={t('calendar.calendars')}
                  class="flex flex-col gap-2"
                >
                  <div class="flex items-center justify-between px-3 text-xs font-medium text-ink-extra-muted">
                    <span>{t('calendar.calendars')}</span>
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label={t('calendar.connectAccount')}
                      onClick={() =>
                        fireAndForget(
                          connect({
                            scopes: 'gmail_and_calendar',
                            purpose: 'calendar',
                          }),
                          'calendar-connect'
                        )
                      }
                    >
                      <PlusIcon class="size-5" />
                    </Button>
                  </div>
                  <For each={groups()}>
                    {(group) => (
                      <div class="flex flex-col gap-1">
                        <div class="truncate px-3 py-2 text-xs text-ink-extra-muted">
                          {group.emailAddress}
                        </div>
                        <For each={group.calendars}>
                          {(source) => (
                            <div
                              ref={(element) =>
                                touchHandler(element, () => ({
                                  onLongPress: () => setSelectedId(source.id),
                                }))
                              }
                              onContextMenu={(event) => {
                                event.preventDefault();
                                setSelectedId(source.id);
                              }}
                            >
                              <Checkbox
                                size="lg"
                                checked={view.isSourceVisible(source.id)}
                                onChange={(checked) =>
                                  changeVisibility(source.id, checked)
                                }
                                class="flex min-h-11 w-full gap-3 rounded-lg px-3 py-1 text-base"
                              >
                                <Checkbox.Control />
                                <Checkbox.Label class="flex min-w-0 flex-1 items-center gap-3">
                                  <CalendarSwatch color={source.color} />
                                  <CalendarSourceLabel source={source} />
                                </Checkbox.Label>
                              </Checkbox>
                            </div>
                          )}
                        </For>
                      </div>
                    )}
                  </For>
                </section>
                <ShowFeatureFlag flag={enableCalendarTeamOoo}>
                  <Show when={hasTeammates()}>
                    <section aria-label={t('calendar.team')}>
                      <div class="px-3 text-xs text-ink-extra-muted">
                        {t('calendar.team')}
                      </div>
                      <Checkbox
                        checked={view.isSourceVisible(TEAM_OOO_SOURCE_ID)}
                        onChange={(checked) =>
                          changeVisibility(TEAM_OOO_SOURCE_ID, checked)
                        }
                        class="flex min-h-11 gap-3 px-3"
                      >
                        <Checkbox.Control />
                        <Checkbox.Label>
                          {t('calendar.eventKindOutOfOffice')}
                        </Checkbox.Label>
                      </Checkbox>
                    </section>
                  </Show>
                </ShowFeatureFlag>
                <MobileBookingLinks />
              </>
            }
          >
            {(source) => (
              <section
                class="flex flex-col gap-3"
                aria-label={t('calendar.options')}
              >
                <ViewSidebar.Item
                  onClick={(event) => {
                    event.preventDefault();
                    setSelectedId(undefined);
                  }}
                >
                  <BackIcon class="size-5" />
                  {t('common.back')}
                </ViewSidebar.Item>
                <h2 class="px-3 text-base font-medium">{source().name}</h2>
                <div class="flex items-center justify-between px-3">
                  <span>{t('calendar.color')}</span>
                  <CalendarColorPicker
                    label={t('calendar.namedColor', { name: source().name })}
                    color={source().color}
                    overridden={source().hasCustomColor === true}
                    onChange={(color) => setCalendarColor(source().id, color)}
                  />
                </div>
                <ViewSidebar.Item
                  onClick={(event) => {
                    event.preventDefault();
                    view.closeEventDetails();
                    batch(() => {
                      view.setSourcesVisibility(
                        view.sources().map((item) => item.id),
                        false
                      );
                      view.setSourceVisibility(source().id, true);
                    });
                    setSelectedId(undefined);
                  }}
                >
                  {t('calendar.showOnly')}
                </ViewSidebar.Item>
              </section>
            )}
          </Show>
        </ViewSidebar.Content>
        <ScrollIndicators
          scrollRef={scroll}
          appearance="gradient"
          gradientColor="menu"
          falloff="mobile"
        />
      </div>
      <div class="shrink-0 p-2" data-calendar-settings-footer>
        <MobileDrawer.Section>
          <ViewSidebar.Item
            class="rounded-3xl"
            onClick={() => {
              shell.aside.collapse();
              fireAndForget(
                navigate({ route: calendarSettingsRoute }),
                'calendar-settings'
              );
            }}
          >
            <ViewSidebar.Icon>
              <GearIcon class="size-5" />
            </ViewSidebar.Icon>
            {t('common.settings')}
          </ViewSidebar.Item>
        </MobileDrawer.Section>
      </div>
    </ViewSidebar.Root>
  );
}
