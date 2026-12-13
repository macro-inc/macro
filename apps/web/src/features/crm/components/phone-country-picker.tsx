import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import type { PhoneCountryCode, PhoneCountryOption } from '../core/phone';
import { PhoneCountryPickerDesktop } from './phone-country-picker-desktop';
import { PhoneCountryPickerMobile } from './phone-country-picker-mobile';

/**
 * Phone country calling-code picker: a searchable combobox popover on desktop
 * and a stacked `PickerSheet` on touch.
 */
export function PhoneCountryPicker(props: {
  country: PhoneCountryCode;
  countries: readonly PhoneCountryOption[];
  open: boolean;
  disabled?: boolean;
  onOpenChange(open: boolean): void;
  onSelect(country: PhoneCountryCode): void;
  onContentRef?(element: HTMLElement | undefined): void;
  onReturnFocus(): void;
}) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={
        <PhoneCountryPickerDesktop
          country={props.country}
          countries={props.countries}
          open={props.open}
          disabled={props.disabled}
          onOpenChange={props.onOpenChange}
          onSelect={props.onSelect}
          onContentRef={props.onContentRef}
          onReturnFocus={props.onReturnFocus}
        />
      }
    >
      <PhoneCountryPickerMobile
        country={props.country}
        countries={props.countries}
        open={props.open}
        disabled={props.disabled}
        onOpenChange={props.onOpenChange}
        onSelect={props.onSelect}
        onContentRef={props.onContentRef}
        onReturnFocus={props.onReturnFocus}
      />
    </Show>
  );
}
