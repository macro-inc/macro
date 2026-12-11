import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { useSearchInputFocus } from '@property/utils';
import { Button, cn, Input } from '@ui';
import { createSignal, createUniqueId, For, type JSX, Show } from 'solid-js';

const keepTouchFocus = (event: Event) => {
  if (isTouchDevice()) event.preventDefault();
};

/** Keys the hosting menu takes as menu navigation instead of caret moves. */
export const CARET_KEYS: readonly string[] = [
  'Home',
  'End',
  'ArrowUp',
  'ArrowDown',
  'PageUp',
  'PageDown',
];

/**
 * Puts the value a paste names in place of the paste, when it replaces the
 * whole field: a pasted website becomes its domain.
 */
export function pasteNormalized(
  event: ClipboardEvent & { currentTarget: HTMLInputElement },
  normalize: (value: string) => string | undefined,
  set: (value: string) => void
) {
  const field = event.currentTarget;
  const pasted = event.clipboardData?.getData('text/plain') ?? '';
  const value = normalize(pasted);
  const wholeField =
    field.selectionStart === 0 && field.selectionEnd === field.value.length;
  if (!value || value === pasted || !wholeField) return;
  event.preventDefault();
  set(value);
}

/** A field's value without what `typed` drops, keeping the caret where it was. */
export function fieldFiltered(
  field: HTMLInputElement,
  typed: (value: string) => string
): string {
  const value = field.value;
  const kept = typed(value);
  if (kept === value) return value;
  const caret = field.selectionStart;
  field.value = kept;
  if (caret !== null) {
    const at = typed(value.slice(0, caret)).length;
    field.setSelectionRange(at, at);
  }
  return kept;
}

/**
 * A typed value without what `typed` drops. An input method's text is left
 * alone until it is confirmed; `fieldFiltered` on `compositionend` takes it.
 */
export function inputFiltered(
  event: InputEvent & { currentTarget: HTMLInputElement },
  typed: (value: string) => string
): string {
  return event.isComposing
    ? event.currentTarget.value
    : fieldFiltered(event.currentTarget, typed);
}

/** The add field of a record's listed values. */
export type RecordValueField = {
  /** The field's name, and the add form's name. */
  label: string;
  formLabel: string;
  placeholder: string;
  type: 'email' | 'text';
  inputMode?: 'url';
  /** What adding a value does, under the field. */
  help?: string;
  /** Keeps a person's address out of session capture. */
  private?: boolean;
  maxLength?: number;
  /** The value a pasted or finished draft names, such as a website's domain. */
  normalize?(draft: string): string | undefined;
  /** The typed draft without characters the value can never hold. */
  typed?(draft: string): string;
  /**
   * Why the draft can't be added. Shown while typing when `now`, otherwise
   * once someone tries to add it or leaves the field.
   */
  problem?(draft: string): { message: string; now: boolean } | undefined;
};

/**
 * Every value of a record with its actions, under a field that adds another.
 * The field stays for the next value while the record can take one; once it
 * can't, the editor closes after the add.
 */
export function RecordValueEditor(props: {
  values: string[];
  canAdd: boolean;
  field: RecordValueField;
  listLabel: string;
  saving: boolean;
  error: string | undefined;
  clearError(): void;
  /** Resolves to whether the server committed the value. */
  add(value: string): Promise<boolean>;
  /** One row; `refocus` puts focus back in the field after its action. */
  row(value: string, refocus: () => void): JSX.Element;
  onClose(): void;
}) {
  const [draft, setDraft] = createSignal('');
  const [tried, setTried] = createSignal(false);
  const [input, setInput] = createSignal<HTMLInputElement>();
  const problemId = createUniqueId();
  const problem = () => props.field.problem?.(draft());
  /** A field that reads its drafts adds nothing until the draft is a value. */
  const blocked = () =>
    props.field.problem !== undefined && (!draft().trim() || !!problem());
  const shownProblem = () => {
    const current = problem();
    return current && (current.now || tried()) ? current.message : undefined;
  };
  useSearchInputFocus(input, () => !isTouchDevice());
  const focusField = () => {
    if (!isTouchDevice()) input()?.focus();
  };

  const add = async () => {
    if (blocked()) {
      if (draft().trim()) setTried(true);
      return;
    }
    const value = props.field.normalize?.(draft()) ?? draft().trim();
    if (!(await props.add(value))) return;
    setDraft('');
    setTried(false);
    if (props.canAdd) focusField();
    else props.onClose();
  };

  return (
    <div
      class="flex w-full min-w-0 flex-col"
      // The hosting menu would otherwise send Tab to its last control.
      // It also takes Home, End and the vertical arrows as menu navigation,
      // which keeps them from moving the caret in the field.
      on:keydown={(event) => {
        if (event.key === 'Tab') event.stopPropagation();
        if (event.target === input() && CARET_KEYS.includes(event.key)) {
          event.stopPropagation();
        }
      }}
    >
      <Show when={props.canAdd}>
        <div class="flex min-w-0 flex-col gap-1.5 border-b border-edge-muted p-2">
          <form
            class="flex min-w-0 items-center gap-2"
            aria-label={props.field.formLabel}
            onSubmit={(event) => {
              event.preventDefault();
              fireAndForget(add(), 'crm');
            }}
          >
            <Input
              ref={setInput}
              type={props.field.type}
              inputMode={props.field.inputMode}
              size="sm"
              required
              maxLength={props.field.maxLength}
              aria-label={props.field.label}
              aria-invalid={shownProblem() ? true : undefined}
              aria-describedby={shownProblem() ? problemId : undefined}
              placeholder={props.field.placeholder}
              value={draft()}
              readOnly={props.saving}
              autocomplete="off"
              autocapitalize="off"
              spellcheck={false}
              data-1p-ignore
              class={cn(
                'min-w-0 flex-1',
                props.field.private && 'ph-no-capture'
              )}
              onInput={(event) => {
                const typed = props.field.typed;
                setDraft(
                  typed
                    ? inputFiltered(event, typed)
                    : event.currentTarget.value
                );
                props.clearError();
              }}
              onCompositionEnd={(event) => {
                const typed = props.field.typed;
                if (typed) setDraft(fieldFiltered(event.currentTarget, typed));
              }}
              onPaste={(event) => {
                const normalize = props.field.normalize;
                if (!normalize || props.saving) return;
                pasteNormalized(event, normalize, (value) => {
                  setDraft(value);
                  props.clearError();
                });
              }}
              onBlur={() => {
                // Switching windows is not leaving the field.
                if (!document.hasFocus()) return;
                const value = props.field.normalize?.(draft());
                if (value && value !== draft()) setDraft(value);
                else if (problem()) setTried(true);
              }}
            />
            <Button
              variant="secondary"
              size="sm"
              type="submit"
              // Pressable while saving or invalid, so focus stays; the save
              // ignores presses, and an invalid draft says why.
              aria-disabled={props.saving || blocked() ? true : undefined}
              data-disabled={props.saving || blocked() ? '' : undefined}
              // On touch the field keeps focus, so the keyboard stays up for
              // the next value.
              onPointerDown={keepTouchFocus}
              onMouseDown={keepTouchFocus}
            >
              {props.saving ? t('crm.savingContact') : t('common.add')}
            </Button>
          </form>
          <Show
            when={shownProblem()}
            fallback={
              <Show when={props.field.help}>
                {(help) => <p class="px-1 text-xs text-ink-muted">{help()}</p>}
              </Show>
            }
          >
            {(message) => (
              <p id={problemId} role="alert" class="px-1 text-xs text-failure">
                {message()}
              </p>
            )}
          </Show>
        </div>
      </Show>
      <Show when={props.values.length > 0}>
        {/* The rows scroll under the field; the popover's own height cap
            doesn't reach this list through its wrappers. */}
        <ul
          class="flex max-h-72 min-w-0 flex-col gap-0.5 overflow-y-auto p-1"
          aria-label={props.listLabel}
        >
          <For each={props.values}>
            {(value) => <li class="min-w-0">{props.row(value, focusField)}</li>}
          </For>
        </ul>
      </Show>
      <Show when={props.error}>
        {(message) => (
          <p
            role="alert"
            class="border-t border-edge-muted px-3 py-2 text-sm text-failure"
          >
            {message()}
          </p>
        )}
      </Show>
    </div>
  );
}
