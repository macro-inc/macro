import { formatLocale, t } from '@app/lib/i18n';
import BellIcon from '@icon/system/regular/bell-simple.svg';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import EyeIcon from '@icon/system/regular/eye.svg';
import LocationIcon from '@icon/system/regular/map-pin.svg';
import DescriptionIcon from '@icon/system/regular/text-align-left.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import BriefcaseIcon from '@macro-inc/entity-icons/svg/briefcase.svg';
import { type ComponentProps, type JSX, Match, Show, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import { match } from 'ts-pattern';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { composerGuestName } from '../../../core/composer-guests';
import { whenSummary } from '../../../core/when-summary';
import { useCalendarTimeZoneSettingFlag } from '../../../hooks/use-calendar-ui-flag';
import {
  namedTimeZoneLabel,
  withComposerTimeZone,
} from '../../../primitives/composer-time-zone';
import { DEFAULT_CALENDAR_SOURCE } from '../../../types';
import { focusFirstControl } from '../../../utils/composer-focus';
import { formatReminderOffset } from '../../../utils/event-reminders';
import { CalendarSwatch } from '../../CalendarSwatch';
import { ComposerCalendar } from '../parts/ComposerCalendar';
import { ComposerConference } from '../parts/ComposerConference';
import { ComposerDecline } from '../parts/ComposerDecline';
import { ComposerDeclineMessage } from '../parts/ComposerDeclineMessage';
import type { ComposerDescription } from '../parts/ComposerDescription';
import { ComposerFieldRow } from '../parts/ComposerFieldRow';
import { ComposerGuestPermissions } from '../parts/ComposerGuestPermissions';
import { ComposerKind } from '../parts/ComposerKind';
import { ComposerNotices } from '../parts/ComposerNotices';
import { ComposerTitle } from '../parts/ComposerTitle';
import { ComposerVisibility } from '../parts/ComposerVisibility';
import { DesktopOptionalField } from '../parts/DesktopOptionalField';
import { CalendarComposerIdentity } from './CalendarComposerIdentity';
import { ComposerBusy } from './ComposerBusy';
import { ComposerGuestSelect } from './ComposerGuestSelect';
import { ComposerGuestStack } from './ComposerGuestStack';
import { ComposerReminderSelect } from './ComposerReminderSelect';
import { DesktopDateGroup } from './DesktopDateGroup';

type ComposerGroup = 'date' | 'guests' | 'calendar';

function desktopSummaryDetails(...parts: (string | undefined)[]) {
  return parts.filter((part) => part !== undefined && part !== '').join(', ');
}

/** Lowers only a label's first letter after a comma: German keeps its nouns and month names capitalized. */
function continuingLabel(label: string) {
  return label.charAt(0).toLocaleLowerCase(formatLocale()) + label.slice(1);
}

function Summary(props: {
  group: ComposerGroup;
  title: JSX.Element;
  detail: string;
  onOpen: (group: ComposerGroup) => void;
  empty?: boolean;
  fullRow?: boolean;
}) {
  return (
    <button
      type="button"
      class="flex w-full flex-col items-start gap-0 py-1 pr-2.5 pl-3 text-left keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
      classList={{
        "before:absolute before:-z-10 before:inset-0 before:content-['']":
          props.fullRow,
      }}
      onClick={() => props.onOpen(props.group)}
    >
      <span
        class="min-h-5 min-w-0 max-w-full text-sm"
        classList={{ 'text-ink-extra-muted': props.empty }}
      >
        {props.title}
      </span>
      <span class="text-xs text-ink-muted">{props.detail}</span>
    </button>
  );
}

export function DesktopComposerFields(props: {
  pinned?: boolean;
  saveError?: string;
  resolveAppLink?: ComponentProps<typeof ComposerDescription>['resolveAppLink'];
  children?: JSX.Element;
}) {
  const model = useCalendarComposer();
  const namesPlace = useCalendarTimeZoneSettingFlag();
  const controller = model.controller;
  const [openGroups, setOpenGroups] = createStore<
    Record<ComposerGroup, boolean>
  >({ date: false, guests: false, calendar: false });
  const groupRegions: Partial<Record<ComposerGroup, HTMLElement>> = {};
  const openGroup = (group: ComposerGroup) => {
    setOpenGroups(group, true);
    // The summary that opened the group is gone, so the keyboard moves on to
    // what it revealed instead of falling to the page.
    const region = groupRegions[group];
    if (region && group !== 'guests') focusFirstControl(region);
  };
  const dateTitle = () =>
    whenSummary(
      model.state().start,
      model.state().end,
      model.state().allDay,
      model.range.timeFormat ?? '12-hour',
      formatLocale(),
      ', '
    );
  const dateDetail = () => {
    const time = controller.eventTime();
    const zonedTime =
      time?.kind === 'timed'
        ? withComposerTimeZone(time, model.state(), model.timeZone())
        : undefined;
    const instant =
      zonedTime?.kind === 'timed' ? new Date(zonedTime.startsAt) : undefined;
    const short = instant
      ? new Intl.DateTimeFormat(formatLocale(), {
          timeZone: model.timeZone(),
          timeZoneName: 'short',
        })
          .formatToParts(instant)
          .find((part) => part.type === 'timeZoneName')?.value
      : undefined;
    const zone =
      short && namedTimeZoneLabel(short, model.timeZone(), namesPlace());
    const repeat = controller.selectedRecurrenceOption().label;
    return desktopSummaryDetails(zone, zone ? continuingLabel(repeat) : repeat);
  };
  const guestDetail = () =>
    desktopSummaryDetails(
      model.guestPolicy.value.canInviteOthers
        ? t('calendar.canInviteOthers')
        : undefined,
      model.guestPolicy.value.canSeeOtherGuests
        ? t('calendar.seeGuestList')
        : undefined
    );
  const calendarDetail = () =>
    desktopSummaryDetails(
      controller.reminderMinutes().length
        ? controller.reminderMinutes().map(formatReminderOffset).join(', ')
        : t('calendar.addReminder'),
      model.transparency() === 'transparent'
        ? t('calendar.free').toLowerCase()
        : t('calendar.busy').toLowerCase(),
      match(model.visibility())
        .with('private', 'confidential', () =>
          t('calendar.visibilityPrivate').toLowerCase()
        )
        .with('public', () => t('calendar.visibilityPublic').toLowerCase())
        .otherwise(() => t('calendar.visibilityDefaultSummary'))
    );
  const date = () =>
    openGroups.date ? (
      <div class="contents" ref={(element) => (groupRegions.date = element)}>
        <DesktopDateGroup pinned={props.pinned} />
      </div>
    ) : (
      <Summary
        group="date"
        fullRow={!model.isEdit()}
        title={dateTitle()}
        detail={dateDetail()}
        onOpen={openGroup}
      />
    );
  return (
    <div class="flex min-h-0 flex-1 flex-col overflow-y-auto pt-5">
      <div class="flex flex-col gap-1 px-6 pb-2">
        <Switch>
          <Match when={model.isEdit()}>
            <div class="flex items-start gap-3 pt-0.5">
              <span class="grid h-8 w-5 shrink-0 place-items-center">
                <CalendarComposerIdentity />
              </span>
              <div class="min-w-0 flex-1">
                <ComposerTitle />
              </div>
            </div>
            <div class="pl-8">{date()}</div>
          </Match>
          <Match when={!model.isEdit()}>
            <div class="pl-8 pt-0.5">
              <ComposerTitle />
            </div>
            <div class="pl-8 pt-1">
              <ComposerKind f3 />
            </div>
          </Match>
        </Switch>
      </div>
      <div class="calendar-composer-sections flex flex-col">
        <Show when={!model.isEdit()}>
          <ComposerFieldRow
            section
            size="md"
            icon={<ClockIcon class="size-4.5" />}
          >
            {date()}
          </ComposerFieldRow>
        </Show>
        <Switch>
          <Match when={!model.isOutOfOffice()}>
            <ComposerFieldRow
              section
              size="md"
              icon={<DescriptionIcon class="size-4.5" />}
            >
              <DesktopOptionalField
                field="description"
                compact
                resolveAppLink={props.resolveAppLink}
              />
            </ComposerFieldRow>
            <ComposerFieldRow
              section
              size="md"
              icon={<UsersIcon class="size-4.5" />}
            >
              <Show
                when={openGroups.guests}
                fallback={
                  <Summary
                    group="guests"
                    fullRow
                    title={
                      <span class="flex w-full min-w-0 items-center gap-2">
                        <ComposerGuestStack guests={model.guests.selected} />
                        <span class="min-w-0 truncate">
                          {model.guests.selected.length
                            ? model.guests.selected
                                .map(composerGuestName)
                                .join(', ')
                            : t('calendar.guestSummaryEmpty')}
                        </span>
                      </span>
                    }
                    detail={guestDetail()}
                    empty={model.guests.selected.length === 0}
                    onOpen={openGroup}
                  />
                }
              >
                <div
                  class="flex flex-col gap-2"
                  ref={(element) => (groupRegions.guests = element)}
                >
                  <ComposerGuestSelect initiallyOpen />
                  <Show when={model.showsGuestPolicy()}>
                    <ComposerGuestPermissions {...model.guestPolicy} />
                  </Show>
                </div>
              </Show>
            </ComposerFieldRow>
            <ComposerConference
              provider={model.capabilities()?.conferenceProvider}
              value={model.state().conference}
              original={controller.initialConferenceChoice()}
              existing={model.existingConference()}
              wide
              canKeepExisting={
                controller.initialConferenceChoice() === 'existing'
              }
              keepOrRemoveOnly={model.conferenceLocked()}
              onChange={(value) => controller.setField('conference', value)}
              disabled={model.fieldIsDisabled('conference')}
            />
            <ComposerFieldRow
              section
              size="md"
              icon={<LocationIcon class="size-4.5" />}
            >
              <DesktopOptionalField field="location" compact />
            </ComposerFieldRow>
          </Match>
          <Match when={model.isOutOfOffice()}>
            <ComposerFieldRow
              section
              size="md"
              icon={<CalendarIcon class="size-4.5" />}
            >
              <ComposerDecline />
            </ComposerFieldRow>
            <Show when={model.showsDeclineMessage()}>
              <ComposerFieldRow
                section
                size="md"
                icon={<DescriptionIcon class="size-4.5" />}
              >
                <ComposerDeclineMessage />
              </ComposerFieldRow>
            </Show>
          </Match>
        </Switch>
        <Show
          when={openGroups.calendar}
          fallback={
            <ComposerFieldRow
              section
              size="md"
              icon={<CalendarIcon class="size-4.5" />}
            >
              <Summary
                group="calendar"
                fullRow
                title={
                  <Show
                    when={model.showsCalendarChoice()}
                    fallback={calendarDetail()}
                  >
                    <span class="flex min-h-6 items-center gap-2">
                      <CalendarSwatch
                        color={
                          controller.selectedCalendarOption()?.color ??
                          DEFAULT_CALENDAR_SOURCE.color
                        }
                        class="rounded-sm"
                      />
                      {controller.selectedCalendarOption()?.label ??
                        t('calendar.chooseCalendar')}
                    </span>
                  </Show>
                }
                detail={model.showsCalendarChoice() ? calendarDetail() : ''}
                onOpen={openGroup}
              />
            </ComposerFieldRow>
          }
        >
          <div
            class="calendar-composer-sections flex flex-col"
            ref={(element) => (groupRegions.calendar = element)}
          >
            <Show when={model.showsCalendarChoice()}>
              <ComposerFieldRow
                section
                size="md"
                icon={<CalendarIcon class="size-4.5" />}
              >
                <ComposerCalendar size="md" />
              </ComposerFieldRow>
            </Show>
            <ComposerFieldRow
              section
              size="md"
              icon={<BellIcon class="size-4.5" />}
            >
              <ComposerReminderSelect />
            </ComposerFieldRow>
            <ComposerFieldRow
              section
              size="md"
              icon={<EyeIcon class="size-4.5" />}
            >
              <ComposerVisibility size="md" />
            </ComposerFieldRow>
            <ComposerFieldRow
              section
              size="md"
              icon={<BriefcaseIcon class="size-4.5" />}
            >
              <ComposerBusy />
            </ComposerFieldRow>
          </div>
        </Show>
      </div>
      <div class="px-6">
        <ComposerNotices />
        {props.children}
        <Show when={props.saveError}>
          {(error) => (
            <p role="alert" class="text-sm text-failure">
              {error()}
            </p>
          )}
        </Show>
      </div>
    </div>
  );
}
