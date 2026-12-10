import { formatLocale, t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { openExternalUrl } from '@core/util/url';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import PhoneIcon from '@icon/system/regular/phone.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { propertyPillClasses } from '@property/extractors/property-pill-classes';
import { useSearchInputFocus } from '@property/utils';
import { Button, badgeTriggerClasses, cn, Input } from '@ui';
import examples from 'libphonenumber-js/mobile/examples';
import {
  createMemo,
  createSignal,
  createUniqueId,
  For,
  onCleanup,
  Show,
} from 'solid-js';
import type { CrmPhone } from '../core/contact';
import {
  applyPhoneInput,
  caretPositionAfterFormat,
  defaultPhoneCountry,
  formatPhoneForDisplay,
  getPhoneCountries,
  type PhoneCountryCode,
  parseExistingPhone,
  phoneExample,
  phoneNumberProblem,
  reformatPhoneForCountry,
  toE164PhoneNumber,
} from '../core/phone';
import { ValueEditor } from './contact-email-property';
import { contactPropertyTouchTarget } from './contact-property-styles';
import { PhoneCountryPicker } from './phone-country-picker';
import { CARET_KEYS } from './record-value-editor';

function browserLocales(): readonly string[] {
  if (typeof navigator === 'undefined') return [];
  if (navigator.languages?.length) return navigator.languages;
  return navigator.language ? [navigator.language] : [];
}

/** Dial the canonical value through the host app's external URL handler. */
export function ContactPhoneChip(props: { phone: CrmPhone }) {
  return (
    <a
      href={`tel:${props.phone.phone}`}
      class={propertyPillClasses({
        variant: 'secondary',
        size: 'xs',
        class: cn('ph-no-capture min-w-0 shrink', contactPropertyTouchTarget),
      })}
      onClick={(event) => {
        event.preventDefault();
        openExternalUrl(`tel:${props.phone.phone}`);
      }}
    >
      <PhoneIcon class="size-3 shrink-0" />
      {t('crm.callPhone', {
        number: formatPhoneForDisplay(props.phone.phone, props.phone.formatted),
      })}
    </a>
  );
}

type PhoneSaveError = { message: string; invalid: boolean };

function PhoneEditor(props: {
  value: string;
  saving: boolean;
  error: PhoneSaveError | undefined;
  clearError(): void;
  save(value: string): Promise<void>;
  onPickerContentRef(element: HTMLElement | undefined): void;
  registerEscapeHandler(handler: (() => boolean) | undefined): void;
}) {
  const initial = parseExistingPhone(
    props.value,
    defaultPhoneCountry(browserLocales())
  );
  const [country, setCountry] = createSignal<PhoneCountryCode>(initial.country);
  const [draft, setDraft] = createSignal(initial.national);
  const [pickerOpen, setPickerOpen] = createSignal(false);
  // Checked from the first blur or Save on, so the first entry types freely.
  const [checked, setChecked] = createSignal(false);
  const [input, setInput] = createSignal<HTMLInputElement>();
  let form: HTMLFormElement | undefined;
  let saveButton: HTMLButtonElement | undefined;
  const errorId = createUniqueId();
  const countries = createMemo(() => getPhoneCountries(formatLocale()));
  const unchangedExisting = () =>
    props.value !== '' &&
    draft() === initial.national &&
    country() === initial.country;
  const problem = createMemo(() => {
    if (!checked() || unchangedExisting()) return undefined;
    return phoneNumberProblem(draft(), country());
  });
  const error = () => {
    if (problem() === 'tooShort') return t('crm.phoneTooShort');
    if (problem() === 'invalid') return t('crm.phoneInvalid');
    return props.error?.message;
  };
  const invalid = () => problem() !== undefined || !!props.error?.invalid;
  const focusInput = () => {
    if (!isTouchDevice()) input()?.focus();
  };

  useSearchInputFocus(input, () => !isTouchDevice());

  props.registerEscapeHandler(() => {
    if (!pickerOpen()) return false;
    setPickerOpen(false);
    queueMicrotask(focusInput);
    return true;
  });
  onCleanup(() => props.registerEscapeHandler(undefined));

  const selectCountry = (nextCountry: PhoneCountryCode) => {
    setCountry(nextCountry);
    setDraft((current) => reformatPhoneForCountry(current, nextCountry));
    props.clearError();
  };

  return (
    <form
      ref={form}
      class="flex w-full min-w-0 flex-col gap-1.5 p-2"
      aria-label={t('crm.phone')}
      noValidate
      // The hosting menu would otherwise send Tab to its last control.
      // It also takes Home, End and the vertical arrows as menu navigation,
      // which keeps them from moving the caret in the number.
      on:keydown={(event) => {
        if (event.key === 'Tab') event.stopPropagation();
        if (event.target === input() && CARET_KEYS.includes(event.key)) {
          event.stopPropagation();
        }
      }}
      onSubmit={(event) => {
        event.preventDefault();
        if (props.saving) return;
        setChecked(true);
        if (unchangedExisting()) {
          fireAndForget(props.save(props.value), 'crm');
          return;
        }
        const e164 =
          problem() === undefined
            ? toE164PhoneNumber(draft(), country())
            : undefined;
        if (!e164) {
          focusInput();
          return;
        }
        fireAndForget(props.save(e164), 'crm');
      }}
    >
      <div class="flex min-w-0 items-center gap-1.5">
        <PhoneCountryPicker
          country={country()}
          countries={countries()}
          open={pickerOpen()}
          disabled={props.saving}
          onOpenChange={setPickerOpen}
          onSelect={selectCountry}
          onContentRef={props.onPickerContentRef}
          onReturnFocus={focusInput}
        />
        <Input
          ref={setInput}
          type="tel"
          inputMode="tel"
          size={isTouchDevice() ? 'lg' : 'md'}
          required
          aria-label={t('crm.phone')}
          aria-invalid={invalid()}
          aria-describedby={error() ? errorId : undefined}
          placeholder={phoneExample(country(), examples)}
          value={draft()}
          readOnly={props.saving}
          autocomplete="off"
          data-1p-ignore
          class="ph-no-capture min-w-0 flex-1 text-sm tabular-nums"
          onInput={(event) => {
            const target = event.currentTarget;
            const raw = target.value;
            const rawCaret = target.selectionStart;
            const previous = draft();
            const next = applyPhoneInput(raw, country(), previous, rawCaret);
            setCountry(next.country);
            setDraft(next.value);
            props.clearError();
            // Compare against `raw` because `setDraft` updates `target.value`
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
          onBlur={(event) => {
            if (!draft().trim() || !document.hasFocus()) return;
            // Moving to the country picker is still entering the number.
            const next = event.relatedTarget;
            const toCountry =
              next instanceof Node &&
              !!form?.contains(next) &&
              next !== saveButton;
            if (toCountry || pickerOpen()) return;
            setChecked(true);
          }}
        />
        <Button
          ref={saveButton}
          variant="secondary"
          size="md"
          type="submit"
          // Pressable while saving, so focus stays; the save ignores presses.
          aria-disabled={props.saving || undefined}
          data-disabled={props.saving ? '' : undefined}
        >
          {props.saving ? t('crm.savingContact') : t('crm.savePhone')}
        </Button>
      </div>
      <Show when={error()}>
        {(message) => (
          <p id={errorId} role="alert" class="px-1 text-xs text-failure">
            {message()}
          </p>
        )}
      </Show>
    </form>
  );
}

/** One editor owns the whole list, so overlapping replacements cannot discard an edit. */
export function ContactPhonesList(props: {
  phones: CrmPhone[];
  save(phones: string[]): Promise<void>;
  errorMessage(error: unknown): string;
  /** Whether a refused save was about the number itself, which outlines it. */
  invalidValue(error: unknown): boolean;
}) {
  const [editing, setEditing] = createSignal<string | null>();
  const [saving, setSaving] = createSignal(false);
  const [error, setError] = createSignal<PhoneSaveError>();
  const [pickerContent, setPickerContent] = createSignal<HTMLElement>();
  let escapeHandler: (() => boolean) | undefined;
  let trigger: HTMLButtonElement | undefined;
  let addControl: HTMLButtonElement | undefined;
  const close = () => {
    if (saving()) return;
    setEditing(undefined);
    setError(undefined);
    setPickerContent(undefined);
    if (!isTouchDevice())
      (trigger?.isConnected ? trigger : addControl)?.focus();
  };
  const open = (phone: string | null, control: HTMLButtonElement) => {
    if (saving()) return;
    trigger = control;
    setError(undefined);
    setEditing(phone);
  };
  /** Resolves to whether the server committed the change. */
  const commit = async (phones: string[], closesEditor: boolean) => {
    if (saving()) return false;
    setSaving(true);
    setError(undefined);
    try {
      await props.save(phones);
      setSaving(false);
      if (closesEditor) close();
      return true;
    } catch (error) {
      setError({
        message: props.errorMessage(error),
        invalid: props.invalidValue(error),
      });
      return false;
    } finally {
      setSaving(false);
    }
  };
  const remove = async (removed: string) => {
    const kept = props.phones
      .filter((value) => value.phone !== removed)
      .map((value) => value.phone);
    if (!(await commit(kept, false)) || isTouchDevice()) return;
    queueMicrotask(() => addControl?.focus());
  };
  return (
    <div
      role="group"
      aria-label={t('crm.phone')}
      class="flex min-w-0 flex-col gap-1"
    >
      <ValueEditor
        open={editing() !== undefined}
        onOpenChange={(open) => {
          if (!open) close();
        }}
        title={t('crm.phone')}
        popoverClass="portal-scope min-w-80 w-96 max-w-[calc(100vw-2rem)] overflow-visible"
        additionalContentRef={pickerContent}
        onEscape={() => escapeHandler?.() ?? false}
        contentTabIndex={-1}
        anchor={() => trigger?.getBoundingClientRect()}
        trigger={
          <>
            <For each={props.phones}>
              {(phone) => (
                <div class="group/value flex min-w-0 items-center rounded-full not-touch:hover:bg-button-tertiary-hover not-touch:focus-within:bg-button-tertiary-hover">
                  <a
                    href={`tel:${phone.phone}`}
                    class="ph-no-capture inline-flex min-h-6 min-w-0 items-center gap-1 rounded-full pl-2 text-xs text-ink-muted outline-none focus-visible:ring-2 focus-visible:ring-accent/20 touch:min-h-9"
                    onClick={(event) => {
                      event.preventDefault();
                      openExternalUrl(`tel:${phone.phone}`);
                    }}
                  >
                    <PhoneIcon class="size-3 shrink-0" />
                    <span class="min-w-0 wrap-break-word">
                      {formatPhoneForDisplay(phone.phone, phone.formatted)}
                    </span>
                  </a>
                  <div class="ml-auto flex shrink-0 items-center gap-0.5 overflow-hidden pr-0.5 not-touch:w-0 not-touch:pr-0 not-touch:group-hover/value:w-auto not-touch:group-hover/value:pr-0.5 not-touch:group-focus-within/value:w-auto not-touch:group-focus-within/value:pr-0.5">
                    <Button
                      variant="danger-ghost"
                      size="icon-xs"
                      aria-label={t('crm.removePhone')}
                      tooltip={t('crm.removePhone')}
                      // Pressable while saving, so focus stays; the save ignores presses.
                      aria-disabled={saving() || undefined}
                      data-disabled={saving() ? '' : undefined}
                      onClick={() => fireAndForget(remove(phone.phone), 'crm')}
                    >
                      <TrashIcon class="size-4" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon-xs"
                      aria-label={t('crm.editPhone')}
                      tooltip={t('crm.editPhone')}
                      aria-haspopup="dialog"
                      aria-expanded={editing() === phone.phone}
                      disabled={saving()}
                      onClick={(event) =>
                        open(phone.phone, event.currentTarget)
                      }
                    >
                      <PencilIcon class="size-4" />
                    </Button>
                  </div>
                </div>
              )}
            </For>
            <Show when={props.phones.length < 10}>
              <button
                ref={addControl}
                type="button"
                class={badgeTriggerClasses({
                  variant: 'outline',
                  size: 'xs',
                  class: 'w-fit gap-1.5',
                })}
                aria-haspopup="dialog"
                aria-expanded={editing() === null}
                disabled={saving()}
                onClick={(event) => open(null, event.currentTarget)}
              >
                <PlusIcon class="size-3 shrink-0" />
                {t('crm.addPhone')}
              </button>
            </Show>
          </>
        }
      >
        <Show
          when={
            editing() !== undefined ? { value: editing() ?? '' } : undefined
          }
          keyed
        >
          {(active) => (
            <PhoneEditor
              value={active.value}
              saving={saving()}
              error={error()}
              clearError={() => setError(undefined)}
              onPickerContentRef={setPickerContent}
              registerEscapeHandler={(handler) => {
                escapeHandler = handler;
              }}
              save={async (value) => {
                const original = editing();
                if (
                  original !== null &&
                  !props.phones.some((phone) => phone.phone === original)
                ) {
                  setError({ message: t('crm.phoneChanged'), invalid: false });
                  return;
                }
                const numbers = props.phones.map((phone) =>
                  phone.phone === original ? value : phone.phone
                );
                if (original === null) numbers.push(value);
                await commit(numbers, true);
              }}
            />
          )}
        </Show>
      </ValueEditor>
      <Show when={editing() === undefined && error()}>
        {(shown) => (
          <p role="alert" class="px-2 text-xs text-failure">
            {shown().message}
          </p>
        )}
      </Show>
    </div>
  );
}
