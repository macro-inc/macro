import {
  shortTimeZoneLabel,
  timezoneOptions,
  timezoneOptionsWithCurrent,
} from '@app/components/timezone-select/timezone-options';
import { PhoneMenuChoice } from '@app/features/calendar/components/composer/phone-menu/PhoneMenuChoice';
import { formatLocale, t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import CaretRight from '@icon/system/regular/caret-right.svg';
import { Button, Input } from '@ui';
import { cn } from '@ui/utils/classname';
import { createMemo, createSignal } from 'solid-js';
import { Virtualizer } from 'virtua/solid';
import { timeZonePlace } from '../core/time-zone';

function TimeZoneChoices(props: {
  value: string;
  onPick: (zone: string) => void;
}) {
  const [search, setSearch] = createSignal('');
  const options = createMemo(() =>
    timezoneOptionsWithCurrent(
      timezoneOptions(undefined, formatLocale()),
      props.value
    )
  );
  const filtered = createMemo(() => {
    const query = search().trim().toLowerCase();
    return options().filter((option) =>
      `${option.label} ${option.value} ${option.shortName ?? ''}`
        .toLowerCase()
        .includes(query)
    );
  });
  return (
    <>
      <div class="px-4 pb-2">
        <Input
          variant="value"
          aria-label={t('calendar.timeZone')}
          placeholder={t('common.search')}
          value={search()}
          onInput={(event) => setSearch(event.currentTarget.value)}
        />
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto overscroll-contain px-2 pb-[var(--safe-bottom,0px)]">
        <Virtualizer data={filtered()} itemSize={60}>
          {(option) => (
            <PhoneMenuChoice
              label={option.label}
              detail={option.shortName}
              selected={option.value === props.value}
              onChoose={() => props.onPick(option.value)}
            />
          )}
        </Virtualizer>
      </div>
    </>
  );
}

/** The searchable zone list on touch: picking a zone applies it and closes. */
export function TimeZonePickerSheet(props: {
  open: boolean;
  value: string;
  onCancel: () => void;
  onPick: (zone: string) => void;
}) {
  return (
    <PickerSheet.Root open={props.open} onCancel={props.onCancel}>
      <MobileDrawer.Title class="px-6 pt-4 pb-3 text-lg font-semibold">
        {t('calendar.timeZone')}
      </MobileDrawer.Title>
      <PickerSheet.Body>
        <TimeZoneChoices value={props.value} onPick={props.onPick} />
      </PickerSheet.Body>
    </PickerSheet.Root>
  );
}

/** A zone's value on a touch settings row, opening the zone list. */
export function TimeZonePickerButton(props: {
  value: string;
  disabled?: boolean;
  class?: string;
  onPick: (zone: string) => void;
}) {
  const [open, setOpen] = createSignal(false);
  return (
    <>
      <Button
        variant="ghost"
        size="md"
        class={cn(
          'min-w-0 max-w-full justify-end gap-1 font-normal text-ink-muted',
          props.class
        )}
        aria-label={t('calendar.timeZone')}
        disabled={props.disabled}
        onClick={() => setOpen(true)}
      >
        <span class="truncate">{timeZonePlace(props.value)}</span>
        <span class="shrink-0 text-ink-extra-muted">
          {shortTimeZoneLabel(props.value, formatLocale())}
        </span>
        <CaretRight class="size-4 shrink-0" />
      </Button>
      <TimeZonePickerSheet
        open={open()}
        value={props.value}
        onCancel={() => setOpen(false)}
        onPick={(zone) => {
          setOpen(false);
          props.onPick(zone);
        }}
      />
    </>
  );
}
