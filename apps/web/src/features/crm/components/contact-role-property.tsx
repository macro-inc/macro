import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { useSearchInputFocus } from '@property/utils';
import { Button, badgeTriggerClasses, Input, Tooltip } from '@ui';
import { createSignal, createUniqueId, Show } from 'solid-js';
import {
  CONTACT_ROLE_MAX_CHARS,
  contactRoleText,
  pasteWithinLimit,
} from '../core/contact';
import { ValueEditor } from './contact-email-property';
import { createValueChange, type ValueChange } from './value-change';

/**
 * The field stops at the role's limit, a longer paste keeps what fits and
 * says so, and blank text is marked under the field instead of being sent.
 */
function RoleEditor(props: {
  role: string | null;
  request: ValueChange<'set'>;
  onClose(): void;
}) {
  const [draft, setDraft] = createSignal(props.role ?? '');
  const [blank, setBlank] = createSignal(false);
  const [cut, setCut] = createSignal(false);
  const [input, setInput] = createSignal<HTMLInputElement>();
  const messageId = createUniqueId();
  useSearchInputFocus(input, () => !isTouchDevice());
  const error = () => (blank() ? t('crm.roleRequired') : props.request.error());
  const notice = () => {
    if (cut()) return t('crm.roleCut', { count: CONTACT_ROLE_MAX_CHARS });
    if (draft().length >= CONTACT_ROLE_MAX_CHARS)
      return t('crm.roleAtLimit', { count: CONTACT_ROLE_MAX_CHARS });
    return undefined;
  };
  const change = (value: string, wasCut: boolean) => {
    setDraft(value);
    setCut(wasCut);
    if (contactRoleText(value)) setBlank(false);
    props.request.clearError();
  };
  const save = async () => {
    const role = contactRoleText(draft());
    if (!role) {
      setBlank(true);
      input()?.focus();
      return;
    }
    setDraft(role);
    if (await props.request.run(role, 'set')) props.onClose();
  };
  return (
    <form
      class="flex w-full min-w-0 flex-col gap-1.5 p-2"
      aria-label={t('crm.role')}
      noValidate
      // The desktop editor is a menu: its typeahead swallows a Space typed
      // after letters and its Tab handling skips the form's controls. Escape
      // still reaches it to close.
      on:keydown={(event) => {
        if (event.key !== 'Escape') event.stopPropagation();
      }}
      onSubmit={(event) => {
        event.preventDefault();
        fireAndForget(save(), 'crm');
      }}
    >
      <div class="flex min-w-0 items-center gap-2">
        <Input
          ref={setInput}
          type="text"
          size="sm"
          aria-required="true"
          aria-label={t('crm.role')}
          aria-invalid={blank() || props.request.invalid()}
          aria-describedby={error() || notice() ? messageId : undefined}
          placeholder={t('crm.rolePlaceholder')}
          maxLength={CONTACT_ROLE_MAX_CHARS}
          value={draft()}
          readOnly={props.request.saving()}
          autocomplete="off"
          data-1p-ignore
          class="min-w-0 flex-1"
          onInput={(event) => change(event.currentTarget.value, false)}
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
            change(next.value, true);
          }}
        />
        <Button
          variant="secondary"
          size="sm"
          type="submit"
          // Pressable while saving, so focus stays; the save ignores presses.
          aria-disabled={props.request.saving() || undefined}
          data-disabled={props.request.saving() ? '' : undefined}
        >
          {props.request.saving() ? t('crm.savingContact') : t('crm.saveRole')}
        </Button>
      </div>
      <Show
        when={error()}
        fallback={
          <Show when={notice()}>
            {(text) => (
              <p
                id={messageId}
                aria-live="polite"
                class="px-1 text-xs text-ink-muted"
              >
                {text()}
              </p>
            )}
          </Show>
        }
      >
        {(message) => (
          <p id={messageId} role="alert" class="px-1 text-xs text-failure">
            {message()}
          </p>
        )}
      </Show>
    </form>
  );
}

/**
 * Record details' Role property: the role with Remove and Edit (the LinkedIn
 * row's order), or Add role without one. On desktop the actions show while
 * the pointer or focus is on the row; on touch they always do. A save keeps
 * the editor open until the server answers, so a refused role stays in the
 * field with the reason under it.
 */
export function ContactRoleList(props: {
  role: string | null;
  save(role: string | null): Promise<void>;
  errorMessage(error: unknown): string;
  /** Whether a refused save was about the role itself, which outlines it. */
  invalidValue(error: unknown): boolean;
}) {
  const [open, setOpen] = createSignal(false);
  const message = (error: unknown) => props.errorMessage(error);
  const removal = createValueChange<'remove'>(() => props.save(null), message);
  const editing = createValueChange<'set'>(
    (role) => props.save(role),
    message,
    (error) => props.invalidValue(error)
  );
  let addControl: HTMLButtonElement | undefined;
  let editControl: HTMLButtonElement | undefined;
  const target = () => (props.role ? editControl : addControl);

  const openEditor = () => {
    if (editing.saving() || removal.saving()) return;
    removal.clearError();
    editing.clearError();
    setOpen(true);
  };
  const changeOpen = (next: boolean) => {
    if (editing.saving()) return;
    setOpen(next);
    if (next || isTouchDevice()) return;
    target()?.focus();
  };
  const remove = async () => {
    if (!(await removal.run('', 'remove')) || isTouchDevice()) return;
    queueMicrotask(() => addControl?.focus());
  };

  return (
    <div
      role="group"
      aria-label={t('crm.role')}
      class="flex min-w-0 flex-col gap-1"
    >
      <ValueEditor
        open={open()}
        onOpenChange={changeOpen}
        title={t('crm.role')}
        popoverClass="w-80 max-w-80"
        anchor={() => target()?.getBoundingClientRect()}
        trigger={
          <Show
            when={props.role}
            fallback={
              <button
                ref={addControl}
                type="button"
                class={badgeTriggerClasses({
                  variant: 'outline',
                  size: 'xs',
                  class: 'w-fit gap-1.5',
                })}
                aria-haspopup="dialog"
                aria-expanded={open()}
                onClick={openEditor}
              >
                <PlusIcon class="size-3 shrink-0" />
                {t('crm.addRole')}
              </button>
            }
          >
            {(role) => (
              <div class="group/value flex min-w-0 items-center rounded-full not-touch:hover:bg-button-tertiary-hover not-touch:focus-within:bg-button-tertiary-hover">
                <Tooltip label={role()} class="min-w-0">
                  <span class="ph-no-capture inline-flex h-6 min-w-0 items-center rounded-full pl-2 text-xs text-ink-muted not-touch:group-hover/value:text-ink touch:h-9">
                    <span class="min-w-0 truncate">{role()}</span>
                  </span>
                </Tooltip>
                <div class="ml-auto flex shrink-0 items-center gap-0.5 overflow-hidden pr-0.5 not-touch:w-0 not-touch:pr-0 not-touch:group-hover/value:w-auto not-touch:group-hover/value:pr-0.5 not-touch:group-focus-within/value:w-auto not-touch:group-focus-within/value:pr-0.5">
                  <Button
                    variant="danger-ghost"
                    size="icon-xs"
                    class="keyboard-focus:focus-visible:ring-2 keyboard-focus:focus-visible:ring-accent/20"
                    aria-label={t('crm.removeRole')}
                    tooltip={t('crm.removeRole')}
                    // Pressable while saving, so focus stays; the save ignores presses.
                    aria-disabled={removal.saving() || undefined}
                    data-disabled={removal.saving() ? '' : undefined}
                    onClick={() => fireAndForget(remove(), 'crm')}
                  >
                    <TrashIcon class="size-4" />
                  </Button>
                  <Button
                    ref={editControl}
                    variant="ghost"
                    size="icon-xs"
                    class="text-ink-extra-muted keyboard:not-data-disabled:focus-visible:text-ink keyboard-focus:focus-visible:ring-2 keyboard-focus:focus-visible:ring-accent/20"
                    aria-label={t('crm.editRole')}
                    tooltip={t('crm.editRole')}
                    aria-haspopup="dialog"
                    aria-expanded={open()}
                    disabled={removal.saving()}
                    onClick={openEditor}
                  >
                    <PencilIcon class="size-4" />
                  </Button>
                </div>
              </div>
            )}
          </Show>
        }
      >
        <RoleEditor
          role={props.role}
          request={editing}
          onClose={() => changeOpen(false)}
        />
      </ValueEditor>
      <Show when={removal.error()}>
        {(text) => (
          <p role="alert" class="px-2 text-xs text-failure">
            {text()}
          </p>
        )}
      </Show>
    </div>
  );
}
