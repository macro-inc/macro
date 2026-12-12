import {
  timezoneOptions,
  timezoneOptionsWithCurrent,
} from '@app/components/timezone-select/timezone-options';
import {
  prepareTimeZoneSearch,
  searchTimeZones,
} from '@app/components/timezone-select/timezone-search';
import { createDeviceTimeZone } from '@app/features/calendar-time-zone/device-time-zone';
import { formatLocale, t } from '@app/lib/i18n';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import GlobeIcon from '@icon/system/regular/globe.svg';
import { createMemo, createSignal } from 'solid-js';
import { Virtualizer } from 'virtua/solid';
import { PhoneMenu } from '../../../components/composer/phone-menu/PhoneMenu';
import { PhoneMenuChoice } from '../../../components/composer/phone-menu/PhoneMenuChoice';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';
import { useCalendarTimeZoneSettingFlag } from '../../../hooks/use-calendar-ui-flag';
import { composerTimeZoneLabel } from '../../../primitives/composer-time-zone';

function TimeZoneChoices() {
  const model = useCalendarComposer();
  const menus = usePhoneComposerMenu();
  const [search, setSearch] = createSignal('');
  const options = createMemo(() =>
    timezoneOptionsWithCurrent(
      timezoneOptions(undefined, formatLocale()),
      model.timeZone()
    )
  );
  const filtered = createMemo(() =>
    searchTimeZones(options(), search(), { current: model.timeZone() })
  );
  prepareTimeZoneSearch();
  return (
    <>
      {/* As the calendar's own time zone sheet: the shared phone search over
          the zones, virtualized in their own scroller. */}
      <PickerSheet.Search
        label={t('calendar.composerTimeZone')}
        value={search()}
        onValueChange={setSearch}
      />
      <div class="h-[min(55dvh,22rem)] overflow-y-auto overscroll-contain px-2 scrollbar-hidden">
        <Virtualizer data={filtered()} itemSize={60}>
          {(option) => (
            <PhoneMenuChoice
              label={option.label}
              detail={option.shortName}
              selected={option.value === model.timeZone()}
              onChoose={() => {
                model.setTimeZone(option.value);
                menus.close();
              }}
            />
          )}
        </Virtualizer>
      </div>
    </>
  );
}

export function MobileComposerTimeZone() {
  const model = useCalendarComposer();
  const namesPlace = useCalendarTimeZoneSettingFlag();
  const deviceZone = createDeviceTimeZone();
  const label = () =>
    composerTimeZoneLabel(model.timeZone(), deviceZone(), namesPlace());
  return (
    <PhoneMenu
      menu="time-zone"
      title={t('calendar.composerTimeZone')}
      value={label()}
      icon={<GlobeIcon class="size-4" />}
      disabled={model.timeZoneIsDisabled()}
      flush
    >
      <TimeZoneChoices />
    </PhoneMenu>
  );
}
