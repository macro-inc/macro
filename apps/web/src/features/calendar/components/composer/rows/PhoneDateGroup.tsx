import { splitLocalDateTime } from '@app/components/date-time-range/time-options';
import { formatLocale, t } from '@app/lib/i18n';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { SheetRow } from '@components/app/mobile/SheetRow';
import { formatLocalDate, parseLocalDate } from '@core/util/local-date';
import ArrowIcon from '@icon/system/regular/arrow-right.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import { ToggleSwitch } from '@ui';
import {
  type Accessor,
  createEffect,
  createSignal,
  createUniqueId,
  For,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { whenSummary } from '../../../core/when-summary';
import { useCalendarTimeZoneSettingFlag } from '../../../hooks/use-calendar-ui-flag';
import { composerTimeZoneLabel } from '../../../primitives/composer-time-zone';
import { revealWhenPicker } from '../../../primitives/reveal-when-picker';
import { focusFirstControl } from '../../../utils/composer-focus';
import { useCalendarPreferences } from '../../../utils/preferences';
import { MobileComposerRecurrence } from '../../../views/composer/mobile/MobileComposerRecurrence';
import { MobileComposerTimeZone } from '../../../views/composer/mobile/MobileComposerTimeZone';
import {
  PhoneTimePill,
  PhoneTimeWheels,
} from '../../../views/composer/mobile/PhoneTime';
import { ComposerRangeFeedback } from '../when/ComposerRangeFeedback';
import { WhenDate } from '../when/WhenDate';
import { WhenMonth } from '../when/WhenMonth';
import { ComposerSummary } from './ComposerSummary';

export function PhoneDateGroup(props: {
  scrollElement: Accessor<HTMLElement | undefined>;
}) {
  const [preferences] = useCalendarPreferences();
  const model = useCalendarComposer();
  const namesPlace = useCalendarTimeZoneSettingFlag();
  const when = model.when;
  const [open, setOpen] = createSignal(false);
  const startId = createUniqueId();
  const endId = createUniqueId();
  const [startMount, setStartMount] = createSignal<HTMLDivElement>();
  const [endMount, setEndMount] = createSignal<HTMLDivElement>();
  let group: HTMLDivElement | undefined;
  let startRow: HTMLDivElement | undefined;
  let endRow: HTMLDivElement | undefined;
  const datePart = (endpoint: 'start' | 'end') =>
    splitLocalDateTime(model.state()[endpoint]).date;
  const inlineStart = () =>
    !model.fieldIsDisabled('start') &&
    (when.state.active === 'start-date' || when.state.active === 'start-time');
  const inlineEnd = () =>
    !model.fieldIsDisabled('end') &&
    (when.state.active === 'end-date' || when.state.active === 'end-time');
  let frame: number | undefined;
  const reveal = () => {
    if (frame !== undefined) cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      frame = undefined;
      const row = inlineStart() || model.state().allDay ? startRow : endRow;
      const picker = inlineStart() ? startMount() : endMount();
      if (row && picker) revealWhenPicker(props.scrollElement(), row, picker);
    });
  };
  createEffect(on(() => when.state.active, reveal));
  onCleanup(() => {
    if (frame !== undefined) cancelAnimationFrame(frame);
  });
  const outside = (event: PointerEvent) => {
    if (!(event.target instanceof Element)) return;
    const timeIsOpen =
      when.state.active === 'start-time' || when.state.active === 'end-time';
    const inTimeControl =
      group?.contains(event.target) &&
      event.target.closest(
        '[data-phone-time-control], [data-phone-time-wheels]'
      );
    if (timeIsOpen && !inTimeControl) when.close();
    else if (
      group &&
      !group.contains(event.target) &&
      (inlineStart() || inlineEnd())
    )
      when.close();
  };
  document.addEventListener('pointerdown', outside);
  onCleanup(() => document.removeEventListener('pointerdown', outside));
  const closeOnEscape = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || (!inlineStart() && !inlineEnd())) return;
    const endpoint = inlineStart() ? 'start' : 'end';
    const control = when.state.active?.endsWith('-date')
      ? 'data-composer-date'
      : 'data-phone-time-control';
    event.preventDefault();
    event.stopPropagation();
    when.close();
    group
      ?.querySelector<HTMLButtonElement>(`[${control}="${endpoint}"]`)
      ?.focus({ preventScroll: true });
  };
  return (
    <div ref={group} data-phone-when="" onKeyDown={closeOnEscape}>
      <SheetGroup>
        <Show
          when={open()}
          fallback={
            <SheetRow icon={<ClockIcon class="size-[18px]" />}>
              <ComposerSummary
                name="date"
                title={whenSummary(
                  model.state().start,
                  model.state().end,
                  model.state().allDay,
                  model.range.timeFormat ?? '12-hour',
                  formatLocale(),
                  ', '
                )}
                detail={[
                  model.state().allDay
                    ? undefined
                    : composerTimeZoneLabel(model.timeZone(), namesPlace()),
                  model.controller.selectedRecurrenceOption().label,
                ]
                  .filter(Boolean)
                  .join(', ')}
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
          <SheetRow icon={<ClockIcon class="size-[18px]" />}>
            <div class="flex min-h-11 flex-wrap items-center gap-2 py-1">
              <WhenDate endpoint="start" desktop />
              <Show when={!model.state().allDay}>
                <PhoneTimePill endpoint="start" controls={startId} />
              </Show>
              <ArrowIcon class="size-4 shrink-0 text-ink-muted" />
              <WhenDate endpoint="end" desktop />
              <Show when={!model.state().allDay}>
                <PhoneTimePill endpoint="end" controls={endId} />
              </Show>
            </div>
          </SheetRow>
          <For each={['start', 'end'] as const}>
            {(endpoint) => (
              <div
                ref={(element) => {
                  if (endpoint === 'start') startRow = element;
                  else endRow = element;
                }}
              >
                <Show when={endpoint === 'start' ? inlineStart() : inlineEnd()}>
                  <div
                    ref={endpoint === 'start' ? setStartMount : setEndMount}
                    id={endpoint === 'start' ? startId : endId}
                    data-when-inline={endpoint}
                  >
                    <Show when={when.state.active === `${endpoint}-date`}>
                      <div class="pb-2 pl-[42px] pr-3">
                        <WhenMonth
                          weekStartsOn={preferences.weekStartsOn}
                          size="phone"
                          value={
                            parseLocalDate(datePart(endpoint)) ?? new Date()
                          }
                          end={
                            endpoint === 'start'
                              ? parseLocalDate(datePart('end'))
                              : undefined
                          }
                          range={
                            endpoint === 'start' &&
                            model.state().allDay &&
                            !model.range.endDisabled
                          }
                          minimum={
                            endpoint === 'end'
                              ? parseLocalDate(datePart('start'))
                              : undefined
                          }
                          disabled={
                            endpoint === 'start'
                              ? model.range.startDisabled
                              : model.range.endDisabled
                          }
                          onChange={(date, end) => {
                            if (endpoint === 'start' && end)
                              when.range(
                                formatLocalDate(date),
                                formatLocalDate(end)
                              );
                            else when.chooseDate(endpoint, date);
                            when.close();
                          }}
                        />
                      </div>
                    </Show>
                    <Show
                      when={
                        when.state.active === `${endpoint}-time` &&
                        !model.state().allDay
                      }
                    >
                      <PhoneTimeWheels endpoint={endpoint} />
                    </Show>
                  </div>
                </Show>
              </div>
            )}
          </For>
          <SheetRow>
            <ToggleSwitch
              size="lg"
              class="min-h-11 w-full flex-row-reverse justify-between"
              label={t('calendar.allDay')}
              labelClass="text-base text-ink"
              checked={model.state().allDay}
              disabled={model.fieldIsDisabled('allDay')}
              onChange={when.allDay}
            />
          </SheetRow>
          <Show when={!model.state().allDay}>
            <MobileComposerTimeZone />
          </Show>
          <MobileComposerRecurrence />
          <div class="px-3">
            <ComposerRangeFeedback />
          </div>
        </Show>
      </SheetGroup>
    </div>
  );
}
