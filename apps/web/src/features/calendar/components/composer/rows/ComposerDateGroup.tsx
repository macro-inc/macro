import { t } from '@app/lib/i18n';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { parseLocalDate } from '@core/util/local-date';
import ArrowIcon from '@icon/system/regular/arrow-right.svg';
import { Popover } from '@kobalte/core/popover';
import { MenuLayer, ToggleSwitch } from '@ui';
import { Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';
import { useCalendarPreferences } from '../../../utils/preferences';
import { ComposerTimeZone } from '../parts/ComposerTimeZone';
import { ComposerRecurrence } from '../recurrence/ComposerRecurrence';
import { ComposerRangeFeedback } from '../when/ComposerRangeFeedback';
import { WhenDate } from '../when/WhenDate';
import { WhenMonth } from '../when/WhenMonth';
import { WhenTime } from '../when/WhenTime';

function DateControl(props: { endpoint: 'start' | 'end' }) {
  const model = useCalendarComposer();
  const [preferences] = useCalendarPreferences();
  const key = () => (props.endpoint === 'start' ? 'start-date' : 'end-date');
  let anchor: HTMLDivElement | undefined;
  return (
    <Popover
      open={model.when.state.active === key()}
      onOpenChange={(open) => {
        if (!open) model.when.close(key());
      }}
      anchorRef={() => anchor}
      placement="bottom-start"
      gutter={4}
    >
      <div ref={anchor}>
        <WhenDate endpoint={props.endpoint} desktop />
      </div>
      <Show when={model.when.state.active === key()}>
        <ScopedPortal scope="local">
          <MenuLayer>
            <Popover.Content
              class="menu-surface z-action-menu rounded-xl p-2 outline-none"
              onOpenAutoFocus={(event) => event.preventDefault()}
              onPointerDownOutside={closeMenuWithoutCreatingEvent}
            >
              <Popover.Title class="sr-only">
                {t('common.chooseDateRange')}
              </Popover.Title>
              <WhenMonth
                weekStartsOn={preferences.weekStartsOn}
                size="desktop"
                value={
                  parseLocalDate(model.state()[props.endpoint].slice(0, 10)) ??
                  new Date()
                }
                onChange={(date) => {
                  model.when.chooseDate(props.endpoint, date);
                  model.when.close(key());
                }}
              />
            </Popover.Content>
          </MenuLayer>
        </ScopedPortal>
      </Show>
    </Popover>
  );
}

export function ComposerDateGroup(props: { pinned?: boolean }) {
  const model = useCalendarComposer();
  const differentDay = () =>
    model.state().start.slice(0, 10) !== model.state().end.slice(0, 10);
  return (
    <div class="flex flex-col gap-2">
      <div
        class="flex min-h-8 items-center gap-2"
        classList={{ 'flex-wrap': props.pinned, 'flex-nowrap': !props.pinned }}
      >
        <DateControl endpoint="start" />
        <Show when={!model.state().allDay}>
          <WhenTime endpoint="start" compact />
        </Show>
        <ArrowIcon class="size-4 shrink-0 text-ink-muted" />
        <Show when={model.state().allDay || differentDay()}>
          <DateControl endpoint="end" />
        </Show>
        <Show when={!model.state().allDay}>
          <WhenTime endpoint="end" compact />
        </Show>
      </div>
      <div class="flex min-h-8 items-center gap-2">
        <ToggleSwitch
          size="compact"
          label={t('calendar.allDay')}
          labelClass="text-sm text-ink-muted"
          checked={model.state().allDay}
          disabled={model.fieldIsDisabled('allDay')}
          onChange={model.when.allDay}
        />
        <ComposerTimeZone size="md" />
      </div>
      <div class="flex">
        <ComposerRecurrence />
      </div>
      <ComposerRangeFeedback />
    </div>
  );
}
