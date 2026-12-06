import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { createMediaQuery } from '@solid-primitives/media';
import {
  Button,
  Card,
  ComposerSurface,
  InputGroup,
  SendButton,
  TextField,
} from '@ui';
import {
  createEffect,
  createSignal,
  createUniqueId,
  type JSX,
  onCleanup,
  Show,
} from 'solid-js';
import { isComposing } from './composing';

const EXAMPLES = [
  'routineDrafts.exampleMeetings',
  'routineDrafts.exampleInvoices',
  'routineDrafts.exampleTasks',
  'routineDrafts.exampleMentions',
] as const;

export type RoutinePromptControls = {
  value: string;
  disabled: boolean;
  pending: boolean;
  onInput(value: string): void;
  onKeyDown(event: KeyboardEvent): void;
  onSubmit(): void;
};

export type RoutinePromptRenderer = (
  controls: RoutinePromptControls
) => JSX.Element;

function InlineRoutinePrompt(props: RoutinePromptControls) {
  const [example, setExample] = createSignal(0);
  const [focused, setFocused] = createSignal(false);
  const reducedMotion = createMediaQuery('(prefers-reduced-motion: reduce)');

  createEffect(() => {
    if (focused() || props.value || props.disabled || reducedMotion()) return;
    const rotation = window.setInterval(() => {
      setExample((current) => (current + 1) % EXAMPLES.length);
    }, 5500);
    onCleanup(() => window.clearInterval(rotation));
  });

  return (
    <ComposerSurface
      as="div"
      class="rounded-full keyboard:has-[:focus-visible]:ring-2 keyboard:has-[:focus-visible]:ring-edge-focus"
    >
      <InputGroup size="xl" variant="bare">
        <InputGroup.Input
          aria-label={t('routineDrafts.describe')}
          class="ps-4 placeholder:text-composer-placeholder"
          value={props.value}
          placeholder={t('routineDrafts.tryExample', {
            example: t(EXAMPLES[example()] ?? EXAMPLES[0]),
          })}
          disabled={props.disabled}
          onInput={(event) => props.onInput(event.currentTarget.value)}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
          onKeyDown={props.onKeyDown}
        />
        <InputGroup.Addon align="inline-end">
          <SendButton
            appearance="composer"
            aria-label={t(
              props.pending
                ? 'routineDrafts.draftingRequest'
                : 'routineDrafts.draftIt'
            )}
            tooltip={t('routineDrafts.draftIt')}
            pending={props.pending}
            disabled={props.disabled || !props.value.trim()}
            onClick={props.onSubmit}
          />
        </InputGroup.Addon>
      </InputGroup>
    </ComposerSurface>
  );
}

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
  renderPrompt?: RoutinePromptRenderer;
}) {
  const headingId = createUniqueId();
  const [description, setDescription] = createSignal(props.initialValue ?? '');
  const [pending, setPending] = createSignal(false);
  const [error, setError] = createSignal(props.initialError);
  const disabled = () => !!props.disabled || pending();
  const submit = async () => {
    const text = description().trim();
    if (!text || disabled()) return;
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
  const handleSubmit = () => fireAndForget(submit(), 'routines');
  const onKeyDown = (event: KeyboardEvent) => {
    // An Enter that confirms an IME candidate is not a request. Touch
    // textareas use Enter for a new line.
    if (
      event.key === 'Enter' &&
      !event.shiftKey &&
      !isComposing(event) &&
      !isTouchDevice()
    ) {
      event.preventDefault();
      event.stopPropagation();
      handleSubmit();
    }
  };
  const controls: RoutinePromptControls = {
    get value() {
      return description();
    },
    get disabled() {
      return disabled();
    },
    get pending() {
      return pending();
    },
    onInput: setDescription,
    onKeyDown,
    onSubmit: handleSubmit,
  };
  return (
    <section
      aria-labelledby={props.inline ? headingId : undefined}
      aria-label={props.inline ? undefined : t('routineDrafts.describe')}
      class="grid gap-2"
    >
      <Show
        when={props.renderPrompt}
        fallback={
          <Show
            when={props.inline}
            fallback={
              <Card variant="filled" depth={3} class="relative">
                <TextField
                  value={description()}
                  onChange={setDescription}
                  disabled={disabled()}
                >
                  <TextField.Label class="sr-only">
                    {t('routineDrafts.describe')}
                  </TextField.Label>
                  <TextField.TextArea
                    autoResize
                    rows={2}
                    // Touch keeps the keyboard closed until the user taps the field.
                    autofocus={!isTouchDevice()}
                    class="min-h-28 border-transparent bg-transparent px-3.5 pb-12 pt-3 text-[15px] leading-[22px] not-touch:shadow-none"
                    placeholder={t('routineDrafts.describePlaceholder')}
                    onKeyDown={onKeyDown}
                  />
                </TextField>
                <div class="absolute bottom-2.5 right-2.5">
                  <Button
                    size="md"
                    variant="primary"
                    disabled={disabled() || !description().trim()}
                    onClick={handleSubmit}
                  >
                    <SparkleIcon class="size-3.5" aria-hidden="true" />
                    {pending()
                      ? t('routineDrafts.draftingRequest')
                      : t('routineDrafts.draftIt')}
                  </Button>
                </div>
              </Card>
            }
          >
            <h2 id={headingId} class="text-sm font-semibold text-ink">
              {t('routineDrafts.draftSection')}
            </h2>
            <InlineRoutinePrompt {...controls} />
          </Show>
        }
      >
        {(render) => render()(controls)}
      </Show>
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
