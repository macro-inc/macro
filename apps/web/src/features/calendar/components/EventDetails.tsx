import { formatLocale, t } from '@app/lib/i18n';
import { openDocument } from '@core/component/LexicalMarkdown/component/core/BlockLink';
import { toast } from '@core/component/Toast/Toast';
import { UserIcon, type UserIconProps } from '@core/component/UserIcon';
import { ScrollIndicators } from '@core/component/VerticalScrollIndicators';
import { isMobile } from '@core/mobile/isMobile';
import {
  emailToMacroId,
  getDisplayName,
  getInitialsFromName,
} from '@core/user';
import { writeClipboardData } from '@core/util/dataTransfer';
import { openExternalUrl } from '@core/util/url';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import BellSimpleIcon from '@icon/system/regular/bell-simple.svg';
import CalendarBlankIcon from '@icon/system/regular/calendar-blank.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import GlobeIcon from '@icon/system/regular/globe.svg';
import MapPinIcon from '@icon/system/regular/map-pin.svg';
import PhoneIcon from '@icon/system/regular/phone.svg';
import QuestionMarkIcon from '@icon/system/regular/question-mark.svg';
import TextAlignLeftIcon from '@icon/system/regular/text-align-left.svg';
import PersonIcon from '@icon/system/regular/user.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import VideoCameraIcon from '@icon/system/regular/video-camera.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Collapsible } from '@kobalte/core/collapsible';
import type { AttendeeResponseStatus } from '@service-storage/generated/schemas/attendeeResponseStatus';
import type { CalendarAttendee } from '@service-storage/generated/schemas/calendarAttendee';
import type { EventReminderOverride } from '@service-storage/generated/schemas/eventReminderOverride';
import { createCallback } from '@solid-primitives/rootless';
import { Avatar, Button, CopyButton, cn } from '@ui';
import {
  type Accessor,
  createMemo,
  createSignal,
  For,
  type JSX,
  Show,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { CalendarEvent, CalendarTimeFormat } from '../types';
import {
  parseMacroAppLink,
  sanitizeCalendarDescription,
} from '../utils/calendar-description';
import { conferenceJoinUrl, safeConferenceUrl } from '../utils/conference-link';
import {
  type CalendarPerson,
  eventAttribution,
} from '../utils/event-attribution';
import {
  isPhoneOnlyLocation,
  parseEventLocation,
} from '../utils/event-location';
import {
  formatReminderOffset,
  REMINDER_METHOD_POPUP,
  resolveReminderOverrides,
} from '../utils/event-reminders';
import {
  formatEventSchedule,
  parseCalendarDate,
} from '../utils/event-schedule';
import {
  calendarMacroCallUrl,
  removeCalendarMacroCall,
} from '../utils/macro-call-link';
import {
  eventRecurrenceDescription,
  zoneReadsReaderClock,
} from '../utils/recurrence';
import { CALENDAR_TIME_FORMAT_OPTIONS } from '../utils/time-format';

const ATTENDEE_RESPONSE = {
  accepted: {
    label: () => t('calendar.attendeeAccepted'),
    class: 'text-success',
    icon: CheckIcon,
  },
  declined: {
    label: () => t('calendar.attendeeDeclined'),
    class: 'text-failure',
    icon: XIcon,
  },
  tentative: {
    label: () => t('calendar.attendeeTentative'),
    class: 'text-warning',
    icon: QuestionMarkIcon,
  },
} satisfies Record<
  Exclude<AttendeeResponseStatus, 'needs_action'>,
  { label: () => string; class: string; icon: typeof CheckIcon }
>;

function isUsableDisplayName(value: string, email: string) {
  return value !== '' && value !== email && !value.includes('@');
}

interface ResolvedCalendarAttendee {
  attendee: CalendarAttendee;
  displayName: Accessor<string>;
  iconProps: UserIconProps;
}

const compareAttendeeNames = new Intl.Collator(undefined, {
  sensitivity: 'base',
}).compare;

function resolveCalendarAttendee(
  attendee: CalendarAttendee
): ResolvedCalendarAttendee {
  const macroId = emailToMacroId(attendee.email);
  const iconProps: UserIconProps = macroId
    ? { id: macroId }
    : { email: attendee.email };
  const displayName = () => {
    const macroName = getDisplayName(macroId).trim();
    return isUsableDisplayName(macroName, attendee.email)
      ? macroName
      : attendee.email;
  };

  return { attendee, displayName, iconProps };
}

function CalendarUserItem(props: {
  displayName: Accessor<string>;
  email?: string;
  iconProps?: UserIconProps;
  isSelf: boolean;
  secondaryLabel?: JSX.Element;
  secondaryLabelPosition?: 'above' | 'below';
  details?: JSX.Element;
  trailing?: JSX.Element;
  nameClass?: string;
}) {
  const secondaryLabelPosition = () => props.secondaryLabelPosition ?? 'below';
  const nameIsEmail = () => props.displayName() === props.email;
  const email = () => (props.email && !nameIsEmail() ? props.email : undefined);

  return (
    <div class="flex min-w-0 items-center gap-4 sm:gap-3">
      <Show
        keyed
        when={props.iconProps}
        fallback={
          <Avatar size="md">
            <Avatar.Fallback class="font-semibold">
              {getInitialsFromName(props.displayName(), '')}
            </Avatar.Fallback>
          </Avatar>
        }
      >
        {(iconProps) => (
          <UserIcon
            {...iconProps}
            isDeleted={false}
            size="md"
            suppressClick
            showTooltip={false}
          />
        )}
      </Show>
      <div class="min-w-0 flex-1">
        <Show
          when={secondaryLabelPosition() === 'above' && props.secondaryLabel}
        >
          <div class="flex gap-1 text-xs text-ink-extra-muted sm:text-xxs">
            {props.secondaryLabel}
          </div>
        </Show>
        <span
          class={cn(
            'block select-text text-ink-muted',
            nameIsEmail() ? 'wrap-anywhere' : 'truncate',
            props.nameClass
          )}
        >
          {props.isSelf
            ? t('calendar.attendeeYou', { name: props.displayName() })
            : props.displayName()}
        </span>
        <Show when={email()}>
          {(address) => (
            <span class="block select-text text-xs text-ink-extra-muted wrap-anywhere sm:text-xxs">
              {address()}
            </span>
          )}
        </Show>
        <Show
          when={secondaryLabelPosition() === 'below' && props.secondaryLabel}
        >
          <div class="flex gap-1 text-xs text-ink-extra-muted sm:text-xxs">
            {props.secondaryLabel}
          </div>
        </Show>
        {props.details}
      </div>
      {props.trailing}
    </div>
  );
}

function CalendarAttendeeItem(props: {
  item: ResolvedCalendarAttendee;
  nameClass?: string;
}) {
  const attendee = props.item.attendee;
  const response =
    attendee.responseStatus === 'needs_action'
      ? undefined
      : ATTENDEE_RESPONSE[attendee.responseStatus];
  const secondaryLabel =
    attendee.isOrganizer || attendee.isOptional ? (
      <>
        <Show when={attendee.isOrganizer}>
          <span>{t('calendar.organizer')}</span>
        </Show>
        <Show when={attendee.isOptional}>
          <span>{t('calendar.optionalGuest')}</span>
        </Show>
      </>
    ) : undefined;
  const details = attendee.comment ? (
    <div class="line-clamp-2 select-text text-xs italic text-ink-extra-muted sm:text-xxs">
      {attendee.comment}
    </div>
  ) : undefined;
  const trailing = response ? (
    <span
      role="img"
      aria-label={response.label()}
      title={response.label()}
      class={`shrink-0 ${response.class}`}
    >
      <Dynamic component={response.icon} aria-hidden="true" class="size-3.5" />
    </span>
  ) : undefined;

  return (
    <CalendarUserItem
      displayName={props.item.displayName}
      email={attendee.email}
      iconProps={props.item.iconProps}
      isSelf={attendee.isSelf}
      secondaryLabel={secondaryLabel}
      details={details}
      trailing={trailing}
      nameClass={props.nameClass}
    />
  );
}

interface CalendarAttendeeListProps {
  attendees: CalendarAttendee[];
  organizerFirst?: boolean;
  itemClass?: (attendee: CalendarAttendee) => string | undefined;
  nameClass?: string;
}

/** Resolved attendee rows shared by event details and read-only guest views. */
function CalendarAttendeeList(props: CalendarAttendeeListProps) {
  const sortedAttendees = createMemo(() =>
    props.attendees
      .map(resolveCalendarAttendee)
      .map((item) => ({ item, name: item.displayName() }))
      .toSorted((first, second) => {
        if (
          props.organizerFirst &&
          first.item.attendee.isOrganizer !== second.item.attendee.isOrganizer
        ) {
          return first.item.attendee.isOrganizer ? -1 : 1;
        }
        return (
          compareAttendeeNames(first.name, second.name) ||
          compareAttendeeNames(
            first.item.attendee.email,
            second.item.attendee.email
          )
        );
      })
      .map(({ item }) => item)
  );

  return (
    <For each={sortedAttendees()}>
      {(item) => (
        <div class={cn(props.itemClass?.(item.attendee))}>
          <CalendarAttendeeItem item={item} nameClass={props.nameClass} />
        </div>
      )}
    </For>
  );
}

function ScrollableAttendeeList(props: { attendees: CalendarAttendee[] }) {
  const [scrollContainer, setScrollContainer] = createSignal<HTMLDivElement>();

  return (
    <div class="relative min-w-0 flex-1">
      <div
        ref={setScrollContainer}
        class="max-h-40 overflow-y-auto pr-4 mobile:max-h-none mobile:overflow-visible mobile:pr-0"
      >
        <div class="flex flex-col gap-3">
          <CalendarAttendeeList attendees={props.attendees} />
        </div>
      </div>
      <Show when={!isMobile()}>
        <ScrollIndicators scrollRef={scrollContainer} appearance="gradient" />
      </Show>
    </div>
  );
}

/**
 * The location row. A phone number written into the location becomes a call
 * link, so a dial-in number takes one click instead of being retyped into a
 * phone by hand.
 */
function EventLocationItem(props: { location: string }) {
  const segments = createMemo(() => parseEventLocation(props.location));

  return (
    <div class="contents">
      <Dynamic
        aria-hidden="true"
        class="mt-0.5 size-5 text-ink-extra-muted sm:size-4"
        component={isPhoneOnlyLocation(segments()) ? PhoneIcon : MapPinIcon}
      />
      <span class="select-text">
        <For each={segments()}>
          {(segment) =>
            segment.kind === 'phone' ? (
              <a
                class="text-link hover:text-link-hover underline decoration-current/20 decoration-[max(1px,0.1em)] underline-offset-2 hover:decoration-current"
                href={segment.telUrl}
              >
                {segment.text}
              </a>
            ) : (
              segment.text
            )
          }
        </For>
      </span>
    </div>
  );
}

/**
 * The reminders the event resolves to, one line each: its own overrides when
 * it departed from the calendar defaults, the calendar defaults otherwise.
 * Nothing renders while the calendar (and so its defaults) is unknown.
 */
function EventRemindersItem(props: {
  event: CalendarEvent;
  defaultReminders?: EventReminderOverride[];
}) {
  const reminders = createMemo(() =>
    resolveReminderOverrides(
      props.event.reminders,
      props.defaultReminders,
      props.event.reminderEventType ?? props.event.eventType
    ).toSorted((a, b) => a.minutes - b.minutes)
  );

  return (
    <Show when={reminders().length > 0}>
      <div class="contents">
        <BellSimpleIcon class="mt-0.5 size-5 text-ink-extra-muted sm:size-4" />
        <div class="flex select-text flex-col gap-0.5">
          <For each={reminders()}>
            {(reminder) => (
              <span>
                {reminder.method === REMINDER_METHOD_POPUP
                  ? formatReminderOffset(reminder.minutes)
                  : t('calendar.reminderByEmail', {
                      reminder: formatReminderOffset(reminder.minutes),
                    })}
              </span>
            )}
          </For>
        </div>
      </div>
    </Show>
  );
}

function calendarPersonDisplayName(person: CalendarPerson) {
  const email = person.email ?? '';
  const macroId = person.email ? emailToMacroId(person.email) : undefined;
  const macroName = getDisplayName(macroId).trim();
  if (isUsableDisplayName(macroName, email)) return macroName;

  const providerName = person.displayName?.trim() ?? '';
  if (providerName && (!email || isUsableDisplayName(providerName, email))) {
    return providerName;
  }

  return email || providerName;
}

function CalendarSourceItem(props: {
  calendarName: string;
  creator?: CalendarPerson;
}) {
  const createdBy = () =>
    props.creator ? calendarPersonDisplayName(props.creator) : undefined;

  return (
    <div class="contents">
      <CalendarBlankIcon class="mt-0.5 size-5 text-ink-extra-muted sm:size-4" />
      <div class="min-w-0">
        <span class="block select-text truncate text-ink-muted">
          {props.calendarName}
        </span>
        <Show when={createdBy()}>
          {(name) => (
            <div class="text-xs text-ink-extra-muted sm:text-xxs">
              {t('calendar.createdBy', { name: name() })}
            </div>
          )}
        </Show>
      </div>
    </div>
  );
}

function CalendarOrganizerItem(props: { organizer: CalendarPerson }) {
  const macroId = props.organizer.email
    ? emailToMacroId(props.organizer.email)
    : undefined;
  const displayName = () => calendarPersonDisplayName(props.organizer);

  const iconProps: UserIconProps | undefined = props.organizer.email
    ? macroId
      ? { id: macroId }
      : { email: props.organizer.email }
    : undefined;

  return (
    <div class="contents">
      <PersonIcon class="size-5 self-center text-ink-extra-muted sm:size-4" />
      <div class="min-w-0">
        <CalendarUserItem
          displayName={displayName}
          email={props.organizer.email}
          iconProps={iconProps}
          isSelf={props.organizer.isSelf}
          secondaryLabel={t('calendar.organizer')}
          secondaryLabelPosition="above"
        />
      </div>
    </div>
  );
}

/**
 * Names of UTC itself. Outlook gives some meetings it imports from another
 * calendar's invitation UTC as their zone, which says nothing of where the
 * meeting is held, so details name no original time for one.
 */
const UTC_ZONES = new Set([
  'UTC',
  'Etc/UTC',
  'Etc/UCT',
  'UCT',
  'Etc/Universal',
  'Universal',
  'Etc/Zulu',
  'Zulu',
  'GMT',
  'Etc/GMT',
  'Etc/GMT0',
  'Etc/GMT+0',
  'Etc/GMT-0',
  'GMT0',
  'Etc/Greenwich',
  'Greenwich',
]);

function formatOriginalTimeZone(
  event: CalendarEvent,
  timeFormat: CalendarTimeFormat
) {
  if (event.allDay || !event.timeZone || UTC_ZONES.has(event.timeZone))
    return undefined;
  const start = parseCalendarDate(event.start);
  if (zoneReadsReaderClock(event.timeZone, start)) return undefined;

  try {
    const time = new Intl.DateTimeFormat(formatLocale(), {
      ...CALENDAR_TIME_FORMAT_OPTIONS[timeFormat],
      timeZone: event.timeZone,
      timeZoneName: 'short',
    }).format(start);
    return t('calendar.originalTime', { time, timeZone: event.timeZone });
  } catch {
    return t('calendar.originalTimeZone', { timeZone: event.timeZone });
  }
}

/** Displays read-only details for a selected calendar event. */
export function EventDetails(props: {
  event: CalendarEvent;
  timeFormat: CalendarTimeFormat;
  defaultReminders?: EventReminderOverride[];
}) {
  const macroMeetingUrl = () => calendarMacroCallUrl(props.event);
  const conferenceUrl = createMemo(
    () => macroMeetingUrl() ?? safeConferenceUrl(props.event.conferenceUrl)
  );
  const conferenceLabel = () =>
    macroMeetingUrl()
      ? t('calendar.joinMacroCall')
      : props.event.conferenceProvider === 'google_meet'
        ? t('calendar.joinGoogleMeet')
        : props.event.conferenceProvider === 'microsoft_teams'
          ? t('calendar.joinMicrosoftTeams')
          : t('calendar.joinMeeting');
  const attribution = createMemo(() => eventAttribution(props.event));
  const originalTimeZone = createMemo(() =>
    formatOriginalTimeZone(props.event, props.timeFormat)
  );
  const eventContent = createMemo(() =>
    removeCalendarMacroCall(props.event, macroMeetingUrl())
  );
  const descriptionHtml = createMemo(() =>
    sanitizeCalendarDescription(eventContent().description)
  );
  const openDescriptionLink = createCallback((event: MouseEvent) => {
    const anchor = (event.target as Element | null)?.closest('a[href]');
    if (!(anchor instanceof HTMLAnchorElement)) return;
    event.preventDefault();
    const target = parseMacroAppLink(anchor.href);
    if (target) {
      openDocument(
        target.blockName,
        target.documentId,
        undefined,
        event.shiftKey
      );
      return;
    }
    openExternalUrl(anchor.href);
  });
  const recurrenceDescription = createMemo(() =>
    eventRecurrenceDescription(props.event)
  );

  return (
    <div class="ph-no-capture grid min-w-0 grid-cols-[1.25rem_minmax(0,1fr)] gap-x-4 gap-y-5 p-1 text-sm text-ink-muted sm:grid-cols-[1rem_minmax(0,1fr)] sm:gap-x-3 sm:gap-y-3 sm:text-xs">
      <span
        aria-hidden="true"
        class="mt-0.5 flex size-5 items-center justify-center sm:size-4"
      >
        <span class="flex size-4 gap-px overflow-hidden rounded-sm sm:size-3">
          <For each={props.event.visibleCalendars}>
            {(calendar) => (
              <span
                class="min-w-0 flex-1"
                style={{ 'background-color': calendar.color }}
              />
            )}
          </For>
        </span>
      </span>
      <div class="flex min-w-0 flex-col gap-1">
        <div class="select-text text-lg font-semibold leading-snug text-ink sm:text-base">
          {props.event.title}
        </div>
        <div class="select-text text-sm text-ink-muted sm:text-xs">
          {formatEventSchedule(props.event, props.timeFormat)}
        </div>
        <Show when={props.event.eventType === 'out_of_office'}>
          <div class="select-text text-sm text-ink-extra-muted sm:text-xs">
            {t('calendar.detailsOutOfOffice')}
          </div>
        </Show>
        <Show when={props.event.isSnapshot}>
          <div class="select-text text-sm text-ink-extra-muted sm:text-xs">
            {t('calendar.detailsSnapshot')}
          </div>
        </Show>
        <Show when={recurrenceDescription()}>
          {(description) => (
            <div class="select-text text-sm text-ink-extra-muted sm:text-xs">
              {description()}
            </div>
          )}
        </Show>
      </div>

      <Show when={conferenceUrl()}>
        {(url) => (
          <div class="contents">
            <VideoCameraIcon class="mt-2 size-5 text-ink-extra-muted sm:size-4" />
            <div class="flex min-w-0 items-center gap-1.5">
              <Button
                variant="ghost"
                size="sm"
                class="h-8 min-w-0 bg-hover text-ink not-touch:not-disabled:hover:bg-active"
                onClick={() =>
                  openExternalUrl(
                    conferenceJoinUrl(url(), props.event.calendar.emailAddress)
                  )
                }
              >
                {conferenceLabel()}
                <ArrowSquareOutIcon class="size-3.5 shrink-0" />
              </Button>
              <CopyButton
                aria-label={t('calendar.copyCallLink')}
                tooltip={t('calendar.copyCallLink')}
                variant="ghost"
                size="icon-sm"
                class="shrink-0"
                onClick={async () => {
                  if (await writeClipboardData({ 'text/plain': url() }))
                    return true;
                  toast.failure(t('calendar.copyCallLinkFailed'));
                  return false;
                }}
                icon={<CopyIcon class="size-3.5" />}
              />
            </div>
          </div>
        )}
      </Show>
      <Show when={originalTimeZone()}>
        {(timeZone) => (
          <div class="contents">
            <GlobeIcon class="mt-0.5 size-5 text-ink-extra-muted sm:size-4" />
            <span class="select-text">{timeZone()}</span>
          </div>
        )}
      </Show>

      <Show when={eventContent().location.trim()}>
        {(location) => <EventLocationItem location={location()} />}
      </Show>

      <Show when={descriptionHtml()}>
        {(html) => (
          <div class="contents">
            <TextAlignLeftIcon class="mt-0.5 size-5 text-ink-extra-muted sm:size-4" />
            <div
              class="select-text leading-relaxed text-ink-muted [&_a]:text-link [&_a:hover]:text-link-hover [&_a:visited]:text-link-visited [&_a]:underline [&_ol]:list-decimal [&_ol]:pl-4 [&_p+p]:mt-1 [&_ul]:list-disc [&_ul]:pl-4"
              innerHTML={html()}
              onClick={openDescriptionLink}
            />
          </div>
        )}
      </Show>

      <EventRemindersItem
        event={props.event}
        defaultReminders={props.defaultReminders}
      />

      <CalendarSourceItem
        calendarName={attribution().calendarName}
        creator={attribution().creator}
      />
      <Show when={attribution().organizer}>
        {(eventOrganizer) => (
          <CalendarOrganizerItem organizer={eventOrganizer()} />
        )}
      </Show>
    </div>
  );
}

/**
 * Displays attendees in a full-width collapsible popover section. `actions`
 * are icon buttons for the header row's trailing edge — the copy-emails and
 * email-guests pair Google Calendar puts there — rendered beside the
 * disclosure trigger rather than inside it, since a button cannot nest one.
 * `notice` is a muted line above the list, such as why it cannot grow.
 * `guestListHidden` replaces the count, which would only count the guests
 * the organizer lets the viewer see.
 */
export function EventAttendeesSection(props: {
  attendees: CalendarAttendee[];
  actions?: JSX.Element;
  notice?: string;
  guestListHidden?: boolean;
}) {
  return (
    <Show when={props.attendees.length > 0}>
      <Collapsible
        defaultOpen
        class="border-edge-muted text-sm text-ink-muted sm:border-t sm:text-xs"
      >
        <div class="flex items-center pr-2">
          <Collapsible.Trigger class="group flex min-w-0 flex-1 items-center gap-4 py-4 pl-4 pr-2 text-left hover:bg-hover hover:text-ink sm:gap-3">
            <UsersIcon class="size-5 shrink-0 text-ink-extra-muted sm:size-4" />
            <span>
              {props.guestListHidden
                ? t('calendar.detailsGuestListHidden')
                : t('calendar.attendeeCount', {
                    count: props.attendees.length,
                  })}
            </span>
            <CaretDownIcon
              aria-hidden="true"
              class="size-3 shrink-0 -rotate-90 text-ink-extra-muted transition-transform group-data-expanded:rotate-0"
            />
          </Collapsible.Trigger>
          <div class="flex shrink-0 items-center gap-1">{props.actions}</div>
        </div>
        <Collapsible.Content class="data-closed:hidden">
          <Show when={props.notice}>
            {(notice) => (
              <div class="flex gap-4 pl-4 pr-4 pt-1.5 sm:gap-3">
                <span aria-hidden="true" class="size-5 shrink-0 sm:size-4" />
                <p class="text-ink-extra-muted">{notice()}</p>
              </div>
            )}
          </Show>
          <div class="flex gap-4 pb-3 pl-4 pt-1.5 sm:gap-3">
            <span aria-hidden="true" class="size-5 shrink-0 sm:size-4" />
            <ScrollableAttendeeList attendees={props.attendees} />
          </div>
        </Collapsible.Content>
      </Collapsible>
    </Show>
  );
}
