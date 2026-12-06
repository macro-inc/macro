import { t } from '@app/lib/i18n';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { SheetRow } from '@components/app/mobile/SheetRow';
import BellIcon from '@icon/system/regular/bell-simple.svg';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import EyeIcon from '@icon/system/regular/eye.svg';
import BriefcaseIcon from '@macro-inc/entity-icons/svg/briefcase.svg';
import { createSignal, For, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';
import { createComposerReminders } from '../../../primitives/create-composer-reminders';
import { DEFAULT_CALENDAR_SOURCE } from '../../../types';
import { focusFirstControl } from '../../../utils/composer-focus';
import { formatReminderOffset } from '../../../utils/event-reminders';
import { CalendarSwatch } from '../../CalendarSwatch';
import { ComposerCustomReminder } from '../parts/ComposerCustomReminder';
import { PhoneMenu } from '../phone-menu/PhoneMenu';
import { PhoneMenuChoice } from '../phone-menu/PhoneMenuChoice';
import { ComposerSummary } from './ComposerSummary';
import { useComposerSummaryText } from './composer-summary-text';

export function PhoneCalendarGroup() {
  const model = useCalendarComposer();
  const summary = useComposerSummaryText();
  const menus = usePhoneComposerMenu();
  const [open, setOpen] = createSignal(false);
  const [customReminder, setCustomReminder] = createSignal(false);
  let group: HTMLDivElement | undefined;
  const controller = model.controller;
  const reminders = createComposerReminders({
    get minutes() {
      return controller.reminderMinutes();
    },
    get canAdd() {
      return controller.canAddReminder();
    },
    get preservedCount() {
      return controller.preservedReminderCount();
    },
    get disabled() {
      return model.fieldIsDisabled('reminders');
    },
    onChange: controller.setReminderMinutes,
  });
  const minutes = () => controller.reminderMinutes();
  const reminderLabel = () =>
    minutes().length
      ? minutes().map(formatReminderOffset).join(', ')
      : t('calendar.addReminder');
  const visibilityChoices = () =>
    [
      { value: 'default', label: t('calendar.visibilityDefault') },
      { value: 'public', label: t('calendar.visibilityPublic') },
      { value: 'private', label: t('calendar.visibilityPrivate') },
    ] as const;
  const visibility = () =>
    model.visibility() === 'confidential' ? 'private' : model.visibility();
  const visibilityLabel = () =>
    visibilityChoices().find((choice) => choice.value === visibility())
      ?.label ?? t('calendar.visibility');
  const busyLabel = () =>
    model.transparency() === 'transparent'
      ? t('calendar.free')
      : t('calendar.busy');
  const groups = () => [
    ...new Set(
      controller.calendarOptions().map((calendar) => calendar.accountLabel)
    ),
  ];
  return (
    <div ref={group}>
      <SheetGroup>
        <Show
          when={open()}
          fallback={
            <SheetRow icon={<CalendarIcon class="size-4" />}>
              <ComposerSummary
                name="calendar"
                disabled={model.formIsDisabled()}
                title={
                  <span class="flex items-center gap-2">
                    <CalendarSwatch
                      color={
                        controller.selectedCalendarOption()?.color ??
                        DEFAULT_CALENDAR_SOURCE.color
                      }
                    />
                    {controller.selectedCalendarOption()?.label ??
                      t('calendar.chooseCalendar')}
                  </span>
                }
                detail={summary.calendarDetail()}
                onOpen={() => {
                  setOpen(true);
                  queueMicrotask(() => {
                    if (group?.isConnected) focusFirstControl(group);
                  });
                }}
              />
            </SheetRow>
          }
        >
          <PhoneMenu
            menu="calendar"
            title={t('calendar.composerCalendar')}
            icon={<CalendarIcon class="size-4" />}
            value={
              <span class="flex items-center gap-2">
                <CalendarSwatch
                  color={
                    controller.selectedCalendarOption()?.color ??
                    DEFAULT_CALENDAR_SOURCE.color
                  }
                />
                {controller.selectedCalendarOption()?.label ??
                  t('calendar.chooseCalendar')}
              </span>
            }
            disabled={model.isEdit() || model.fieldIsDisabled('calendar')}
          >
            <For each={groups()}>
              {(group) => (
                <div>
                  <Show when={menus.pattern('calendar') === 'page' && group}>
                    <h3 class="px-3 py-2 text-xs text-ink-muted">{group}</h3>
                  </Show>
                  <For
                    each={controller
                      .calendarOptions()
                      .filter((calendar) => calendar.accountLabel === group)}
                  >
                    {(calendar) => (
                      <PhoneMenuChoice
                        label={calendar.name ?? calendar.label}
                        icon={<CalendarSwatch color={calendar.color} />}
                        selected={
                          calendar.id === controller.effectiveCalendarId()
                        }
                        onChoose={() => {
                          controller.setField('calendarId', calendar.id);
                          menus.close();
                        }}
                      />
                    )}
                  </For>
                </div>
              )}
            </For>
          </PhoneMenu>
          <PhoneMenu
            menu="reminders"
            title={t('calendar.reminder')}
            icon={<BellIcon class="size-4" />}
            value={reminderLabel()}
            placeholder={minutes().length === 0}
            disabled={model.fieldIsDisabled('reminders')}
            done={menus.close}
          >
            <For each={reminders.offsets()}>
              {(offset) => (
                <PhoneMenuChoice
                  label={formatReminderOffset(offset)}
                  selected={minutes().includes(offset)}
                  disabled={
                    !minutes().includes(offset) && !controller.canAddReminder()
                  }
                  onChoose={() => {
                    const index = minutes().indexOf(offset);
                    if (index < 0) reminders.add(offset);
                    else reminders.remove(index);
                  }}
                />
              )}
            </For>
            <Show
              when={customReminder()}
              fallback={
                <PhoneMenuChoice
                  label={t('calendar.customReminder')}
                  disabled={!controller.canAddReminder()}
                  onChoose={() => setCustomReminder(true)}
                />
              }
            >
              <ComposerCustomReminder
                disabled={
                  model.fieldIsDisabled('reminders') ||
                  !controller.canAddReminder()
                }
                onAdd={(offset) => {
                  reminders.add(offset);
                  setCustomReminder(false);
                }}
              />
            </Show>
            <Show when={controller.preservedReminderCount() > 0}>
              <p class="px-3 pb-2 text-xs text-ink-muted">
                {t('calendar.otherNotificationsPreserved', {
                  count: controller.preservedReminderCount(),
                })}
              </p>
            </Show>
          </PhoneMenu>
          <PhoneMenu
            menu="visibility"
            title={t('calendar.visibility')}
            icon={<EyeIcon class="size-4" />}
            value={
              model.options.visibilityReadOnlyReason
                ? t('calendar.visibility')
                : visibilityLabel()
            }
            disabled={model.visibilityIsDisabled()}
          >
            <For each={visibilityChoices()}>
              {(choice) => (
                <PhoneMenuChoice
                  label={choice.label}
                  selected={choice.value === visibility()}
                  onChoose={() => {
                    model.setVisibility(choice.value);
                    menus.close();
                  }}
                />
              )}
            </For>
          </PhoneMenu>
          <PhoneMenu
            menu="busy"
            title={t('calendar.availability')}
            icon={<BriefcaseIcon class="size-4" />}
            value={busyLabel()}
            disabled={model.transparencyIsDisabled()}
          >
            <For
              each={
                [
                  { value: 'opaque', label: t('calendar.busy') },
                  { value: 'transparent', label: t('calendar.free') },
                ] as const
              }
            >
              {(choice) => (
                <PhoneMenuChoice
                  label={choice.label}
                  selected={(model.transparency() ?? 'opaque') === choice.value}
                  onChoose={() => {
                    model.setTransparency(choice.value);
                    menus.close();
                  }}
                />
              )}
            </For>
          </PhoneMenu>
        </Show>
      </SheetGroup>
    </div>
  );
}
