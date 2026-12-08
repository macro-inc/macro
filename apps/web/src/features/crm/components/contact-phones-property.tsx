import { t } from '@app/lib/i18n';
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
import { createSignal, createUniqueId, For, Show } from 'solid-js';
import type { CrmPhone } from '../core/contact';
import { ValueEditor } from './contact-email-property';
import { contactPropertyTouchTarget } from './contact-property-styles';

/** Dial the canonical value through the host app's external URL handler. */
export function ContactPhoneChip(props: { phone: CrmPhone }) {
  return (
    <a
      href={`tel:${props.phone.phone}`}
      class={propertyPillClasses({
        variant: 'secondary',
        size: 'xs',
        class: cn('min-w-0 shrink', contactPropertyTouchTarget),
      })}
      onClick={(event) => {
        event.preventDefault();
        openExternalUrl(`tel:${props.phone.phone}`);
      }}
    >
      <PhoneIcon class="size-3 shrink-0" />
      {t('crm.callPhone', { number: props.phone.formatted })}
    </a>
  );
}

function PhoneEditor(props: {
  value: string;
  saving: boolean;
  error: string | undefined;
  clearError(): void;
  save(value: string): Promise<void>;
}) {
  const [draft, setDraft] = createSignal(props.value);
  const [input, setInput] = createSignal<HTMLInputElement>();
  const errorId = createUniqueId();
  useSearchInputFocus(input, () => !isTouchDevice());
  return (
    <form
      class="flex w-full min-w-0 flex-col gap-1.5 p-2"
      aria-label={t('crm.phone')}
      onSubmit={(event) => {
        event.preventDefault();
        fireAndForget(props.save(draft().trim()), 'crm');
      }}
    >
      <div class="flex min-w-0 items-center gap-2">
        <Input
          ref={setInput}
          type="tel"
          inputMode="tel"
          size="sm"
          required
          aria-label={t('crm.phone')}
          aria-invalid={!!props.error}
          aria-describedby={props.error ? errorId : undefined}
          placeholder={t('crm.phonePlaceholder')}
          value={draft()}
          readOnly={props.saving}
          autocomplete="off"
          data-1p-ignore
          class="min-w-0 flex-1"
          onInput={(event) => {
            setDraft(event.currentTarget.value);
            props.clearError();
          }}
        />
        <Button
          variant="secondary"
          size="sm"
          type="submit"
          disabled={props.saving}
        >
          {props.saving ? t('crm.savingContact') : t('crm.savePhone')}
        </Button>
      </div>
      <Show when={props.error}>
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
  let trigger: HTMLButtonElement | undefined;
  let addControl: HTMLButtonElement | undefined;
  const close = () => {
    if (saving()) return;
    setEditing(undefined);
    setError(undefined);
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
        popoverClass="w-80 max-w-80"
        anchor={() => trigger?.getBoundingClientRect()}
        trigger={
          <>
            <For each={props.phones}>
              {(phone) => (
                <div class="group/value flex min-w-0 items-center rounded-full not-touch:hover:bg-button-tertiary-hover not-touch:focus-within:bg-button-tertiary-hover">
                  <a
                    href={`tel:${phone.phone}`}
                    class="inline-flex min-h-6 min-w-0 items-center gap-1 rounded-full pl-2 text-xs text-ink-muted outline-none focus-visible:ring-2 focus-visible:ring-accent/20 touch:min-h-9"
                    onClick={(event) => {
                      event.preventDefault();
                      openExternalUrl(`tel:${phone.phone}`);
                    }}
                  >
                    <PhoneIcon class="size-3 shrink-0" />
                    <span class="min-w-0 break-all">{phone.formatted}</span>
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
        <Show when={editing() !== undefined}>
          <PhoneEditor
            value={editing() ?? ''}
            saving={saving()}
            error={error()}
            clearError={() => setError(undefined)}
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
