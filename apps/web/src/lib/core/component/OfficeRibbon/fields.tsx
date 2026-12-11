/**
 * Compact numeric fields and color-bar icons shared across office ribbon
 * groups and side panes.
 */

import { createEffect, type JSX, Show } from 'solid-js';

/**
 * A small number field that commits on Enter or blur. Arrow keys step it.
 */
export function NumberField(props: {
  label: string;
  value: number | undefined;
  onCommit: (value: number) => void;
  min?: number;
  max?: number;
  step?: number;
  /** Shown after the number ("pt", "°"). */
  unit?: string;
  width?: string;
  disabled?: boolean;
  testId?: string;
  precision?: number;
  /**
   * Commits a typed number even when it equals the value shown (zoom: typing
   * the Fit percentage sets that zoom, leaving Fit).
   */
  commitUnchanged?: boolean;
}) {
  const format = (value: number | undefined) =>
    value === undefined
      ? ''
      : String(
          Math.round(value * 10 ** (props.precision ?? 1)) /
            10 ** (props.precision ?? 1)
        );
  const shown = () => format(props.value);
  let input!: HTMLInputElement;
  /** Typed text not committed yet. */
  let dirty = false;
  // Mirrors the value into the field unless something typed is pending: an
  // edit landing meanwhile must not wipe it.
  createEffect(() => {
    const value = shown();
    if (!dirty) input.value = value;
  });
  /** Commits typed text (blur, Enter, or arrow steps); shows what was set. */
  const commit = (el: HTMLInputElement) => {
    if (!dirty) return;
    dirty = false;
    const n = Number.parseFloat(el.value);
    if (!Number.isFinite(n)) {
      el.value = shown();
      return;
    }
    const clamped = Math.min(
      props.max ?? Number.POSITIVE_INFINITY,
      Math.max(props.min ?? Number.NEGATIVE_INFINITY, n)
    );
    el.value = format(clamped);
    if (props.commitUnchanged || clamped !== props.value)
      props.onCommit(clamped);
  };
  return (
    <label
      class="flex h-7 items-center gap-1 rounded-md border border-edge-muted bg-input px-1.5 text-xs focus-within:border-accent"
      classList={{ 'opacity-50': props.disabled }}
      title={props.label}
    >
      <span class="sr-only">{props.label}</span>
      <input
        ref={input}
        type="text"
        inputmode="decimal"
        data-testid={props.testId}
        disabled={props.disabled}
        class="min-w-0 bg-transparent text-right text-ink tabular-nums outline-none"
        style={{ width: props.width ?? '2.5rem' }}
        onInput={() => {
          dirty = true;
        }}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            dirty = false;
            e.currentTarget.value = shown();
            // In a ribbon menu, Escape goes on to close the menu, which
            // hands the keyboard back; elsewhere the field lets go of it.
            if (!e.currentTarget.closest('[data-ribbon-menu]'))
              e.currentTarget.blur();
            return;
          }
          e.stopPropagation();
          if (e.key === 'Enter') {
            e.preventDefault();
            commit(e.currentTarget);
          } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
            e.preventDefault();
            const step = (props.step ?? 1) * (e.shiftKey ? 10 : 1);
            const base = dirty
              ? Number.parseFloat(e.currentTarget.value) || 0
              : (props.value ?? 0);
            e.currentTarget.value = String(
              base + (e.key === 'ArrowUp' ? step : -step)
            );
            dirty = true;
            commit(e.currentTarget);
          }
        }}
        onBlur={(e) => commit(e.currentTarget)}
      />
      <Show when={props.unit}>
        <span class="text-ink-muted">{props.unit}</span>
      </Show>
    </label>
  );
}

/** A colored bar under an icon showing the current color. */
export function ColorBarIcon(props: { icon: JSX.Element; color?: string }) {
  return (
    <span class="flex flex-col items-center">
      {props.icon}
      <span
        class="-mt-0.5 h-[3px] w-3.5 rounded-sm"
        style={{ background: props.color ?? 'currentColor' }}
      />
    </span>
  );
}
