import { formatLocale, t } from '@app/lib/i18n';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { sheetRowButtonClasses } from '@components/app/mobile/SheetRow';
import { formatLocalDate, parseLocalDate } from '@core/util/local-date';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import RepeatIcon from '@icon/system/regular/repeat.svg';
import { Button, Input, RadioGroup } from '@ui';
import { batch, createMemo, createSignal, For, Show } from 'solid-js';
import { PhoneMenu } from '../../../components/composer/phone-menu/PhoneMenu';
import { PhoneMenuChoice } from '../../../components/composer/phone-menu/PhoneMenuChoice';
import { PhoneMenuPage } from '../../../components/composer/phone-menu/PhoneMenuPage';
import { RECURRENCE_END_LABELS } from '../../../components/composer/recurrence/RecurrenceEnds';
import { RECURRENCE_FREQUENCIES } from '../../../components/composer/recurrence/RecurrenceFrequency';
import { WhenMonth } from '../../../components/composer/when/WhenMonth';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';
import { createCustomRecurrence } from '../../../primitives/create-custom-recurrence';
import { useCalendarPreferences } from '../../../utils/preferences';
import {
  isValidRecurrenceConfig,
  weekdayChoices,
} from '../../../utils/recurrence';

function CustomRepeatPage() {
  const [preferences] = useCalendarPreferences();
  const composer = useCalendarComposer();
  const menus = usePhoneComposerMenu();
  const seed =
    composer.controller
      .recurrencePresets()
      .find((preset) => preset.id === composer.controller.recurrenceChoice())
      ?.config ?? composer.controller.customConfig();
  const [value, setValue] = createSignal(seed);
  const [dateOpen, setDateOpen] = createSignal(false);
  const weekdays = createMemo(() => weekdayChoices(formatLocale()));
  const model = createCustomRecurrence({
    get value() {
      return value();
    },
    get start() {
      return composer.controller.startForRecurrence();
    },
    get allDay() {
      return composer.state().allDay;
    },
    describe: composer.controller.describeRecurrence,
    get disabled() {
      return composer.fieldIsDisabled('recurrence');
    },
    onChange: setValue,
  });
  const back = () => menus.when.open('repeat');
  const done = () => {
    if (model.input.disabled || !isValidRecurrenceConfig(value())) return;
    batch(() => {
      composer.controller.changeRecurrenceChoice('custom');
      composer.controller.setCustomConfig(value());
    });
    back();
  };
  return (
    <PhoneMenuPage
      title={t('calendar.customRepeat')}
      back={back}
      done={done}
      doneDisabled={model.input.disabled || !isValidRecurrenceConfig(value())}
    >
      <p class="px-4 text-sm text-ink-muted">{model.description()}</p>
      <SheetGroup>
        <label class="flex min-h-11 items-center justify-between gap-3 px-3 text-base">
          <span>{t('calendar.repeatEvery')}</span>
          <Input
            variant="value"
            type="number"
            min="1"
            class="w-20"
            aria-label={t('calendar.repeatInterval')}
            value={value().interval}
            onInput={(event) =>
              model.interval(event.currentTarget.valueAsNumber)
            }
          />
        </label>
      </SheetGroup>
      <SheetGroup>
        <For each={RECURRENCE_FREQUENCIES}>
          {(frequency) => (
            <PhoneMenuChoice
              label={t(frequency.label, { count: value().interval })}
              selected={value().frequency === frequency.value}
              onChoose={() => model.frequency(frequency.value)}
            />
          )}
        </For>
      </SheetGroup>
      <Show when={value().frequency === 'WEEKLY'}>
        <SheetGroup class="grid grid-cols-7 gap-1">
          <For each={weekdays()}>
            {(day) => (
              <Button
                variant="value"
                size="lg"
                class={sheetRowButtonClasses('px-0')}
                aria-label={day.label}
                aria-pressed={value().byDay.includes(day.code)}
                onClick={() => model.toggleDay(day.code)}
              >
                {day.shortLabel}
              </Button>
            )}
          </For>
        </SheetGroup>
      </Show>
      <SheetGroup class="flex flex-col gap-1">
        <RadioGroup
          aria-label={t('calendar.recurrenceEnds')}
          value={value().ends.kind}
          onChange={model.ends}
        >
          <For each={Object.entries(RECURRENCE_END_LABELS)}>
            {([kind, label]) => (
              <RadioGroup.Item value={kind} class="min-h-11 px-3 text-base">
                <RadioGroup.ItemControl />
                <RadioGroup.ItemLabel>{t(label)}</RadioGroup.ItemLabel>
              </RadioGroup.Item>
            )}
          </For>
        </RadioGroup>
        <Show when={value().ends.kind === 'after'}>
          <Input
            variant="value"
            type="number"
            min="1"
            aria-label={t('calendar.recurrenceEndCount')}
            value={model.count()}
            onInput={(event) =>
              model.afterCount(event.currentTarget.valueAsNumber)
            }
          />
        </Show>
        <Show when={value().ends.kind === 'on'}>
          <Button
            variant="value"
            class={sheetRowButtonClasses()}
            size="lg"
            aria-label={t('calendar.recurrenceEndDate')}
            aria-expanded={dateOpen()}
            onClick={() => setDateOpen((open) => !open)}
          >
            {model.endDate()}
          </Button>
          <Show when={dateOpen()}>
            <WhenMonth
              weekStartsOn={preferences.weekStartsOn}
              size="phone"
              value={parseLocalDate(model.endDate()) ?? model.input.start}
              minimum={parseLocalDate(formatLocalDate(model.input.start))}
              onChange={(date) => {
                model.onDate(formatLocalDate(date));
                setDateOpen(false);
              }}
            />
          </Show>
        </Show>
      </SheetGroup>
    </PhoneMenuPage>
  );
}

export function MobileComposerRecurrence() {
  const model = useCalendarComposer();
  const menus = usePhoneComposerMenu();
  const disabled = () => model.fieldIsDisabled('recurrence');
  return (
    <>
      <PhoneMenu
        menu="repeat"
        title={t('calendar.composerRepeats')}
        value={model.controller.selectedRecurrenceOption().label}
        icon={<RepeatIcon class="size-4" />}
        disabled={disabled()}
      >
        <SheetGroup>
          <For
            each={model.controller
              .recurrenceOptions()
              .filter((option) => option.value !== 'custom')}
          >
            {(option) => (
              <PhoneMenuChoice
                label={option.label}
                selected={model.controller.recurrenceChoice() === option.value}
                onChoose={() => {
                  model.controller.changeRecurrenceChoice(option.value);
                  menus.close();
                }}
              />
            )}
          </For>
          <PhoneMenuChoice
            label={t('calendar.customRepeat')}
            selected={model.controller.recurrenceChoice() === 'custom'}
            // A row that opens a further page, as the app's settings rows do.
            status={<CaretRightIcon class="size-4 text-ink-extra-muted" />}
            onChoose={() => menus.when.open('custom-repeat')}
          />
        </SheetGroup>
      </PhoneMenu>
      <Show when={menus.when.state.active === 'custom-repeat' && !disabled()}>
        <CustomRepeatPage />
      </Show>
    </>
  );
}
