/**
 * Building blocks of the ribbon: compact buttons, labelled groups, popover
 * panels, color pickers, and numeric fields. Presentational.
 */

import CaretDown from '@icon/system/regular/caret-down.svg';
import Eyedropper from '@icon/system/regular/eyedropper.svg';
import { Popover } from '@kobalte/core/popover';
import { cn } from '@ui';
import {
  Button,
  type ButtonProps,
  type ButtonTooltip,
} from '@ui/components/Button';
import {
  children,
  createContext,
  createEffect,
  createSignal,
  For,
  type JSX,
  Show,
  splitProps,
  useContext,
} from 'solid-js';
import type { Swatch } from '../../core/palette';

/** An icon button; `aria-pressed` shows a pressed state. */
export function RibbonButton(props: ButtonProps) {
  const [local, rest] = splitProps(props, ['aria-pressed', 'class']);
  return (
    <Button
      variant={local['aria-pressed'] ? 'primary' : 'ghost'}
      size="icon-sm"
      aria-pressed={local['aria-pressed']}
      class={cn('size-7 rounded-md p-1', local.class)}
      {...rest}
    />
  );
}

/**
 * How the ribbon fits its open tab: each group registers itself, and the
 * ribbon collapses whole groups to icons, rightmost first, while the tab
 * doesn't fit (`createRibbonFit`). Controls outside a ribbon (panels,
 * dialogs) have none and never collapse.
 */
export interface RibbonLayout {
  /**
   * Adds a group for as long as its owner lives; returns its id. `element`
   * places it: groups collapse in their order on screen, whenever they mount.
   */
  register: (label: string, element: () => HTMLElement | undefined) => string;
  collapsed: (id: string) => boolean;
}

export const RibbonLayoutContext = createContext<RibbonLayout>();

/** Whether the group around a control shows only icons. */
const RibbonCompactContext = createContext<() => boolean>(() => false);

/**
 * A caption the ribbon hides while its group is collapsed; the control keeps
 * its icon, its accessible name, and gets its tooltip back (`captionTooltip`).
 */
export function RibbonCaption(props: { children: JSX.Element }) {
  const compact = useContext(RibbonCompactContext);
  return (
    <Show when={!compact()}>
      <span>{props.children}</span>
    </Show>
  );
}

/**
 * A control's tooltip: none while its caption shows (it would only repeat
 * it), as in PowerPoint; icon-only controls and hidden captions keep it. A
 * disabled control keeps it too, since there it says why.
 */
function captionTooltip(
  tooltip: ButtonTooltip | undefined,
  captionShown: boolean,
  disabled: boolean | undefined
): ButtonTooltip | undefined {
  if (tooltip === undefined) return undefined;
  const options = typeof tooltip === 'string' ? { content: tooltip } : tooltip;
  return {
    ...options,
    disabled: (captionShown && !disabled) || options.disabled,
  };
}

/**
 * A button with an icon and a short caption. Its box fits its caption
 * (`sm`, not the square `icon-sm`). Text beside an icon collapses in compact
 * mode; a caption with no icon always shows.
 */
export function RibbonTextButton(props: ButtonProps) {
  const [local, rest] = splitProps(props, ['class', 'children', 'tooltip']);
  const compact = useContext(RibbonCompactContext);
  const content = children(() => local.children);
  const parts = () => content.toArray();
  const hasIcon = () => parts().some((part) => typeof part !== 'string');
  const hasCaption = () => parts().some((part) => typeof part === 'string');
  return (
    <Button
      variant="ghost"
      size="sm"
      class={cn('h-7 min-h-0 gap-1 rounded-md px-1.5 text-xs', local.class)}
      tooltip={captionTooltip(
        local.tooltip,
        hasCaption() && !(hasIcon() && compact()),
        rest.disabled
      )}
      {...rest}
    >
      <For each={parts()}>
        {(part) =>
          typeof part === 'string' && hasIcon() ? (
            <RibbonCaption>{part}</RibbonCaption>
          ) : (
            part
          )
        }
      </For>
    </Button>
  );
}

/** A labelled cluster of controls, divided from the next. */
export function RibbonGroup(props: { label: string; children: JSX.Element }) {
  const layout = useContext(RibbonLayoutContext);
  let element: HTMLDivElement | undefined;
  const id = layout?.register(props.label, () => element);
  const compact = () => id !== undefined && !!layout?.collapsed(id);
  return (
    <div
      ref={element}
      role="group"
      data-collapsed={compact()}
      aria-label={props.label}
      class="flex shrink-0 items-center gap-0.5 border-edge-muted border-r pr-1.5 pl-1 last:border-r-0"
    >
      <RibbonCompactContext.Provider value={compact}>
        {props.children}
      </RibbonCompactContext.Provider>
    </div>
  );
}

/**
 * A button that opens a floating panel. The panel is portaled, so it is
 * never clipped by the scrolling ribbon.
 */
export function RibbonPopover(props: {
  label: string;
  /** Omitted for a text-only trigger, whose caption never collapses. */
  icon?: JSX.Element;
  text?: string;
  disabled?: boolean;
  testId?: string;
  class?: string;
  placement?: 'bottom-start' | 'bottom-end' | 'bottom';
  children: (close: () => void) => JSX.Element;
}) {
  const [open, setOpen] = createSignal(false);
  const compact = useContext(RibbonCompactContext);
  const captionShown = () =>
    !!props.text && !(props.icon !== undefined && compact());
  return (
    <Popover
      open={open()}
      onOpenChange={setOpen}
      placement={props.placement ?? 'bottom-start'}
      gutter={4}
    >
      <Popover.Trigger
        aria-label={props.label}
        as={Button}
        variant="ghost"
        size="sm"
        class="h-7 min-h-0 gap-0.5 rounded-md px-1.5 text-xs"
        tooltip={captionTooltip(props.label, captionShown(), props.disabled)}
        disabled={props.disabled}
        data-testid={props.testId}
      >
        {/* The label names the button; a glyph icon (Aa, A⁺) is decoration. */}
        <span aria-hidden="true" class="contents">
          {props.icon}
        </span>
        <Show when={props.text}>
          {(text) => (
            <Show when={props.icon !== undefined} fallback={text()}>
              <RibbonCaption>{text()}</RibbonCaption>
            </Show>
          )}
        </Show>
        <CaretDown class="size-2.5 opacity-60" />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          aria-label={props.label}
          class={cn(
            'menu-surface z-action-menu p-2 text-xs outline-none',
            props.class
          )}
          onCloseAutoFocus={(e) => e.preventDefault()}
        >
          {props.children(() => setOpen(false))}
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}

/** A row of menu-like actions inside a popover. */
export function PopoverItem(props: {
  label: string;
  icon?: JSX.Element;
  hint?: string;
  active?: boolean;
  disabled?: boolean;
  testId?: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      data-testid={props.testId}
      disabled={props.disabled}
      class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-ink text-xs hover:bg-ink/5 disabled:opacity-50"
      classList={{ 'bg-accent-bg text-accent': props.active }}
      onClick={() => props.onClick()}
    >
      <span class="flex size-4 shrink-0 items-center justify-center">
        {props.icon}
      </span>
      <span class="flex-1">{props.label}</span>
      <Show when={props.hint}>
        <span class="text-ink-muted">{props.hint}</span>
      </Show>
    </button>
  );
}

export function PopoverLabel(props: { children: JSX.Element }) {
  return (
    <div class="px-1 pt-1 pb-1 font-medium text-ink-muted text-xs">
      {props.children}
    </div>
  );
}

/** The browser's screen color picker (Chromium), where there is one. */
interface EyeDropperApi {
  open: () => Promise<{ sRGBHex: string }>;
}
const eyeDropper = (): (new () => EyeDropperApi) | undefined =>
  (window as unknown as { EyeDropper?: new () => EyeDropperApi }).EyeDropper;

/** `#rrggbb` or `rgb(r, g, b)` as `RRGGBB`. */
function toHex(css: string): string | undefined {
  const hex = /^#?([0-9a-f]{6})$/i.exec(css.trim());
  if (hex) return hex[1].toUpperCase();
  const rgb = /^rgba?\((\d+),\s*(\d+),\s*(\d+)/i.exec(css.trim());
  if (!rgb) return undefined;
  return rgb
    .slice(1, 4)
    .map((v) => Math.min(255, Number(v)).toString(16).padStart(2, '0'))
    .join('')
    .toUpperCase();
}

const RECENT_KEY = 'pptx-recent-colors';
const isHex = (v: unknown): v is string =>
  typeof v === 'string' && /^[0-9A-F]{6}$/.test(v);
function loadRecent(): string[] {
  try {
    const stored: unknown = JSON.parse(
      localStorage.getItem(RECENT_KEY) ?? '[]'
    );
    return Array.isArray(stored) ? stored.filter(isHex).slice(0, 10) : [];
  } catch {
    return [];
  }
}
/** Custom colors picked lately (More colors, Eyedropper), newest first. */
const [recentColors, setRecentColors] = createSignal<string[]>(loadRecent());
function rememberColor(hex: string) {
  const next = [hex, ...recentColors().filter((c) => c !== hex)].slice(0, 10);
  setRecentColors(next);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(next));
  } catch {
    // Storage may be unavailable (private windows); the session keeps them.
  }
}

/**
 * PowerPoint's color picker: theme grid, standard colors, recent colors,
 * none, custom, and the Eyedropper.
 */
export function ColorPicker(props: {
  themeGrid: Swatch[][];
  standard: Swatch[];
  onPick: (value: string | null) => void;
  /** Label of the "no color" choice; omitted when there is none. */
  noneLabel?: string;
  testId?: string;
}) {
  let custom!: HTMLInputElement;
  /** A color from More colors or the Eyedropper (`#rrggbb` or `rgb(…)`). */
  const pickCustom = (css: string) => {
    const hex = toHex(css);
    if (!hex) return;
    rememberColor(hex);
    props.onPick(hex);
  };
  const swatch = (s: Swatch) => (
    <button
      type="button"
      title={s.label}
      aria-label={s.label}
      class="size-4 border border-edge-muted hover:outline hover:outline-2 hover:outline-accent"
      style={{ background: s.css }}
      onClick={() => props.onPick(s.value)}
    />
  );
  return (
    <div class="flex w-52 flex-col gap-1.5" data-testid={props.testId}>
      <Show when={props.noneLabel}>
        <PopoverItem
          label={props.noneLabel!}
          icon={
            <span class="block size-3.5 border border-edge bg-[linear-gradient(to_top_right,transparent_45%,red_45%,red_55%,transparent_55%)]" />
          }
          onClick={() => props.onPick(null)}
        />
      </Show>
      <Show when={props.themeGrid.length > 0}>
        <PopoverLabel>Theme colors</PopoverLabel>
        <div class="flex justify-between px-1">
          <For each={props.themeGrid}>
            {(column) => (
              <div class="flex flex-col gap-0.5">
                {swatch(column[0])}
                <div class="mt-1 flex flex-col">
                  <For each={column.slice(1)}>{swatch}</For>
                </div>
              </div>
            )}
          </For>
        </div>
      </Show>
      <PopoverLabel>Standard colors</PopoverLabel>
      <div class="flex justify-between px-1">
        <For each={props.standard}>{swatch}</For>
      </div>
      <Show when={recentColors().length > 0}>
        <PopoverLabel>Recent colors</PopoverLabel>
        <div class="flex gap-[5px] px-1" data-testid="pptx-recent-colors">
          <For each={recentColors()}>
            {(hex) => swatch({ value: hex, css: `#${hex}`, label: `#${hex}` })}
          </For>
        </div>
      </Show>
      <PopoverItem
        label="More colors…"
        icon={
          <span class="block size-3.5 rounded-full bg-[conic-gradient(red,yellow,lime,cyan,blue,magenta,red)]" />
        }
        onClick={() => custom.click()}
      />
      <Show when={eyeDropper()}>
        {(EyeDropper) => (
          <PopoverItem
            label="Eyedropper"
            icon={<Eyedropper class="size-4" />}
            testId="pptx-eyedropper"
            onClick={() => {
              const Ctor = EyeDropper();
              new Ctor()
                .open()
                .then(({ sRGBHex }) => pickCustom(sRGBHex))
                // Escape cancels the pick.
                .catch(() => {});
            }}
          />
        )}
      </Show>
      <input
        ref={custom}
        type="color"
        class="sr-only"
        tabIndex={-1}
        data-testid="pptx-more-colors"
        onChange={(e) => pickCustom(e.currentTarget.value)}
      />
    </div>
  );
}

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
    if (clamped !== props.value) props.onCommit(clamped);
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
          e.stopPropagation();
          if (e.key === 'Enter') {
            e.preventDefault();
            commit(e.currentTarget);
          } else if (e.key === 'Escape') {
            dirty = false;
            e.currentTarget.value = shown();
            e.currentTarget.blur();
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
