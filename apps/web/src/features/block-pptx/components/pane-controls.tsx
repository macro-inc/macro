/**
 * The building blocks of the editor's right-side panes: the pane shell
 * (title, close, tabs, scrolling body), collapsible sections, and the rows
 * every Format section lays out on one grid: a label column and a
 * fixed-width control column, with sliders filling the row between their
 * label and their number box.
 */

import type { Swatch } from '@core/component/OfficeRibbon/controls';
import {
  ColorPicker,
  NumberField,
} from '@core/component/OfficeRibbon/controls';
import CaretDown from '@icon/system/regular/caret-down.svg';
import X from '@icon/system/regular/x.svg';
import { Popover } from '@kobalte/core/popover';
import { Telemetry } from '@macro-inc/observability';
import { Button, Checkbox, Slider, Tabs } from '@ui';
import { Select, selectTriggerClasses } from '@ui/components/Select';
import {
  type Accessor,
  type Component,
  children,
  createContext,
  createSignal,
  type JSX,
  onCleanup,
  Show,
  useContext,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { swatchCss } from '../core/palette';

/** What a pane frame draws: a right-side pane's title, actions, tabs and body. */
export interface PaneFrameProps {
  title: string;
  testId: string;
  onClose: () => void;
  /** Buttons beside the title (Comments' New). */
  actions?: JSX.Element;
  /** A row under the title: the Format pane's tabs, a pane's toolbar. */
  tabs?: JSX.Element;
  children: JSX.Element;
}

/** A pane docked right of the slide, as in PowerPoint (desktop and tablet). */
export function SidePaneFrame(props: PaneFrameProps) {
  return (
    <aside
      class="flex w-80 shrink-0 flex-col border-edge-muted border-l bg-panel"
      data-testid={props.testId}
      aria-label={props.title}
    >
      <div class="flex h-10 shrink-0 items-center justify-between gap-2 pr-2 pl-4">
        <h2 class="min-w-0 flex-1 truncate font-semibold text-ink text-sm">
          {props.title}
        </h2>
        {props.actions}
        <Button
          aria-label="Close"
          tooltip="Close"
          size="icon-sm"
          variant="ghost"
          onClick={() => props.onClose()}
        >
          <X class="size-4 shrink-0" />
        </Button>
      </div>
      <Show when={props.tabs}>
        <div class="shrink-0 border-edge-muted border-b px-3 pb-2">
          {props.tabs}
        </div>
      </Show>
      <div class="flex min-h-0 flex-1 flex-col overflow-y-auto">
        {props.children}
      </div>
    </aside>
  );
}

/**
 * How right-side panes are framed: docked beside the slide, or (on phones,
 * chosen by the block's entry) a bottom sheet.
 */
export const PaneFrameContext = createContext<
  Accessor<Component<PaneFrameProps>>
>(() => SidePaneFrame);

/** A right-side pane: title, close button, optional tabs, scrolling body. */
export function PaneShell(props: PaneFrameProps) {
  const frame = useContext(PaneFrameContext);
  const tabs = children(() => props.tabs);
  const actions = children(() => props.actions);
  return (
    <Dynamic
      component={frame()}
      title={props.title}
      testId={props.testId}
      onClose={props.onClose}
      actions={actions()}
      tabs={tabs()}
    >
      {props.children}
    </Dynamic>
  );
}

/**
 * A collapsible section. A section that turns an effect on and off carries
 * its checkbox in the header, as Google Slides does.
 */
export function PaneGroup(props: {
  title: string;
  testId?: string;
  open?: boolean;
  /** An on/off switch for what the section formats (Shadow, Glow…). */
  toggle?: {
    checked: boolean;
    disabled?: boolean;
    onChange: (checked: boolean) => void;
  };
  children: JSX.Element;
}) {
  // Follows `open` (an effect switched on unfolds its section) until the
  // header is clicked.
  const [toggled, setToggled] = createSignal<boolean>();
  const open = () => toggled() ?? props.open ?? true;
  return (
    <section
      class="border-edge-muted border-b px-4 py-2"
      data-testid={props.testId}
    >
      <div class="flex h-8 items-center gap-2">
        <button
          type="button"
          class="flex min-w-0 flex-1 items-center gap-1.5 text-left font-semibold text-ink text-xs"
          aria-expanded={open()}
          onClick={() => setToggled(!open())}
        >
          <CaretDown
            class="size-3 shrink-0 text-ink-muted transition-transform"
            classList={{ 'rotate-180': !open() }}
          />
          <span class="truncate">{props.title}</span>
        </button>
        <Show when={props.toggle}>
          {(toggle) => (
            <Checkbox
              size="sm"
              checked={toggle().checked}
              disabled={toggle().disabled}
              onChange={(checked: boolean) => toggle().onChange(checked)}
            >
              <Checkbox.Control />
              <Checkbox.Label class="sr-only">
                Show {props.title.toLowerCase()}
              </Checkbox.Label>
            </Checkbox>
          )}
        </Show>
      </div>
      <Show when={open()}>
        <div class="flex flex-col gap-2 pt-1 pb-2">{props.children}</div>
      </Show>
    </section>
  );
}

/** A label and its control, on the pane's two-column grid. */
export function PaneRow(props: { label: string; children: JSX.Element }) {
  return (
    <div class="grid min-h-7 grid-cols-[minmax(0,1fr)_9rem] items-center gap-x-3 text-xs">
      <span class="truncate text-ink-muted">{props.label}</span>
      <div class="grid min-w-0 grid-cols-1 items-center">{props.children}</div>
    </div>
  );
}

/** A number box that fills the control column. */
export function PaneNumber(props: {
  label: string;
  value: number | undefined;
  onCommit: (value: number) => void;
  unit?: string;
  min?: number;
  max?: number;
  step?: number;
  precision?: number;
  disabled?: boolean;
  testId?: string;
}) {
  return (
    <PaneRow label={props.label}>
      <div class="grid w-full">
        <NumberField
          label={props.label}
          value={props.value}
          unit={props.unit}
          min={props.min}
          max={props.max}
          step={props.step}
          precision={props.precision}
          disabled={props.disabled}
          testId={props.testId}
          width="100%"
          onCommit={props.onCommit}
        />
      </div>
    </PaneRow>
  );
}

/**
 * Applies values while a slider is dragged, one engine call at a time; the
 * whole drag is one undo step. Each value carries the group of the drag it
 * came from, so a value still queued when the drag ends stays in its step.
 * `cancel` drops a queued value, so a slider that goes away (its selection
 * changed, the pane closed) writes nothing to what is selected next.
 */
function liveApplier(apply: (value: number, group?: string) => unknown) {
  let group: string | undefined;
  let drags = 0;
  let waiting: { value: number; group?: string } | undefined;
  let running: Promise<void> | undefined;
  const drain = async () => {
    while (waiting) {
      const next = waiting;
      waiting = undefined;
      try {
        await apply(next.value, next.group);
      } catch (error) {
        Telemetry.error(error, { surface: 'pptx-editor' });
      }
    }
    running = undefined;
  };
  return {
    start: () => {
      group = `pane-slider:${Date.now()}:${++drags}`;
    },
    end: () => {
      group = undefined;
    },
    set: (value: number) => {
      waiting = { value, group };
      running ??= drain();
    },
    cancel: () => {
      waiting = undefined;
    },
    flush: async () => {
      while (running) await running;
    },
  };
}

/**
 * A slider between its label and its number box, filling the row, as in
 * PowerPoint's format pane. Dragging applies live as one undo step; the
 * number box commits on Enter.
 */
export function PaneSlider(props: {
  label: string;
  /** In display units (percent, points, degrees). */
  value: number | undefined;
  min: number;
  max: number;
  step?: number;
  unit: string;
  disabled?: boolean;
  testId: string;
  onApply: (value: number, group?: string) => unknown;
  /**
   * Apply only once the drag ends, for edits that cannot share one undo
   * step across a drag.
   */
  onRelease?: boolean;
  /** Registers the drag's queued values, so commands wait for them. */
  registerPending?: (flush: () => Promise<unknown>) => () => void;
}) {
  const [dragging, setDragging] = createSignal<number>();
  const live = liveApplier(props.onApply);
  const unregister = props.registerPending?.(live.flush);
  onCleanup(() => {
    live.cancel();
    unregister?.();
  });
  const shown = () => dragging() ?? props.value;
  return (
    <div class="grid min-h-7 grid-cols-[5.5rem_minmax(0,1fr)_4.5rem] items-center gap-x-3 text-xs">
      <span class="truncate text-ink-muted">{props.label}</span>
      <Slider
        aria-label={props.label}
        minValue={props.min}
        maxValue={props.max}
        step={props.step ?? 1}
        value={[shown() ?? props.min]}
        disabled={props.disabled}
        onChange={([v]) => {
          if (v === undefined) return;
          if (dragging() === undefined) live.start();
          setDragging(v);
          if (!props.onRelease) live.set(v);
        }}
        onChangeEnd={([v]) => {
          if (props.onRelease && v !== undefined) props.onApply(v);
          live.end();
          setDragging(undefined);
        }}
      >
        <Slider.Track>
          <Slider.Fill />
          <Slider.Thumb>
            <Slider.Input />
          </Slider.Thumb>
        </Slider.Track>
      </Slider>
      <div class="grid">
        <NumberField
          label={props.label}
          unit={props.unit}
          value={shown()}
          min={props.min}
          max={props.max}
          step={props.step ?? 1}
          precision={1}
          width="100%"
          disabled={props.disabled}
          testId={props.testId}
          onCommit={(v) => {
            props.onApply(v);
          }}
        />
      </div>
    </div>
  );
}

/** One of a few values, as a segmented control filling the pane's width. */
export function PaneChoice<T extends string>(props: {
  label: string;
  value: T | undefined;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  disabled?: boolean;
}) {
  return (
    <Tabs
      aria-label={props.label}
      size="xs"
      fullWidth
      options={props.options}
      value={props.value}
      disabled={props.disabled}
      onChange={props.onChange}
    />
  );
}

/** A choice from a list, with an optional drawing beside each option. */
export function PaneSelect<T extends string>(props: {
  label: string;
  value: T | undefined;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  /** Draws an option (a dash pattern, an arrowhead). */
  preview?: (value: T) => JSX.Element;
  disabled?: boolean;
  testId?: string;
}) {
  type Option = { value: T; label: string };
  const selected = () => props.options.find((o) => o.value === props.value);
  return (
    <PaneRow label={props.label}>
      <Select<Option>
        options={props.options}
        value={selected() ?? null}
        onChange={(option) => {
          if (option && option.value !== props.value)
            props.onChange(option.value);
        }}
        optionValue="value"
        optionTextValue="label"
        placeholder="—"
        disabled={props.disabled}
        gutter={4}
        itemComponent={(item) => (
          <Select.Item
            item={item.item}
            class="flex h-7 cursor-default items-center gap-2 rounded-md px-2 text-ink text-xs outline-none data-[highlighted]:bg-ink/5"
          >
            <Show when={props.preview}>
              {(preview) => (
                <span class="flex w-12 shrink-0 items-center">
                  {preview()(item.item.rawValue.value)}
                </span>
              )}
            </Show>
            <Select.ItemLabel>{item.item.rawValue.label}</Select.ItemLabel>
          </Select.Item>
        )}
      >
        <Select.Trigger
          aria-label={props.label}
          data-testid={props.testId}
          class="w-full text-ink text-xs"
        >
          <Select.Value<Option>>
            {(state) => (
              <span class="flex min-w-0 items-center gap-2">
                <Show when={props.preview}>
                  {(preview) => (
                    <span class="flex w-10 shrink-0 items-center">
                      {preview()(state.selectedOption().value)}
                    </span>
                  )}
                </Show>
                <span class="truncate">{state.selectedOption().label}</span>
              </span>
            )}
          </Select.Value>
          <Select.Icon />
        </Select.Trigger>
        <Select.Content>
          <Select.Listbox class="p-1" />
        </Select.Content>
      </Select>
    </PaneRow>
  );
}

/** The colors a color button offers. */
export interface PaneColors {
  /** `[name, #RRGGBB]` pairs, to draw theme color names. */
  themeColors: [string, string][];
  themeGrid: Swatch[][];
  standard: Swatch[];
}

/** How a color value reads: its hex, or a theme color's name ("Accent 1"). */
function colorName(value: string): string {
  if (/^#?[0-9a-f]{6}$/i.test(value))
    return `#${value.replace('#', '').toUpperCase()}`;
  const spaced = value.replace(/^(\D+)(\d+)$/, '$1 $2');
  return spaced.charAt(0).toUpperCase() + spaced.slice(1);
}

/** A button showing a color's swatch and name, opening the color picker. */
export function PaneColor(props: {
  label: string;
  value: string | undefined;
  colors: PaneColors;
  onPick: (value: string) => void;
  disabled?: boolean;
  testId?: string;
}) {
  const [open, setOpen] = createSignal(false);
  const css = () =>
    swatchCss(props.value, props.colors.themeColors) ?? 'transparent';
  return (
    <PaneRow label={props.label}>
      <Popover
        open={open()}
        onOpenChange={setOpen}
        placement="bottom-end"
        gutter={4}
      >
        <Popover.Trigger
          class={selectTriggerClasses('min-w-0 text-ink text-xs')}
          aria-label={props.label}
          disabled={props.disabled}
          data-testid={props.testId}
        >
          <span
            class="size-4 shrink-0 rounded-sm border border-edge-muted"
            style={{ background: css() }}
          />
          <span class="min-w-0 flex-1 truncate text-left tabular-nums">
            {props.value ? colorName(props.value) : '—'}
          </span>
          <CaretDown class="size-3 shrink-0 text-ink-extra-muted" />
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Content class="menu-surface z-action-menu p-2 outline-none">
            <ColorPicker
              themeGrid={props.colors.themeGrid}
              standard={props.colors.standard}
              onPick={(v) => {
                setOpen(false);
                if (v) props.onPick(v);
              }}
            />
          </Popover.Content>
        </Popover.Portal>
      </Popover>
    </PaneRow>
  );
}

/** A checkbox row, its label beside the box. */
export function PaneCheckbox(props: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  testId?: string;
}) {
  return (
    <Checkbox
      size="sm"
      checked={props.checked}
      disabled={props.disabled}
      data-testid={props.testId}
      onChange={(checked: boolean) => props.onChange(checked)}
      class="min-h-7 text-ink text-xs"
    >
      <Checkbox.Control />
      <Checkbox.Label>{props.label}</Checkbox.Label>
    </Checkbox>
  );
}
