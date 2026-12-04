/**
 * Home ▸ Font's size box: PowerPoint lets you type any size (10.5, 13), so
 * it keeps a number field, framed as a select with its list of standard
 * sizes. The arrow keys step through those sizes.
 */

import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { Popover } from '@kobalte/core/popover';
import { Dropdown, selectTriggerClasses } from '@ui';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { FONT_SIZES, stepFontSize } from '../../core/formatting';

const LIST_ID = 'pptx-font-size-list';

/** Font size box: type any size or pick a standard one. */
export function FontSizePicker(props: {
  value?: number;
  disabled?: boolean;
  /** Applies a size; settles once applied (it then refocuses the text). */
  onPick: (size: number) => Promise<unknown>;
}) {
  const [open, setOpen] = createSignal(false);
  let input!: HTMLInputElement;
  const shown = createMemo(() =>
    props.value === undefined ? '' : String(Math.round(props.value * 10) / 10)
  );
  const commit = () => {
    const text = input.value.trim();
    const n = Number.parseFloat(text);
    if (text !== shown() && Number.isFinite(n) && n >= 1 && n <= 4000)
      fireAndForget(props.onPick(Math.round(n * 2) / 2), 'pptx-font-size');
    else input.value = shown();
  };
  const pick = (size: number) => {
    setOpen(false);
    input.value = String(size);
    fireAndForget(props.onPick(size), 'pptx-font-size');
  };
  // Applying a size hands the keyboard back to the text; an arrow step
  // keeps it here, so the next arrow steps again.
  let stepping = false;
  const step = async (size: number) => {
    stepping = true;
    input.value = String(size);
    try {
      await props.onPick(size);
    } finally {
      stepping = false;
    }
    input.focus();
    input.select();
  };
  return (
    <Popover
      open={open()}
      onOpenChange={setOpen}
      placement="bottom-start"
      gutter={4}
    >
      <Popover.Anchor
        class={selectTriggerClasses(
          'h-7 w-[4.25rem] gap-0 rounded-md px-0 text-ink text-xs focus-within:ring-2 focus-within:ring-edge-muted'
        )}
        classList={{ 'opacity-50': props.disabled }}
      >
        <input
          ref={input}
          data-testid="pptx-font-size"
          aria-label="Font size"
          inputMode="decimal"
          disabled={props.disabled}
          class="h-full min-w-0 flex-1 bg-transparent pl-2 text-ink tabular-nums outline-none"
          value={shown()}
          onFocus={(e) => e.currentTarget.select()}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === 'Enter') {
              e.preventDefault();
              setOpen(false);
              commit();
            } else if (e.key === 'Escape') {
              input.value = shown();
              setOpen(false);
            } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault();
              const next = stepFontSize(
                // The size typed last, which may not have reached the
                // selection yet.
                Number.parseFloat(input.value) || props.value || FONT_SIZES[0],
                e.key === 'ArrowUp' ? 1 : -1
              );
              fireAndForget(step(next), 'pptx-font-size');
            }
          }}
          onBlur={(e) => {
            if (stepping) return;
            // A click into the list picks through the list instead.
            const next = e.relatedTarget as Node | null;
            if (next && document.getElementById(LIST_ID)?.contains(next))
              return;
            commit();
          }}
        />
        <button
          type="button"
          tabIndex={-1}
          aria-label="Font sizes"
          disabled={props.disabled}
          class="flex h-full items-center pr-1.5 pl-0.5 text-ink-extra-muted hover:text-ink"
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => setOpen((o) => !o)}
        >
          <CaretDownIcon class="size-3" />
        </button>
      </Popover.Anchor>
      <Popover.Portal>
        <Popover.Content
          id={LIST_ID}
          as={Dropdown.ContentFrame}
          role="listbox"
          aria-label="Font sizes"
          class="max-h-80 w-24 overflow-y-auto p-1.5 outline-none"
          onOpenAutoFocus={(e) => {
            // The keyboard stays in the size field; the list shows the
            // current size.
            e.preventDefault();
            const list = e.currentTarget;
            if (list instanceof HTMLElement)
              list
                .querySelector('[aria-selected="true"]')
                ?.scrollIntoView({ block: 'center' });
          }}
          onCloseAutoFocus={(e) => e.preventDefault()}
        >
          <For each={FONT_SIZES}>
            {(size) => (
              <Dropdown.ItemFrame
                role="option"
                aria-selected={size === props.value}
                data-testid="pptx-font-size-option"
                class="tabular-nums"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => pick(size)}
              >
                <span class="flex-1 text-ink">{size}</span>
                <Show when={size === props.value}>
                  <CheckIcon class="size-3.5 shrink-0 text-accent" />
                </Show>
              </Dropdown.ItemFrame>
            )}
          </For>
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}
