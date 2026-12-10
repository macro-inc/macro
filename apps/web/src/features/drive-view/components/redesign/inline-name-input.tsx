import { fireAndForget } from '@core/util/fireAndForget';
import { createSolidMachine } from '@macro-inc/machine/solid';
import { cn } from '@ui';
import { createSignal, onCleanup, onMount } from 'solid-js';
import { match, P } from 'ts-pattern';
import { renameSelectionRange } from '../../core/drive-items';
import {
  INLINE_NAME_FIELD_INITIAL,
  type InlineNameFieldCommand,
  type InlineNameFieldEvent,
  type InlineNameFieldState,
  inlineNameFieldDef,
} from '../../core/inline-name-field';

export type InlineNameInputProps = {
  initialValue: string;
  isFolder: boolean;
  placeholder?: string;
  ariaLabel: string;
  disabled?: boolean;
  class?: string;
  /**
   * False keeps a named field open when it loses focus, so only Enter
   * commits; an empty one still closes. For a dialog whose Cancel the
   * keyboard can reach by Tab.
   */
  commitOnBlur?: boolean;
  onCommit: (nextName: string) => Promise<unknown> | void;
  onCancel: () => void;
};

/**
 * Finder-style inline name field. Auto-focuses on mount, selects only the
 * filename stem before the extension for files (and the whole name for
 * folders), commits on Enter or blur (unless `commitOnBlur` is false), and
 * cancels on Escape or an empty blur. Its states live
 * in `core/inline-name-field.ts`; this component runs the settling window,
 * focus and the write.
 */
export function InlineNameInput(props: InlineNameInputProps) {
  const [value, setValue] = createSignal(props.initialValue);
  let inputRef: HTMLInputElement | undefined;
  let mounted = true;

  const focusAndSelect = () => {
    const el = inputRef;
    if (!el) return;
    el.focus();
    const { start, end } = renameSelectionRange(
      props.initialValue,
      props.isFolder
    );
    el.setSelectionRange(start, end);
  };

  // Kobalte's Dropdown/ContextMenu focus restoration can fire right after
  // onSelect closes the menu and steal focus back to the trigger.
  const takeFocusBack = () => {
    if (document.activeElement !== inputRef && value() === props.initialValue)
      focusAndSelect();
  };

  // A field that went away while its write ran (Drive moved on) has nothing
  // to retry, so its edit closes instead of lingering off screen. The owner
  // still sees the rejection.
  const awaitWrite = async (pending: Promise<unknown>) => {
    try {
      await pending;
    } finally {
      if (mounted) machine.dispatch({ t: 'write-settled' });
      else props.onCancel();
    }
  };

  const machine = createSolidMachine<
    InlineNameFieldState,
    InlineNameFieldEvent,
    InlineNameFieldCommand
  >({
    initial: INLINE_NAME_FIELD_INITIAL,
    def: inlineNameFieldDef,
    scopes: {
      // Taking focus back can blur the field at once, which starts a fresh
      // window and ends this one: check it is still live after each refocus.
      settling: (_state, dispatch) => {
        let live = true;
        let settleTimer: ReturnType<typeof setTimeout> | undefined;
        const frame = requestAnimationFrame(() => {
          takeFocusBack();
          if (!live) return;
          settleTimer = setTimeout(() => {
            takeFocusBack();
            if (live) dispatch({ t: 'settled' });
          }, 60);
        });
        return () => {
          live = false;
          cancelAnimationFrame(frame);
          if (settleTimer !== undefined) clearTimeout(settleTimer);
        };
      },
    },
    execute: (command) => {
      match(command)
        .with({ t: 'select-name' }, focusAndSelect)
        .with({ t: 'focus' }, () => {
          if (inputRef?.isConnected) inputRef.focus();
        })
        .with({ t: 'write', name: P.select() }, (name) => {
          const result = props.onCommit(name);
          if (result instanceof Promise)
            fireAndForget(awaitWrite(result), 'drive-inline-name');
        })
        .with({ t: 'cancel' }, () => props.onCancel())
        .exhaustive();
    },
  });

  onMount(focusAndSelect);
  onCleanup(() => {
    mounted = false;
  });

  const submission = () => ({
    name: value().trim(),
    disabled: Boolean(props.disabled),
  });

  return (
    <input
      ref={inputRef}
      type="text"
      aria-label={props.ariaLabel}
      placeholder={props.placeholder}
      disabled={props.disabled}
      value={value()}
      data-blocks-navigation
      class={cn(
        'h-7 min-w-0 flex-1 rounded-md border border-edge-focus bg-surface px-2 text-sm font-medium text-ink shadow-xs outline-none ring-2 ring-accent/20 placeholder:text-ink-subtle',
        props.class
      )}
      onClick={(event) => event.stopPropagation()}
      onDblClick={(event) => event.stopPropagation()}
      onPointerDown={(event) => event.stopPropagation()}
      onInput={(event) => setValue(event.currentTarget.value)}
      onKeyDown={(event) => {
        event.stopPropagation();
        // Keys that pick an input method's candidate belong to it.
        if (event.isComposing) return;
        if (event.key === 'Enter') {
          event.preventDefault();
          machine.dispatch({ t: 'enter', ...submission() });
        } else if (event.key === 'Escape') {
          event.preventDefault();
          machine.dispatch({ t: 'escape' });
        }
      }}
      onBlur={() => {
        const commit = submission();
        if (props.commitOnBlur !== false || !commit.name)
          machine.dispatch({ t: 'blur', ...commit });
      }}
    />
  );
}
