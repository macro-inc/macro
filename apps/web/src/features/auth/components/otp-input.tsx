import { cn } from '@ui';
import {
  createEffect,
  createSignal,
  Index,
  on,
  onCleanup,
  onMount,
} from 'solid-js';
import { EMAIL_CODE_LENGTH } from '../core/email-code';

/**
 * Segmented one-time-code input: one visible box per character, backed by a
 * single invisible input stretched over them — so focus, paste, backspace,
 * and `autocomplete="one-time-code"` all behave like a native field while
 * the boxes just render its value. The active box (where the next character
 * lands) carries the focus ring.
 */
export function OtpInput(props: {
  length?: number;
  value: string;
  disabled?: boolean;
  onInput: (value: string) => void;
  onComplete?: (value: string) => void;
}) {
  const length = () => props.length ?? EMAIL_CODE_LENGTH;
  let inputEl: HTMLInputElement | undefined;
  const [focused, setFocused] = createSignal(false);

  onMount(() => {
    // The Stepper's outin Transition mounts this JSX before attaching it to
    // the document, so poll until connected — cancelled on unmount, or a
    // node discarded before attaching would keep the rAF loop alive.
    let cancelled = false;
    onCleanup(() => {
      cancelled = true;
    });
    const focusWhenConnected = () => {
      if (cancelled || !inputEl) return;
      if (inputEl.isConnected) inputEl.focus({ preventScroll: true });
      else requestAnimationFrame(focusWhenConnected);
    };
    focusWhenConnected();
  });

  // Disabling the input while a code is checked drops its focus, and with it
  // the phone keyboard; take it back so a rejected code can be retyped.
  createEffect(
    on(
      () => props.disabled,
      (disabled, wasDisabled) => {
        if (wasDisabled && !disabled) inputEl?.focus({ preventScroll: true });
      },
      { defer: true }
    )
  );

  const activeIndex = () => Math.min(props.value.length, length() - 1);

  // Strip separators before limiting the length so formatted pastes keep
  // every code character.
  const handleInput = (el: HTMLInputElement) => {
    const value = el.value.replace(/[^a-zA-Z0-9]/g, '').slice(0, length());
    if (el.value !== value) el.value = value;
    props.onInput(value);
    if (value.length === length()) props.onComplete?.(value);
  };

  return (
    <div class="relative">
      <input
        ref={(el) => {
          inputEl = el;
        }}
        type="text"
        inputMode="text"
        autocapitalize="off"
        autocorrect="off"
        spellcheck={false}
        autocomplete="one-time-code"
        data-1p-ignore
        data-lpignore="true"
        value={props.value}
        disabled={props.disabled}
        onInput={(e) => handleInput(e.currentTarget)}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        aria-label="One-time code"
        class="absolute inset-0 z-10 size-full cursor-text opacity-0"
      />
      <div class="flex gap-1 sm:gap-2">
        <Index each={Array.from({ length: length() })}>
          {(_, index) => (
            <div
              class={cn(
                'flex h-13 min-w-0 flex-1 items-center justify-center rounded-xl border bg-input text-base font-medium tabular-nums text-ink transition-colors sm:rounded-2xl sm:text-lg',
                focused() && index === activeIndex()
                  ? 'border-accent'
                  : 'border-edge'
              )}
            >
              {props.value[index] ?? ''}
            </div>
          )}
        </Index>
      </div>
    </div>
  );
}
