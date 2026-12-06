import { t } from '@app/lib/i18n';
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
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { DEFAULT_CALENDAR_SOURCE } from '../../../types';
import { focusFirstControl } from '../../../utils/composer-focus';
import { CalendarSwatch } from '../../CalendarSwatch';
import { ComposerCalendar } from '../parts/ComposerCalendar';
import { ComposerConference } from '../parts/ComposerConference';
import { ComposerDecline } from '../parts/ComposerDecline';
import { ComposerDeclineMessage } from '../parts/ComposerDeclineMessage';
import type { ComposerDescription } from '../parts/ComposerDescription';
import { ComposerKind } from '../parts/ComposerKind';
import { ComposerNotices } from '../parts/ComposerNotices';
import { ComposerTitle } from '../parts/ComposerTitle';
import { ComposerVisibility } from '../parts/ComposerVisibility';
import { ComposerDateGroup } from '../rows/ComposerDateGroup';
import { ComposerGuestsGroup } from '../rows/ComposerGuestsGroup';
import { ComposerRow } from '../rows/ComposerRow';
import { ComposerSummary } from '../rows/ComposerSummary';
import { ComposerTextRow } from '../rows/ComposerTextRow';
import { useComposerSummaryText } from '../rows/composer-summary-text';
import { CalendarComposerIdentity } from './CalendarComposerIdentity';
import { ComposerBusy } from './ComposerBusy';
import { ComposerReminderSelect } from './ComposerReminderSelect';

type ComposerGroup = 'date' | 'guests' | 'calendar';

export function DesktopComposerFields(props: {
  pinned?: boolean;
  saveError?: string;
  resolveAppLink?: ComponentProps<typeof ComposerDescription>['resolveAppLink'];
  children?: JSX.Element;
}) {
  const model = useCalendarComposer();
  const controller = model.controller;
  // The field tree is mounted once for the entire composer session.
  const [openGroups, setOpenGroups] = createStore<
    Record<ComposerGroup, boolean>
  >({
    date: false,
    guests: false,
    calendar: false,
  });
  const groupRegions: Partial<Record<ComposerGroup, HTMLElement>> = {};
  let guestSummary: HTMLButtonElement | undefined;
  const openGroup = (group: ComposerGroup) => {
    setOpenGroups(group, true);
    if (group !== 'guests')
      queueMicrotask(() => {
        const region = groupRegions[group];
        if (region?.isConnected) focusFirstControl(region);
      });
  };
  const { dateTitle, dateDetail, guestDetail, calendarDetail } =
    useComposerSummaryText();
  const date = () =>
    openGroups.date ? (
      <div ref={(element) => (groupRegions.date = element)}>
        <ComposerDateGroup pinned={props.pinned} />
      </div>
    ) : (
      <ComposerSummary
        name="date"
        disabled={
          model.fieldIsDisabled('start') && model.fieldIsDisabled('end')
        }
        title={dateTitle()}
        detail={dateDetail()}
        onOpen={() => openGroup('date')}
      />
    );
  return (
    <div class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-6 pt-1 pb-3">
      <div class="flex flex-col gap-1">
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
      <div class="flex flex-col gap-3">
        <Show when={!model.isEdit()}>
          <ComposerRow icon={<ClockIcon class="size-4.5" />}>
            {date()}
          </ComposerRow>
        </Show>
        <Switch>
          <Match when={!model.isOutOfOffice()}>
            <ComposerRow icon={<DescriptionIcon class="size-4.5" />}>
              <ComposerTextRow
                field="description"
                resolveAppLink={props.resolveAppLink}
              />
            </ComposerRow>
            <ComposerRow icon={<UsersIcon class="size-4.5" />}>
              <Show
                when={openGroups.guests}
                fallback={
                  <ComposerSummary
                    ref={(element) => (guestSummary = element)}
                    name="guests"
                    disabled={model.formIsDisabled()}
                    title={
                      model.guests.selected.length
                        ? t('calendar.guestCount', {
                            count: model.guests.selected.length,
                          })
                        : t('calendar.guestSummaryEmpty')
                    }
                    detail={
                      model.guests.selected.length ? guestDetail() : undefined
                    }
                    empty={model.guests.selected.length === 0}
                    onOpen={() => openGroup('guests')}
                  />
                }
              >
                <ComposerGuestsGroup
                  onEmptyClose={(restoreFocus) => {
                    setOpenGroups('guests', false);
                    if (restoreFocus)
                      queueMicrotask(() =>
                        guestSummary?.focus({ preventScroll: true })
                      );
                  }}
                />
              </Show>
            </ComposerRow>
            <div>
              <ComposerConference
                provider={model.capabilities()?.conferenceProvider}
                macroEnabled={model.macroCallsEnabled()}
                value={model.state().conference}
                hasChoice={controller.conferenceHasChoice()}
                original={controller.initialConferenceChoice()}
                keepOrRemoveOnly={model.conferenceLocked()}
                existing={model.existingConference()}
                wide
                onChange={(value) => controller.setField('conference', value)}
                disabled={model.fieldIsDisabled('conference')}
              />
            </div>
            <ComposerRow icon={<LocationIcon class="size-4.5" />}>
              <ComposerTextRow field="location" />
            </ComposerRow>
          </Match>
          <Match when={model.isOutOfOffice()}>
            <ComposerRow icon={<CalendarIcon class="size-4.5" />}>
              <ComposerDecline />
            </ComposerRow>
            <Show when={model.showsDeclineMessage()}>
              <ComposerRow icon={<DescriptionIcon class="size-4.5" />}>
                <ComposerDeclineMessage />
              </ComposerRow>
            </Show>
          </Match>
        </Switch>
        <Show
          when={openGroups.calendar}
          fallback={
            <ComposerRow icon={<CalendarIcon class="size-4.5" />}>
              <ComposerSummary
                name="calendar"
                disabled={model.formIsDisabled()}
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
                detail={
                  model.showsCalendarChoice() ? calendarDetail() : undefined
                }
                onOpen={() => openGroup('calendar')}
              />
            </ComposerRow>
          }
        >
          <div
            class="flex flex-col gap-3"
            ref={(element) => (groupRegions.calendar = element)}
          >
            <Show when={model.showsCalendarChoice()}>
              <ComposerRow icon={<CalendarIcon class="size-4.5" />}>
                <ComposerCalendar />
              </ComposerRow>
            </Show>
            <ComposerRow icon={<BellIcon class="size-4.5" />}>
              <ComposerReminderSelect />
            </ComposerRow>
            <ComposerRow icon={<EyeIcon class="size-4.5" />}>
              <ComposerVisibility />
            </ComposerRow>
            <ComposerRow icon={<BriefcaseIcon class="size-4.5" />}>
              <ComposerBusy />
            </ComposerRow>
          </div>
        </Show>
      </div>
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
  );
}
