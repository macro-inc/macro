import { formatLocale, t } from '@app/lib/i18n';
import { deepEqual } from '@core/util/compareUtils';
import MagnifyingGlassIcon from '@icon/system/regular/magnifying-glass.svg';
import DisplayIcon from '@icon/system/regular/sliders-horizontal.svg';
import { Key } from '@solid-primitives/keyed';
import {
  Button,
  ButtonGroup,
  type ButtonSize,
  InputGroup,
  Popover,
  Select,
  Tabs,
  ToggleSwitch,
  Tooltip,
} from '@ui';
import { createMemo, createSignal, createUniqueId, Show } from 'solid-js';
import type { ListControlOption } from './ListDropdowns';

/** One single-choice setting of a list view: the caller owns the value. */
export type ListViewSelection<TId extends string> = {
  value: TId;
  options: readonly ListControlOption<TId>[];
  onChange: (value: TId) => void;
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
  columns?: ListViewColumns<TColumn>;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Render the trigger as a segment of the surrounding `ButtonGroup`. */
  grouped?: boolean;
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
        if (option) props.selection.onChange(option.id);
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
 * One column: its name and its switch. A toggled row moves between the shown
 * and the hidden columns, and a browser drops focus from an element that
 * moves, so the row puts focus back on the pressed switch.
 */
function ColumnRow(props: {
  label: string;
  shown: boolean;
  onToggle: () => void;
}) {
  // Built once: ToggleSwitch reads `label` twice, and JSX in the prop would
  // build a second tooltip for the read that only tests it.
  const label = <TruncatedText text={props.label} />;
  const toggle = () => {
    const focused = document.activeElement;
    props.onToggle();
    if (focused instanceof HTMLElement && focused.isConnected) focused.focus();
  };
  return (
    <ToggleSwitch
      class="w-full py-1"
      labelClass="order-first min-w-0 flex-1 text-sm"
      label={label}
      checked={props.shown}
      onChange={toggle}
    />
  );
}

function ColumnsSection<TId extends string>(props: {
  columns: ListViewColumns<TId>;
}) {
  const headingId = createUniqueId();
  // What the person typed, not view state: it resets when the menu closes.
  const [search, setSearch] = createSignal('');
  const searchable = () => props.columns.items.length > COLUMN_SEARCH_THRESHOLD;
  const rows = createMemo(() => {
    const ordered = orderColumns(props.columns.items);
    const term = searchable() ? search().trim() : '';
    if (!term) return ordered;
    const locale = formatLocale();
    const needle = term.toLocaleLowerCase(locale);
    return ordered.filter((item) =>
      item.label.toLocaleLowerCase(locale).includes(needle)
    );
  });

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
        {/*
         * Keyed by id: the caller builds new items on every toggle, and the
         * toggled row moves. Its switch must stay the same element through
         * both, or ColumnRow has nothing to put focus back on.
         */}
        <Key
          each={rows()}
          by="id"
          fallback={
            <p class="py-1 text-sm text-ink-muted">
              {t('viewMenus.noResults')}
            </p>
          }
        >
          {(item) => (
            <ColumnRow
              label={item().label}
              shown={item().shown}
              onToggle={() => props.columns.onToggle(item().id)}
            />
          )}
        </Key>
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

/**
 * The Display button of a list view's header: one popover for how the list
 * is drawn. It shows only what the caller passes and holds none of the view's
 * state, so any list view can mount it.
 */
export function ListViewMenu<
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
        <Show when={props.group || props.sort}>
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
          </Popover.Section>
        </Show>
        <Show when={props.columns}>
          {(columns) => <ColumnsSection columns={columns()} />}
        </Show>
      </Popover.Content>
    </Popover>
  );
}
