import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Button, Card, TextField } from '@ui';
import { createSignal, Show } from 'solid-js';
import { isComposing } from './composing';

/** Describe a routine in words and let AI draft its triggers and steps. */
export function RoutineDescribe(props: {
  /** Resolves to an error message, or nothing once the draft is applied. */
  onDescribe(description: string): Promise<string | undefined>;
  /** A description to revise, e.g. the one the current draft came from. */
  initialValue?: string;
  /** Why the request in `initialValue` couldn't be drafted. */
  initialError?: string;
  disabled?: boolean;
  /** A compact form embedded in the routines overview. */
  inline?: boolean;
}) {
  const [description, setDescription] = createSignal(props.initialValue ?? '');
  const [pending, setPending] = createSignal(false);
  const [error, setError] = createSignal(props.initialError);
  const submit = async () => {
    const text = description().trim();
    if (!text || pending()) return;
    setPending(true);
    setError(undefined);
    try {
      const failure = await props.onDescribe(text);
      setError(failure);
      if (!failure) setDescription('');
    } finally {
      setPending(false);
    }
  };
  return (
    <section aria-label={t('routineDrafts.describe')} class="grid gap-2">
      <Card
        variant={props.inline ? 'raised' : 'filled'}
        depth={props.inline ? undefined : 3}
        class={
          props.inline ? 'flex-row items-center gap-2 px-3 py-2' : 'relative'
        }
      >
        <TextField
          class={props.inline ? 'min-w-0 flex-1' : undefined}
          value={description()}
          onChange={setDescription}
          disabled={props.disabled || pending()}
        >
          <TextField.Label class="sr-only">
            {t('routineDrafts.describe')}
          </TextField.Label>
          <TextField.TextArea
            autoResize={!props.inline}
            rows={props.inline ? 1 : 2}
            // Phones focus on intent: the keyboard would cover the templates.
            autofocus={!props.inline && !isTouchDevice()}
            variant={props.inline ? 'embedded' : 'default'}
            class={
              props.inline
                ? 'max-h-32 field-sizing-content keyboard:focus-visible:rounded-sm keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-focus'
                : 'min-h-28 border-transparent bg-transparent px-3.5 pb-12 pt-3 text-[15px] leading-[22px] not-touch:shadow-none'
            }
            placeholder={t(
              props.inline
                ? 'routineDrafts.inlinePlaceholder'
                : 'routineDrafts.describePlaceholder'
            )}
            onKeyDown={(event: KeyboardEvent) => {
              // Enter that confirms an IME candidate isn't a request yet, and
              // on touch Enter is a new line: the button drafts.
              if (
                event.key === 'Enter' &&
                !event.shiftKey &&
                !isComposing(event) &&
                !isTouchDevice()
              ) {
                event.preventDefault();
                event.stopPropagation();
                fireAndForget(submit(), 'routines');
              }
            }}
          />
        </TextField>
        <div
          class={props.inline ? 'shrink-0' : 'absolute bottom-2.5 right-2.5'}
        >
          <Button
            size={props.inline ? 'sm' : 'md'}
            variant="primary"
            disabled={props.disabled || pending() || !description().trim()}
            onClick={() => fireAndForget(submit(), 'routines')}
          >
            <SparkleIcon class="size-3.5" />
            {pending()
              ? t('routineDrafts.draftingRequest')
              : t('routineDrafts.draftIt')}
          </Button>
        </div>
      </Card>
      <Show when={error()}>
        {(message) => (
          <span role="alert" class="px-1 pt-3 text-xs text-failure">
            {message()}
          </span>
        )}
      </Show>
    </section>
  );
}

import { t } from '@app/lib/i18n';
