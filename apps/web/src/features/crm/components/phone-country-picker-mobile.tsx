import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { selectTriggerClasses } from '@ui';
import { createMemo, createSignal, Show } from 'solid-js';
import { Virtualizer } from 'virtua/solid';
import {
  filterPhoneCountries,
  type PhoneCountryCode,
  type PhoneCountryOption,
} from '../core/phone';

const TOUCH_ITEM_HEIGHT = 48;

/**
 * Touch searchable country calling-code picker stacked in the shared
 * `PickerSheet`, matching the other Record details pickers on phones.
 */
export function PhoneCountryPickerMobile(props: {
  country: PhoneCountryCode;
  countries: readonly PhoneCountryOption[];
  open: boolean;
  disabled?: boolean;
  onOpenChange(open: boolean): void;
  onSelect(country: PhoneCountryCode): void;
  onContentRef?(element: HTMLElement | undefined): void;
  onReturnFocus(): void;
}) {
  const [search, setSearch] = createSignal('');
  const filtered = createMemo(() =>
    filterPhoneCountries(props.countries, search())
  );
  const selected = createMemo(
    () =>
      props.countries.find((option) => option.country === props.country) ??
      props.countries[0]
  );

  const close = () => {
    setSearch('');
    props.onOpenChange(false);
  };

  return (
    <>
      <button
        type="button"
        disabled={props.disabled}
        aria-label={t('crm.phoneCountryValue', {
          country: selected().name,
          code: selected().dialCode,
        })}
        aria-haspopup="dialog"
        aria-expanded={props.open}
        data-expanded={props.open ? '' : undefined}
        class={selectTriggerClasses(
          'group h-9 w-auto shrink-0 gap-1 rounded-lg px-2.5 text-sm text-ink tabular-nums'
        )}
        onPointerDown={(event) => event.preventDefault()}
        onMouseDown={(event) => event.preventDefault()}
        onClick={() => props.onOpenChange(true)}
      >
        <span>{selected().dialCode}</span>
        <CaretDownIcon class="size-3 shrink-0 text-ink-extra-muted transition-transform group-data-expanded:rotate-180" />
      </button>

      <PickerSheet.Root
        open={props.open && !props.disabled}
        onCancel={close}
        surfaceRef={props.onContentRef}
      >
        <MobileDrawer.Title class="px-6 pt-4 pb-3 text-lg font-semibold">
          {t('crm.phoneCountry')}
        </MobileDrawer.Title>
        <PickerSheet.Search
          label={t('crm.searchCountries')}
          value={search()}
          onValueChange={setSearch}
        />
        <PickerSheet.Body>
          <div
            role="listbox"
            aria-label={t('crm.phoneCountry')}
            class="min-h-0 flex-1 overflow-y-auto overscroll-contain px-2 pb-[var(--safe-bottom,0px)]"
          >
            <Show
              when={filtered().length > 0}
              fallback={
                <div class="px-4 py-6 text-center text-sm text-ink-muted">
                  {t('crm.noMatchingCountries', { query: search() })}
                </div>
              }
            >
              <Virtualizer data={filtered()} itemSize={TOUCH_ITEM_HEIGHT}>
                {(option) => (
                  <MobileDrawer.Item
                    role="option"
                    aria-selected={option.country === props.country}
                    class="aria-selected:bg-ink/8"
                    onPointerDown={(event: PointerEvent) =>
                      event.preventDefault()
                    }
                    onMouseDown={(event: MouseEvent) => event.preventDefault()}
                    onClick={() => {
                      props.onSelect(option.country);
                      close();
                      props.onReturnFocus();
                    }}
                  >
                    <span class="min-w-0 flex-1 truncate">{option.name}</span>
                    <span class="shrink-0 text-ink-muted tabular-nums">
                      {option.dialCode}
                    </span>
                    <Show when={option.country === props.country}>
                      <CheckIcon class="size-4 shrink-0 text-ink" />
                    </Show>
                  </MobileDrawer.Item>
                )}
              </Virtualizer>
            </Show>
          </div>
        </PickerSheet.Body>
      </PickerSheet.Root>
    </>
  );
}
