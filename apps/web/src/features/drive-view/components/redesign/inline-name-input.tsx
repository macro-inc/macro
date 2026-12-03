import { fireAndForget } from '@core/util/fireAndForget';
import { cn } from '@ui';
import { createSignal, onCleanup, onMount } from 'solid-js';
import { renameSelectionRange } from '../../core/drive-items';

export type InlineNameInputProps = {
  initialValue: string;
  isFolder: boolean;
  placeholder?: string;
  ariaLabel: string;
  disabled?: boolean;
  class?: string;
  onCommit: (nextName: string) => Promise<unknown> | void;
  onCancel: () => void;
};

/**
 * Where the field stands. While `settling`, just after it mounts, a menu that
 * closed to open it can still take focus back, so a blur refocuses it instead
 * of committing. A field `committing` or `closed` ignores Enter, Escape and
 * blur; a commit that settles without closing it hands it back to `editing`.
 * A field is also `closed` once it unmounts.
 */
type InlineNamePhase = 'settling' | 'editing' | 'committing' | 'closed';

/**
 * Finder-style inline name field. Auto-focuses on mount, selects only the
 * filename stem before the extension for files (and the whole name for
 * folders), commits on Enter or blur, and cancels on Escape.
 */
export function InlineNameInput(props: InlineNameInputProps) {
  const [value, setValue] = createSignal(props.initialValue);
  let inputRef: HTMLInputElement | undefined;
  let phase: InlineNamePhase = 'settling';
  let mountRaf: number | undefined;
  let settleTimer: ReturnType<typeof setTimeout> | undefined;

  const focusAndSelect = () => {
    const el = inputRef;
    if (!el || phase === 'committing' || phase === 'closed') return;
    el.focus();
    const { start, end } = renameSelectionRange(
      props.initialValue,
      props.isFolder
    );
    el.setSelectionRange(start, end);
  };

  onMount(() => {
    focusAndSelect();
    // Guard against Kobalte Dropdown/ContextMenu focus-restoration firing right
    // after onSelect closes the menu and stealing focus back to the trigger.
    mountRaf = requestAnimationFrame(() => {
      if (
        document.activeElement !== inputRef &&
        value() === props.initialValue
      ) {
        focusAndSelect();
      }
      settleTimer = setTimeout(() => {
        if (
          document.activeElement !== inputRef &&
          value() === props.initialValue
        ) {
          focusAndSelect();
        }
        if (phase === 'settling') phase = 'editing';
      }, 60);
    });
  });

  onCleanup(() => {
    phase = 'closed';
    if (mountRaf !== undefined) cancelAnimationFrame(mountRaf);
    if (settleTimer !== undefined) clearTimeout(settleTimer);
  });

  // A commit that settles without unmounting the field (it failed, or the
  // owner kept the field open) hands the field back, so Enter retries, Escape
  // cancels and blur commits again. A field that went away while its write
  // ran (Drive moved on) has nothing to retry, so its edit closes instead,
  // rather than lingering off screen. The owner still sees the rejection.
  const awaitCommit = async (pending: Promise<unknown>) => {
    try {
      await pending;
    } finally {
      if (phase === 'closed') {
        props.onCancel();
      } else {
        phase = 'editing';
        if (inputRef?.isConnected) inputRef.focus();
      }
    }
  };

  const isOpen = () => phase === 'settling' || phase === 'editing';

  const commit = () => {
    if (!isOpen() || props.disabled) return;
    const trimmed = value().trim();
    if (!trimmed) {
      phase = 'closed';
      props.onCancel();
      return;
    }
    phase = 'committing';
    const result = props.onCommit(trimmed);
    if (result instanceof Promise) {
      fireAndForget(awaitCommit(result), 'drive-inline-name');
    }
  };

  const cancel = () => {
    if (!isOpen()) return;
    phase = 'closed';
    props.onCancel();
  };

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
        if (event.key === 'Enter') {
          event.preventDefault();
          commit();
        } else if (event.key === 'Escape') {
          event.preventDefault();
          cancel();
        }
      }}
      onBlur={() => {
        if (phase === 'settling') {
          focusAndSelect();
          return;
        }
        commit();
      }}
    />
  );
}
