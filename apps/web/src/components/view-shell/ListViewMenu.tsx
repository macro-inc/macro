import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { deepEqual } from '@core/util/compareUtils';
import DisplayIcon from '@icon/system/regular/sliders-horizontal.svg';
import { Key } from '@solid-primitives/keyed';
import {
  Button,
  ButtonGroup,
  type ButtonSize,
  cn,
  Popover,
  Select,
  Tabs,
  ToggleSwitch,
  Tooltip,
} from '@ui';
import { ButtonGroupBoundary } from '@ui/components/ButtonGroup';
import { createMemo, createSignal, createUniqueId, For, Show } from 'solid-js';
import type { ListControlOption } from './ListDropdowns';
import { MobileFilterDrawer } from './MobileFilterDrawer';

/** One single-choice setting of a list view: the caller owns the value. */
export type ListViewSelection<TId extends string> = {
  value: TId;
  options: readonly ListControlOption<TId>[];
  onChange: (value: TId) => void;
  /**
   * A press on the chosen option of the touch sheet, which `onChange` does not
   * report: a sort reverses its direction.
   */
  onPickAgain?: (value: TId) => void;
};

export type ListViewColumnItem<TId extends string> = {
  id: TId;
  label: string;
  shown: boolean;
};

/** Which columns a list draws: the caller owns the layout and its default. */
export type ListViewColumns<TId extends string> = {
  /**
   * Every column the list can draw, in an order a toggle doesn't change: each
   * pill keeps its place and only turns on or off.
   */
  items: readonly ListViewColumnItem<TId>[];
  /** Whether the columns differ from the default, which is when Reset can act. */
  modified: boolean;
  onToggle: (id: TId) => void;
  onReset: () => void;
};

/** One on/off setting of a list view: the caller owns the value. */
export type ListViewSwitch = {
  id: string;
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
};

export type ListViewMenuProps<
  TLayout extends string,
  TGroup extends string,
  TSort extends string,
  TColumn extends string,
> = {
  layout?: ListViewSelection<TLayout>;
  group?: ListViewSelection<TGroup>;
  /** `disabledReason` disables the select and shows in place of its value. */
  sort?: ListViewSelection<TSort> & { disabledReason?: string };
  /** On/off settings of the view, drawn below Sort. */
  switches?: readonly ListViewSwitch[];
  columns?: ListViewColumns<TColumn>;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Render the trigger as a segment of the surrounding `ButtonGroup`. */
  grouped?: boolean;
  /**
   * On touch, the trigger sits in an in-flow header row, framed like the
   * row's other icon buttons, rather than floating as an island.
   */
  inline?: boolean;
  size?: ButtonSize;
  triggerRef?: (element: HTMLButtonElement) => void;
};

/**
 * A caller's options array is often rebuilt when its value changes. Comparing
 * by content keeps the same option objects, so the controls built from them
 * stay mounted and keep keyboard focus through a change.
 */
function createStableOptions<TId extends string>(
  options: () => readonly ListControlOption<TId>[]
) {
  return createMemo(() => [...options()], undefined, { equals: deepEqual });
}

function LayoutTabs<TId extends string>(props: {
  selection: ListViewSelection<TId>;
}) {
  const options = createStableOptions(() => props.selection.options);
  const tabs = createMemo(() =>
    options().map((option) => ({
      value: option.id,
      label: option.label,
      icon: option.icon,
      disabled: option.disabled,
    }))
  );
  return (
    <Tabs
      aria-label={t('viewMenus.layout')}
      size="md"
      touch="grouped"
      focusIndicator="border"
      value={props.selection.value}
      options={tabs()}
      onChange={props.selection.onChange}
    />
  );
}

/** One line of text; hovering it shows all of it when it's cut short. */
function TruncatedText(props: { text: string }) {
  let text!: HTMLSpanElement;
  return (
    <Tooltip.Root measureTarget={() => text}>
      <Tooltip.Trigger as="span" ref={text} class="block truncate">
        {props.text}
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content>
          <span class="min-w-0 wrap-anywhere">{props.text}</span>
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

/**
 * A label and its select, as two cells of the surrounding grid. The select
 * fits its value and sits at the end of its row.
 */
function SelectionRow<TId extends string>(props: {
  label: string;
  selection: ListViewSelection<TId>;
  disabledReason?: string;
}) {
  const options = createStableOptions(() => props.selection.options);
  const selected = () =>
    options().find((option) => option.id === props.selection.value);

  return (
    <Select<ListControlOption<TId>>
      class="contents"
      options={options()}
      value={selected()}
      onChange={(option) => {
        // The select also reports its choice again when the caller replaces
        // the options and the chosen one stays. Only another choice is a change.
        if (!option || option.id === props.selection.value) return;
        props.selection.onChange(option.id);
      }}
      optionValue="id"
      optionTextValue="label"
      optionDisabled="disabled"
      disabled={!!props.disabledReason}
      placement="bottom-end"
      itemComponent={(itemProps) => (
        <Select.Item item={itemProps.item}>
          {itemProps.item.rawValue.icon?.()}
          <Select.ItemLabel>
            {itemProps.item.rawValue.content?.() ??
              itemProps.item.rawValue.label}
          </Select.ItemLabel>
          <Select.ItemIndicator />
        </Select.Item>
      )}
    >
      <Select.Label class="text-sm text-ink-muted">{props.label}</Select.Label>
      <Select.Trigger class="w-auto max-w-full justify-self-end">
        {/* Select.Value draws nothing while no option is selected. */}
        <Show
          when={props.disabledReason}
          fallback={
            <Select.Value<ListControlOption<TId>>>
              {(state) => (
                <TruncatedText text={state.selectedOption()?.label ?? ''} />
              )}
            </Select.Value>
          }
        >
          {(reason) => (
            <span class="min-w-0 flex-1">
              <TruncatedText text={reason()} />
            </span>
          )}
        </Show>
        <Select.Icon />
      </Select.Trigger>
      <Select.Content class="max-w-80">
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}

/**
 * One on/off row: a name and its switch. A toggle can redraw the row, and a
 * browser drops focus from an element it redraws, so the row puts focus back
 * on the pressed switch.
 */
function SwitchRow(props: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  /** Draws the name like the label of a select beside it. */
  muted?: boolean;
}) {
  // Built once: ToggleSwitch reads `label` twice, and JSX in the prop would
  // build a second tooltip for the read that only tests it.
  const label = <TruncatedText text={props.label} />;
  const toggle = (checked: boolean) => {
    const focused = document.activeElement;
    props.onChange(checked);
    if (focused instanceof HTMLElement && focused.isConnected) focused.focus();
  };
  return (
    <ToggleSwitch
      class="w-full py-1 touch:min-h-11 touch:px-3"
      labelClass={cn(
        'order-first min-w-0 flex-1 text-sm',
        props.muted && 'text-ink-muted'
      )}
      label={label}
      checked={props.checked}
      onChange={toggle}
    />
  );
}

function SwitchRows(props: {
  switches: readonly ListViewSwitch[];
  muted?: boolean;
}) {
  return (
    // Keyed by id: the caller builds new items on every toggle, and the
    // pressed switch must stay the same element to keep keyboard focus.
    <Key each={props.switches} by="id">
      {(item) => (
        <SwitchRow
          label={item().label}
          checked={item().checked}
          onChange={(checked) => item().onChange(checked)}
          muted={props.muted}
        />
      )}
    </Key>
  );
}

/** One column as a pill: outlined while hidden, filled while shown. */
function ColumnPill(props: {
  label: string;
  shown: boolean;
  onToggle: () => void;
}) {
  return (
    <Button
      type="button"
      variant={props.shown ? 'accent' : 'outline'}
      size="xs"
      class="max-w-full"
      aria-pressed={props.shown}
      onClick={() => props.onToggle()}
    >
      <TruncatedText text={props.label} />
    </Button>
  );
}

/** The columns as a wrapping set of pills, in the caller's order. */
function ColumnPills<TId extends string>(props: {
  columns: ListViewColumns<TId>;
}) {
  return (
    // Keyed by id: the caller builds new items on every toggle, and the
    // pressed pill must stay the same element to keep keyboard focus.
    <Key each={props.columns.items} by="id">
      {(item) => (
        <ColumnPill
          label={item().label}
          shown={item().shown}
          onToggle={() => props.columns.onToggle(item().id)}
        />
      )}
    </Key>
  );
}

function ColumnsSection<TId extends string>(props: {
  columns: ListViewColumns<TId>;
}) {
  const headingId = createUniqueId();
  return (
    <>
      <Popover.Section class="[contain:inline-size]">
        <h3 id={headingId} class="text-sm text-ink-muted">
          {t('viewMenus.columns')}
        </h3>
        <div
          role="group"
          aria-labelledby={headingId}
          class="flex flex-wrap gap-1.5"
        >
          <ColumnPills columns={props.columns} />
        </div>
      </Popover.Section>
      {/* The menu's footer: its own section, so the divider above it spans the menu. */}
      <Popover.Section>
        <Button
          variant="ghost"
          size="sm"
          class="self-start"
          disabled={!props.columns.modified}
          onClick={() => props.columns.onReset()}
        >
          {t('viewMenus.resetColumns')}
        </Button>
      </Popover.Section>
    </>
  );
}

/** The desktop form: a popover anchored to the Display button. */
function DisplayPopover<
  TLayout extends string,
  TGroup extends string,
  TSort extends string,
  TColumn extends string,
>(props: ListViewMenuProps<TLayout, TGroup, TSort, TColumn>) {
  return (
    <Popover
      open={props.open}
      onOpenChange={props.onOpenChange}
      placement="bottom-end"
    >
      <Popover.Trigger
        as={props.grouped ? ButtonGroup.Button : Button}
        ref={(element: HTMLButtonElement) => props.triggerRef?.(element)}
        aria-label={t('viewMenus.display')}
        tooltip={t('viewMenus.display')}
        variant="ghost"
        size={props.size ?? (props.grouped ? 'icon-sm' : 'icon-md')}
      >
        <DisplayIcon class="size-4" />
      </Popover.Trigger>
      {/* The layout tabs alone set the width; the other sections fill it. */}
      <Popover.Content class="w-max min-w-72">
        <Popover.Title class="sr-only">
          {t('viewMenus.displayOptions')}
        </Popover.Title>
        <Show when={props.layout}>
          {(layout) => (
            // No divider under the tabs: they head the menu.
            <Popover.Section class="border-b-0 pb-0">
              <LayoutTabs selection={layout()} />
            </Popover.Section>
          )}
        </Show>
        <Show when={props.group || props.sort || props.switches?.length}>
          <Popover.Section class="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-3 [contain:inline-size]">
            <Show when={props.group}>
              {(group) => (
                <SelectionRow
                  label={t('viewMenus.groupBy')}
                  selection={group()}
                />
              )}
            </Show>
            <Show when={props.sort}>
              {(sort) => (
                <SelectionRow
                  label={t('viewMenus.sort')}
                  selection={sort()}
                  disabledReason={sort().disabledReason}
                />
              )}
            </Show>
            <Show when={props.switches?.length}>
              <div class="col-span-2 flex flex-col">
                <SwitchRows switches={props.switches ?? []} muted />
              </div>
            </Show>
          </Popover.Section>
        </Show>
        <Show when={props.columns}>
          {(columns) => <ColumnsSection columns={columns()} />}
        </Show>
      </Popover.Content>
    </Popover>
  );
}

/** One setting of the sheet: a heading and its options, one of them checked. */
function SheetSelection<TId extends string>(props: {
  label: string;
  selection: ListViewSelection<TId>;
  disabledReason?: string;
}) {
  const headingId = createUniqueId();
  const options = createStableOptions(() => props.selection.options);
  return (
    <div class="shrink-0">
      <MobileDrawer.Label id={headingId}>{props.label}</MobileDrawer.Label>
      <Show
        when={props.disabledReason}
        fallback={
          <MobileDrawer.Section role="radiogroup" aria-labelledby={headingId}>
            <For each={options()}>
              {(option) => (
                <MobileFilterDrawer.Option
                  selectionMode="single"
                  checked={props.selection.value === option.id}
                  disabled={option.disabled}
                  icon={option.icon?.()}
                  onChange={(checked) => {
                    if (checked) props.selection.onChange(option.id);
                    else props.selection.onPickAgain?.(option.id);
                  }}
                >
                  {option.content?.() ?? option.label}
                </MobileFilterDrawer.Option>
              )}
            </For>
          </MobileDrawer.Section>
        }
      >
        {(reason) => <p class="px-6 text-sm text-ink-muted">{reason()}</p>}
      </Show>
    </div>
  );
}

function SheetColumns<TId extends string>(props: {
  columns: ListViewColumns<TId>;
}) {
  const headingId = createUniqueId();
  return (
    <div class="flex shrink-0 flex-col">
      <MobileDrawer.Label id={headingId}>
        {t('viewMenus.columns')}
      </MobileDrawer.Label>
      <div class="flex flex-col gap-3">
        <MobileDrawer.Section
          role="group"
          aria-labelledby={headingId}
          class="flex flex-wrap gap-2 p-3"
        >
          <ColumnPills columns={props.columns} />
        </MobileDrawer.Section>
        <MobileDrawer.Section>
          <MobileDrawer.Item
            disabled={!props.columns.modified}
            onClick={() => props.columns.onReset()}
          >
            {t('viewMenus.resetColumns')}
          </MobileDrawer.Item>
        </MobileDrawer.Section>
      </div>
    </div>
  );
}

/**
 * The touch form: a sheet from the bottom of the screen. It has no layout
 * tabs, because a touch view chooses its layout elsewhere.
 */
function DisplaySheet<
  TLayout extends string,
  TGroup extends string,
  TSort extends string,
  TColumn extends string,
>(props: ListViewMenuProps<TLayout, TGroup, TSort, TColumn>) {
  const [trigger, setTrigger] = createSignal<HTMLButtonElement>();
  return (
    <MobileDrawer
      side="bottom"
      open={props.open}
      onOpenChange={props.onOpenChange}
      restoreFocus
      finalFocusEl={trigger()}
    >
      <MobileDrawer.Trigger
        as={props.grouped ? ButtonGroup.Button : Button}
        ref={(element: HTMLButtonElement) => {
          setTrigger(element);
          props.triggerRef?.(element);
        }}
        aria-label={t('viewMenus.display')}
        variant={props.inline ? 'secondary' : 'ghost'}
        finish={props.grouped || props.inline ? undefined : 'island'}
        size={props.size ?? (props.grouped ? 'icon-sm' : 'icon-md')}
      >
        <DisplayIcon class={props.grouped ? 'size-4' : 'size-6'} />
      </MobileDrawer.Trigger>
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content>
          {/* The sheet is not a segment of the button group around its trigger. */}
          <ButtonGroupBoundary>
            <MobileDrawer.Handle class="pb-1" />
            <MobileDrawer.Title
              as="h2"
              class="shrink-0 px-6 pb-4 text-lg font-semibold text-ink"
            >
              {t('viewMenus.displayOptions')}
            </MobileDrawer.Title>
            <MobileDrawer.ScrollBody class="gap-4">
              <Show when={props.group}>
                {(group) => (
                  <SheetSelection
                    label={t('viewMenus.groupBy')}
                    selection={group()}
                  />
                )}
              </Show>
              <Show when={props.sort}>
                {(sort) => (
                  <SheetSelection
                    label={t('viewMenus.sort')}
                    selection={sort()}
                    disabledReason={sort().disabledReason}
                  />
                )}
              </Show>
              <Show when={props.switches?.length}>
                <MobileDrawer.Section class="shrink-0">
                  <SwitchRows switches={props.switches ?? []} />
                </MobileDrawer.Section>
              </Show>
              <Show when={props.columns}>
                {(columns) => <SheetColumns columns={columns()} />}
              </Show>
            </MobileDrawer.ScrollBody>
          </ButtonGroupBoundary>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}

/**
 * The Display button of a list view's header, and the panel it opens for how
 * the list is drawn: a popover on desktop, a sheet on a touch device. It shows
 * only what the caller passes and holds none of the view's state, so any list
 * view can mount it.
 */
export function ListViewMenu<
  TLayout extends string,
  TGroup extends string,
  TSort extends string,
  TColumn extends string,
>(props: ListViewMenuProps<TLayout, TGroup, TSort, TColumn>) {
  return (
    <Show when={isTouchDevice()} fallback={<DisplayPopover {...props} />}>
      <DisplaySheet {...props} />
    </Show>
  );
}
