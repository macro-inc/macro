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
  reformatPhoneForCountry,
  toE164PhoneNumber,
} from '../core/phone';
import { ValueEditor } from './contact-email-property';
import { contactPropertyTouchTarget } from './contact-property-styles';
import { PhoneCountryPicker } from './phone-country-picker';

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

function PhoneEditor(props: {
  value: string;
  saving: boolean;
  error: string | undefined;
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
  const [localError, setLocalError] = createSignal<string>();
  const [input, setInput] = createSignal<HTMLInputElement>();
  const errorId = createUniqueId();
  const countries = createMemo(() => getPhoneCountries(formatLocale()));
  const error = () => localError() ?? props.error;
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
    setLocalError(undefined);
    props.clearError();
  };

  return (
    <form
      class="flex w-full min-w-0 flex-col gap-1.5 p-2"
      aria-label={t('crm.phone')}
      // The hosting menu would otherwise send Tab to its last control.
      on:keydown={(event) => {
        if (event.key === 'Tab') event.stopPropagation();
      }}
      onSubmit={(event) => {
        event.preventDefault();
        const unchangedExisting =
          props.value !== '' &&
          draft() === initial.national &&
          country() === initial.country;
        const e164 = unchangedExisting
          ? props.value
          : toE164PhoneNumber(draft(), country());
        if (!e164) {
          setLocalError(t('crm.phoneInvalid'));
          return;
        }
        setLocalError(undefined);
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
          aria-invalid={!!error()}
          aria-describedby={error() ? errorId : undefined}
          placeholder={t('crm.phonePlaceholder')}
          value={draft()}
          readOnly={props.saving}
          autocomplete="off"
          data-1p-ignore
          class="ph-no-capture min-w-0 flex-1 text-sm tabular-nums"
          onInput={(event) => {
            const target = event.currentTarget;
            const raw = target.value;
            const rawCaret = target.selectionStart;
            const next = applyPhoneInput(raw, country(), draft());
            setCountry(next.country);
            setDraft(next.value);
            setLocalError(undefined);
            props.clearError();
            // Compare against `raw` because `setDraft` updates `target.value`
            // synchronously, which resets the browser caret to the end.
            if (raw !== next.value) {
              if (target.value !== next.value) target.value = next.value;
              const nextCaret = next.strippedPrefix
                ? next.value.length
                : caretPositionAfterFormat(raw, rawCaret, next.value);
              target.setSelectionRange(nextCaret, nextCaret);
            }
          }}
        />
        <Button
          variant="secondary"
          size="md"
          type="submit"
          disabled={props.saving}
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
}) {
  const [editing, setEditing] = createSignal<string | null>();
  const [saving, setSaving] = createSignal(false);
  const [error, setError] = createSignal<string>();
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
  const commit = async (phones: string[], closesEditor: boolean) => {
    if (saving()) return;
    setSaving(true);
    setError(undefined);
    try {
      await props.save(phones);
      setSaving(false);
      if (closesEditor) close();
    } catch (error) {
      setError(props.errorMessage(error));
    } finally {
      setSaving(false);
    }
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
                      disabled={saving()}
                      onClick={() =>
                        fireAndForget(
                          commit(
                            props.phones
                              .filter((value) => value.phone !== phone.phone)
                              .map((value) => value.phone),
                            false
                          ),
                          'crm'
                        )
                      }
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
                  setError(t('crm.phoneChanged'));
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
        {(message) => (
          <p role="alert" class="px-2 text-xs text-failure">
            {message()}
          </p>
        )}
      </Show>
    </div>
  );
}
