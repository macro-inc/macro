import { formatLocale, t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { deepEqual } from '@core/util/compareUtils';
import MagnifyingGlassIcon from '@icon/system/regular/magnifying-glass.svg';
import DisplayIcon from '@icon/system/regular/sliders-horizontal.svg';
import { Key } from '@solid-primitives/keyed';
import {
  Button,
  ButtonGroup,
  type ButtonSize,
  cn,
  InputGroup,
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
  /** Every column the list can draw, the shown ones in the order it draws them. */
  items: readonly ListViewColumnItem<TId>[];
  /** Whether the columns differ from the default, which is when Reset can act. */
  modified: boolean;
  /**
   * Must change `items` before it returns. The toggled row moves, and the menu
   * puts keyboard focus back on its switch right after this call.
   */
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

/** A label and its select, as two cells of the surrounding grid. */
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
      <Select.Trigger>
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

/** Past this many columns, the Columns section gets a search field. */
const COLUMN_SEARCH_THRESHOLD = 8;

function hasColumnSearch<TId extends string>(columns: ListViewColumns<TId>) {
  return columns.items.length > COLUMN_SEARCH_THRESHOLD;
}

/** The shown columns in their order, then the hidden ones by label. */
function orderColumns<TId extends string>(
  items: readonly ListViewColumnItem<TId>[]
) {
  const collator = new Intl.Collator(formatLocale(), {
    numeric: true,
    sensitivity: 'base',
  });
  return [
    ...items.filter((item) => item.shown),
    ...items
      .filter((item) => !item.shown)
      .sort((a, b) => collator.compare(a.label, b.label)),
  ];
}

/**
 * One on/off row: a name and its switch. A toggled column moves between the
 * shown and the hidden columns, and a browser drops focus from an element
 * that moves, so the row puts focus back on the pressed switch.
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

/**
 * The state of a Columns section, whichever form draws it: what the person
 * typed in the search, and the rows that leaves. The search text is not view
 * state: it resets when the menu closes.
 */
function createColumnRows<TId extends string>(
  columns: () => ListViewColumns<TId>
) {
  const [search, setSearch] = createSignal('');
  const searchable = () => hasColumnSearch(columns());
  const rows = createMemo(() => {
    const ordered = orderColumns(columns().items);
    const term = searchable() ? search().trim() : '';
    if (!term) return ordered;
    const locale = formatLocale();
    const needle = term.toLocaleLowerCase(locale);
    return ordered.filter((item) =>
      item.label.toLocaleLowerCase(locale).includes(needle)
    );
  });
  return { search, setSearch, searchable, rows };
}

function ColumnRows<TId extends string>(props: {
  rows: readonly ListViewColumnItem<TId>[];
  onToggle: (id: TId) => void;
}) {
  return (
    // Keyed by id: the caller builds new items on every toggle, and the
    // toggled row moves. Its switch must stay the same element through both,
    // or SwitchRow has nothing to put focus back on.
    <Key
      each={props.rows}
      by="id"
      fallback={
        <p class="py-1 text-sm text-ink-muted touch:px-3 touch:py-3">
          {t('viewMenus.noResults')}
        </p>
      }
    >
      {(item) => (
        <SwitchRow
          label={item().label}
          checked={item().shown}
          onChange={() => props.onToggle(item().id)}
        />
      )}
    </Key>
  );
}

function ColumnsSection<TId extends string>(props: {
  columns: ListViewColumns<TId>;
}) {
  const headingId = createUniqueId();
  const { search, setSearch, searchable, rows } = createColumnRows(
    () => props.columns
  );

  return (
    <Popover.Section class="[contain:inline-size]">
      <h3 id={headingId} class="text-sm text-ink-muted">
        {t('viewMenus.columns')}
      </h3>
      <Show when={searchable()}>
        <InputGroup>
          <InputGroup.Input
            type="search"
            value={search()}
            onInput={(event) => setSearch(event.currentTarget.value)}
            placeholder={t('viewMenus.searchColumns')}
            aria-label={t('viewMenus.searchColumnsLabel')}
          />
          <InputGroup.Addon align="inline-start">
            <MagnifyingGlassIcon aria-hidden="true" />
          </InputGroup.Addon>
          <InputGroup.Addon align="inline-end">
            <InputGroup.ClearButton />
          </InputGroup.Addon>
        </InputGroup>
      </Show>
      <div role="group" aria-labelledby={headingId} class="flex flex-col">
        <ColumnRows
          rows={rows()}
          onToggle={(id) => props.columns.onToggle(id)}
        />
      </div>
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
            <Popover.Section>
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
  const { search, setSearch, searchable, rows } = createColumnRows(
    () => props.columns
  );

  return (
    <div class="flex shrink-0 flex-col">
      <MobileDrawer.Label id={headingId}>
        {t('viewMenus.columns')}
      </MobileDrawer.Label>
      <Show when={searchable()}>
        <PickerSheet.Search
          label={t('viewMenus.searchColumnsLabel')}
          value={search()}
          onValueChange={setSearch}
        />
      </Show>
      <div class="flex flex-col gap-3">
        <MobileDrawer.Section role="group" aria-labelledby={headingId}>
          <ColumnRows
            rows={rows()}
            onToggle={(id) => props.columns.onToggle(id)}
          />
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
  // Typing in the search removes rows. A sheet that fits its rows would
  // shrink with each key and move the field under the finger.
  const fixedHeight = () =>
    props.columns && hasColumnSearch(props.columns) ? 80 : undefined;
  return (
    <MobileDrawer
      side="bottom"
      open={props.open}
      onOpenChange={props.onOpenChange}
      restoreFocus
      finalFocusEl={trigger()}
      // The sheet is opened to press rows, not to type. MobileDrawer leaves
      // focus on a first control that is a text field, which the column
      // search can be, and that raises the keyboard.
      onInitialFocus={(event) => {
        event.preventDefault();
        if (event.target instanceof HTMLElement) event.target.focus();
      }}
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
        <MobileDrawer.Content targetHeight={fixedHeight()}>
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
