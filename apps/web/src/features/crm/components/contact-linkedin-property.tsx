import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import LinkIcon from '@icon/system/regular/link-simple.svg';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { propertyPillClasses } from '@property/extractors/property-pill-classes';
import { useSearchInputFocus } from '@property/utils';
import { Button, badgeTriggerClasses, cn, Input, Tooltip } from '@ui';
import {
  createMemo,
  createSignal,
  createUniqueId,
  type JSX,
  Show,
} from 'solid-js';
import {
  LINKEDIN_URL_MAX_CHARS,
  linkedinLinkLabel,
  linkedinProfileUrl,
} from '../core/contact';
import { ValueEditor } from './contact-email-property';
import { contactPropertyTouchTarget } from './contact-property-styles';
import { CARET_KEYS } from './record-value-editor';
import { openExternalLink } from './record-value-row';
import { createValueChange, type ValueChange } from './value-change';

function ProfileLink(props: {
  url: string;
  class: string;
  'aria-label'?: string;
  children: JSX.Element;
}) {
  return (
    <a
      href={props.url}
      target="_blank"
      rel="noopener noreferrer"
      class={props.class}
      aria-label={props['aria-label']}
      onClick={(event) => openExternalLink(event, props.url)}
    >
      <LinkIcon class="size-3 shrink-0" />
      {props.children}
    </a>
  );
}

/** The header's LinkedIn chip, beside Email and Company: opens the profile. */
export function ContactLinkedinChip(props: { url: string }) {
  return (
    <ProfileLink
      url={props.url}
      aria-label={t('crm.openLinkedin')}
      class={propertyPillClasses({
        variant: 'secondary',
        size: 'xs',
        class: cn('min-w-0 shrink', contactPropertyTouchTarget),
      })}
    >
      {t('crm.linkedin')}
    </ProfileLink>
  );
}

const NOT_IN_A_LINK = /[\s\u0085\u200B-\u200D\u2060]+/g;

function LinkedinEditor(props: {
  url: string | null;
  request: ValueChange<'set'>;
  onClose(): void;
}) {
  const [draft, setDraft] = createSignal(props.url ?? '');
  // Checked from the first blur or Save on, so the first entry types freely.
  const [checked, setChecked] = createSignal(false);
  const [input, setInput] = createSignal<HTMLInputElement>();
  const errorId = createUniqueId();
  const problem = createMemo(
    () => checked() && linkedinProfileUrl(draft()) === undefined
  );
  const error = () =>
    problem() ? t('crm.linkedinInvalid') : props.request.error();
  const invalid = () => problem() || props.request.invalid();
  useSearchInputFocus(input, () => !isTouchDevice());
  const save = async () => {
    setChecked(true);
    if (problem()) {
      if (!isTouchDevice()) input()?.focus();
      return;
    }
    if (await props.request.run(draft().trim(), 'set')) props.onClose();
  };
  return (
    <form
      class="flex w-full min-w-0 flex-col gap-1.5 p-2"
      aria-label={t('crm.linkedin')}
      noValidate
      // The hosting menu would otherwise send Tab to its last control.
      // It also takes Home, End and the vertical arrows as menu navigation,
      // which keeps them from moving the caret in the link.
      on:keydown={(event) => {
        if (event.key === 'Tab') event.stopPropagation();
        if (event.target === input() && CARET_KEYS.includes(event.key)) {
          event.stopPropagation();
        }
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
          inputMode="url"
          size="sm"
          required
          aria-label={t('crm.linkedin')}
          aria-invalid={invalid()}
          aria-describedby={error() ? errorId : undefined}
          placeholder={t('crm.linkedinPlaceholder')}
          maxLength={LINKEDIN_URL_MAX_CHARS}
          value={draft()}
          readOnly={props.request.saving()}
          autocomplete="off"
          autocapitalize="off"
          spellcheck={false}
          data-1p-ignore
          class="min-w-0 flex-1"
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
            setDraft(next);
            props.request.clearError();
          }}
          onBlur={() => {
            if (draft().trim() && document.hasFocus()) setChecked(true);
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
          {props.request.saving()
            ? t('crm.savingContact')
            : t('crm.saveLinkedin')}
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

/**
 * Record details' LinkedIn property: the profile link with Remove and Edit
 * (the side panel's remove-then-pin order), or Add LinkedIn without one. On
 * desktop the actions show while the pointer or focus is on the row; on touch
 * they always do. A save keeps the editor open until the server answers, so a
 * refused link stays in the field with the reason under it.
 */
export function ContactLinkedinList(props: {
  url: string | null;
  save(url: string | null): Promise<void>;
  errorMessage(error: unknown): string;
  /** Whether a refused save was about the link itself, which outlines it. */
  invalidValue(error: unknown): boolean;
}) {
  const [open, setOpen] = createSignal(false);
  const message = (error: unknown) => props.errorMessage(error);
  const removal = createValueChange<'remove'>(() => props.save(null), message);
  const editing = createValueChange<'set'>(
    (url) => props.save(url),
    message,
    (error) => props.invalidValue(error)
  );
  let addControl: HTMLButtonElement | undefined;
  let editControl: HTMLButtonElement | undefined;
  const target = () => (props.url ? editControl : addControl);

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
      aria-label={t('crm.linkedin')}
      class="flex min-w-0 flex-col gap-1"
    >
      <ValueEditor
        open={open()}
        onOpenChange={changeOpen}
        title={t('crm.linkedin')}
        popoverClass="w-80 max-w-80"
        anchor={() => target()?.getBoundingClientRect()}
        trigger={
          <Show
            when={props.url}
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
                {t('crm.addLinkedin')}
              </button>
            }
          >
            {(url) => (
              <div class="group/value flex min-w-0 items-center rounded-full not-touch:hover:bg-button-tertiary-hover not-touch:focus-within:bg-button-tertiary-hover">
                <Tooltip label={linkedinLinkLabel(url())} class="min-w-0">
                  <ProfileLink
                    url={url()}
                    class="inline-flex h-6 min-w-0 items-center gap-1 rounded-full pl-2 text-xs text-ink-muted outline-none focus-visible:ring-2 focus-visible:ring-accent/20 not-touch:group-hover/value:text-ink touch:h-9"
                  >
                    <span class="min-w-0 truncate">
                      {linkedinLinkLabel(url())}
                    </span>
                  </ProfileLink>
                </Tooltip>
                <div class="ml-auto flex shrink-0 items-center gap-0.5 overflow-hidden pr-0.5 not-touch:w-0 not-touch:pr-0 not-touch:group-hover/value:w-auto not-touch:group-hover/value:pr-0.5 not-touch:group-focus-within/value:w-auto not-touch:group-focus-within/value:pr-0.5">
                  <Button
                    variant="danger-ghost"
                    size="icon-xs"
                    class="keyboard-focus:focus-visible:ring-2 keyboard-focus:focus-visible:ring-accent/20"
                    aria-label={t('crm.removeLinkedin')}
                    tooltip={t('crm.removeLinkedin')}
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
                    aria-label={t('crm.editLinkedin')}
                    tooltip={t('crm.editLinkedin')}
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
        <LinkedinEditor
          url={props.url}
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
