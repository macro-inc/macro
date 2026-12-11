import { t } from '@app/lib/i18n';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button, SendButton, Spinner, TextField } from '@ui';
import { createSignal, Show } from 'solid-js';

/**
 * Shared instruction row for asking Macro to write or rewrite something in
 * place: a new reply, a draft, CRM sharing rules. `error` is the failure line
 * shown under the field, with Try again.
 */
export function DraftReplyInput(props: {
  placeholder: string;
  submitLabel: string;
  writingLabel: string;
  instruction: string;
  writing: boolean;
  error?: string;
  disabled?: boolean;
  onSubmit: (instruction: string) => void;
  onCancel: () => void;
}) {
  const [text, setText] = createSignal(props.instruction);
  const submit = () => {
    if (!props.writing && !props.disabled) props.onSubmit(text().trim());
  };
  return (
    <Show
      when={!props.writing}
      fallback={
        <div
          class="flex min-h-10 min-w-0 items-center gap-2 text-sm text-ink-muted"
          role="status"
        >
          <Spinner size="sm" decorative />
          <span class="shrink-0">{props.writingLabel}</span>
          <Show when={props.instruction}>
            <span class="truncate text-ink-extra-muted ph-no-capture">
              “{props.instruction}”
            </span>
          </Show>
        </div>
      }
    >
      <div class="flex min-w-0 flex-col gap-1">
        <div class="flex min-w-0 items-center gap-2">
          {/* On the field's first line, however far the instruction wraps. */}
          <SparkleIcon
            class="mt-3 size-4 shrink-0 self-start text-violet-ink"
            aria-hidden="true"
          />
          <TextField
            value={text()}
            onChange={setText}
            class="min-w-0 flex-1"
            disabled={props.disabled}
          >
            <TextField.TextArea
              ref={(element: HTMLTextAreaElement) => {
                queueMicrotask(() => {
                  if (
                    element.isConnected &&
                    (!props.error || document.activeElement === document.body)
                  )
                    element.focus();
                });
              }}
              variant="embedded"
              class="max-h-40 ph-no-capture"
              rows={1}
              autoResize
              maxLength={4000}
              aria-label={props.placeholder}
              placeholder={props.placeholder}
              onKeyDown={(event: KeyboardEvent) => {
                if (event.isComposing || event.keyCode === 229) return;
                if (event.key === 'Escape') {
                  event.preventDefault();
                  event.stopPropagation();
                  props.onCancel();
                } else if (event.key === 'Enter' && !event.shiftKey) {
                  event.preventDefault();
                  event.stopPropagation();
                  submit();
                }
              }}
            />
          </TextField>
          <Button
            variant="ghost"
            size="icon-md"
            aria-label={t('emailThread.cancelDraftInstruction')}
            onClick={props.onCancel}
          >
            <XIcon class="size-4" />
          </Button>
          <SendButton
            tooltip={props.submitLabel}
            aria-label={props.submitLabel}
            disabled={props.disabled}
            onClick={submit}
          />
        </div>
        <Show when={props.error}>
          <div
            role="alert"
            class="flex items-center gap-2 text-sm text-ink-muted"
          >
            <span class="ph-no-capture">{props.error}</span>
            <Button
              variant="ghost"
              size="sm"
              disabled={props.disabled}
              onClick={submit}
            >
              {t('emailThread.draftReplyRetry')}
            </Button>
          </div>
        </Show>
      </div>
    </Show>
  );
}
