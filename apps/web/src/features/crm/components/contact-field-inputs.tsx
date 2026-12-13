import { formatLocale, t } from '@app/lib/i18n';
import { Input, type InputProps } from '@ui';
import examples from 'libphonenumber-js/mobile/examples';
import { createMemo, splitProps } from 'solid-js';
import {
  CONTACT_ROLE_MAX_CHARS,
  LINKEDIN_URL_MAX_CHARS,
  pasteWithinLimit,
} from '../core/contact';
import {
  applyPhoneInput,
  caretPositionAfterFormat,
  defaultPhoneCountry,
  getPhoneCountries,
  type PhoneCountryCode,
  phoneExample,
  reformatPhoneForCountry,
} from '../core/phone';
import { PhoneCountryPicker } from './phone-country-picker';

type FieldProps = Omit<
  InputProps,
  'value' | 'onInput' | 'onPaste' | 'maxLength' | 'type'
>;

/**
 * A person's role as they type it, capped at the stored length: a paste
 * past the cap is cut, and `onValueChange` says so.
 */
export function RoleInput(
  props: FieldProps & {
    value: string;
    onValueChange(value: string, cut: boolean): void;
  }
) {
  const [local, rest] = splitProps(props, ['value', 'onValueChange']);
  return (
    <Input
      type="text"
      placeholder={t('crm.rolePlaceholder')}
      maxLength={CONTACT_ROLE_MAX_CHARS}
      autocomplete="off"
      data-1p-ignore
      {...rest}
      value={local.value}
      onInput={(event) => local.onValueChange(event.currentTarget.value, false)}
      onPaste={(event) => {
        const field = event.currentTarget;
        const pasted = event.clipboardData?.getData('text/plain');
        if (pasted === undefined || field.readOnly) return;
        const next = pasteWithinLimit(
          field.value,
          {
            start: field.selectionStart ?? field.value.length,
            end: field.selectionEnd ?? field.value.length,
          },
          pasted,
          CONTACT_ROLE_MAX_CHARS
        );
        if (!next.cut) return;
        event.preventDefault();
        field.value = next.value;
        field.setSelectionRange(next.caret, next.caret);
        local.onValueChange(next.value, true);
      }}
    />
  );
}

const NOT_IN_A_LINK = /[\s\u0085\u200B-\u200D\u2060]+/g;

/** A LinkedIn link as it is typed or pasted, without the spaces no link has. */
export function LinkedinUrlInput(
  props: FieldProps & { value: string; onValueChange(value: string): void }
) {
  const [local, rest] = splitProps(props, ['value', 'onValueChange']);
  return (
    <Input
      type="text"
      inputMode="url"
      placeholder={t('crm.linkedinPlaceholder')}
      maxLength={LINKEDIN_URL_MAX_CHARS}
      autocomplete="off"
      autocapitalize="off"
      spellcheck={false}
      data-1p-ignore
      {...rest}
      value={local.value}
      onInput={(event) => {
        const target = event.currentTarget;
        const raw = target.value;
        // A link has no spaces or invisible characters: drop them as they
        // are typed or pasted.
        const next = raw.replace(NOT_IN_A_LINK, '');
        if (next !== raw) {
          const caret = raw
            .slice(0, target.selectionStart ?? raw.length)
            .replace(NOT_IN_A_LINK, '').length;
          target.value = next;
          target.setSelectionRange(caret, caret);
        }
        local.onValueChange(next);
      }}
    />
  );
}

function browserLocales(): readonly string[] {
  if (typeof navigator === 'undefined') return [];
  if (navigator.languages?.length) return navigator.languages;
  return navigator.language ? [navigator.language] : [];
}

/** The country a new number starts in: the browser's region, if it has one. */
export function browserPhoneCountry(): PhoneCountryCode {
  return defaultPhoneCountry(browserLocales());
}

/** A number and its country, as the phone field holds them while typing. */
export type PhoneDraft = { country: PhoneCountryCode; value: string };

/**
 * The country picker and number field a phone is entered with: characters a
 * number can't hold are refused, the number formats for its country as it is
 * typed, a typed `+` code picks the country, and the placeholder is an example
 * number for it.
 */
export function PhoneNumberInput(
  props: FieldProps & {
    draft: PhoneDraft;
    onDraftChange(draft: PhoneDraft): void;
    pickerOpen: boolean;
    onPickerOpenChange(open: boolean): void;
    onPickerContentRef?(element: HTMLElement | undefined): void;
    /** Where focus goes once the picker closes. */
    onReturnFocus(): void;
    /** Holds the country while the number stays focusable, e.g. read-only. */
    pickerDisabled?: boolean;
  }
) {
  const [local, rest] = splitProps(props, [
    'draft',
    'onDraftChange',
    'pickerOpen',
    'onPickerOpenChange',
    'onPickerContentRef',
    'onReturnFocus',
    'pickerDisabled',
  ]);
  const countries = createMemo(() => getPhoneCountries(formatLocale()));
  return (
    <>
      <PhoneCountryPicker
        country={local.draft.country}
        countries={countries()}
        open={local.pickerOpen}
        disabled={local.pickerDisabled || !!rest.disabled}
        onOpenChange={local.onPickerOpenChange}
        onSelect={(country) =>
          local.onDraftChange({
            country,
            value: reformatPhoneForCountry(local.draft.value, country),
          })
        }
        onContentRef={local.onPickerContentRef}
        onReturnFocus={local.onReturnFocus}
      />
      <Input
        type="tel"
        inputMode="tel"
        placeholder={phoneExample(local.draft.country, examples)}
        autocomplete="off"
        data-1p-ignore
        {...rest}
        value={local.draft.value}
        onInput={(event) => {
          const target = event.currentTarget;
          const raw = target.value;
          const rawCaret = target.selectionStart;
          const previous = local.draft.value;
          const next = applyPhoneInput(
            raw,
            local.draft.country,
            previous,
            rawCaret
          );
          local.onDraftChange({ country: next.country, value: next.value });
          // Compare against `raw` because `onDraftChange` updates `target.value`
          // synchronously, which resets the browser caret to the end.
          if (raw !== next.value) {
            if (target.value !== next.value) target.value = next.value;
            let nextCaret: number;
            if (next.strippedPrefix) {
              nextCaret = next.value.length;
            } else if (
              next.value === previous &&
              raw.length > previous.length
            ) {
              // A refused digit or a dropped letter leaves the caret where
              // it was before the keystroke or paste.
              const inserted = raw.length - previous.length;
              nextCaret = Math.max((rawCaret ?? raw.length) - inserted, 0);
            } else {
              nextCaret = caretPositionAfterFormat(raw, rawCaret, next.value);
            }
            target.setSelectionRange(nextCaret, nextCaret);
          }
        }}
      />
    </>
  );
}
