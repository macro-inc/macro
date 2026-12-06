import { formatLocale, t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { whenSummary } from '../../../core/when-summary';
import { useCalendarTimeZoneSettingFlag } from '../../../hooks/use-calendar-ui-flag';
import { composerTimeZoneLabel } from '../../../primitives/composer-time-zone';
import { formatReminderList } from '../../../utils/event-reminders';

function summaryDetails(...parts: (string | undefined)[]) {
  return parts.filter((part) => part !== undefined && part !== '').join(', ');
}

function continuingLabel(label: string) {
  return label.charAt(0).toLocaleLowerCase(formatLocale()) + label.slice(1);
}

/** The text of the closed date, guests, and calendar summaries, shared by the
 * desktop and phone composers so both read the same. */
export function useComposerSummaryText() {
  const model = useCalendarComposer();
  const namesPlace = useCalendarTimeZoneSettingFlag();
  const controller = model.controller;
  return {
    dateTitle: () =>
      whenSummary(
        model.state().start,
        model.state().end,
        model.state().allDay,
        model.range.timeFormat ?? '12-hour',
        formatLocale(),
        ', '
      ),
    dateDetail: () => {
      const zone = model.state().allDay
        ? undefined
        : composerTimeZoneLabel(
            model.timeZone(),
            namesPlace(),
            model.state().start
          );
      const repeat = controller.selectedRecurrenceOption().label;
      return summaryDetails(zone, zone ? continuingLabel(repeat) : repeat);
    },
    guestDetail: () =>
      summaryDetails(
        model.guestPolicy.value.canModify
          ? t('calendar.modifyEvent')
          : undefined,
        model.guestPolicy.value.canInviteOthers
          ? t('calendar.canInviteOthers')
          : undefined,
        model.guestPolicy.value.canSeeOtherGuests
          ? t('calendar.seeGuestList')
          : undefined
      ),
    calendarDetail: () =>
      summaryDetails(
        controller.reminderMinutes().length
          ? formatReminderList(controller.reminderMinutes())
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
      ),
    /** A saved event's closed calendar group, one item per setting. */
    calendarItems: () => ({
      reminders: {
        label: controller.reminderMinutes().length
          ? formatReminderList(controller.reminderMinutes())
          : t('calendar.addReminder'),
        isDefault: sameMinutes(
          controller.reminderMinutes(),
          controller.defaultReminderMinutes()
        ),
      },
      showAs: {
        label:
          model.transparency() === 'transparent'
            ? t('calendar.free')
            : t('calendar.busy'),
        isDefault: model.transparency() !== 'transparent',
      },
      visibility: {
        label: match(model.visibility())
          .with('private', 'confidential', () =>
            t('calendar.visibilityPrivate')
          )
          .with('public', () => t('calendar.visibilityPublic'))
          .otherwise(() => t('calendar.visibilityDefault')),
        isDefault: !['private', 'confidential', 'public'].includes(
          model.visibility() ?? 'default'
        ),
      },
    }),
  };
}

function sameMinutes(a: readonly number[], b: readonly number[]) {
  const sorted = (minutes: readonly number[]) =>
    [...minutes].sort((x, y) => x - y).join(',');
  return sorted(a) === sorted(b);
}
