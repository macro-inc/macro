import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { deepEqual } from '@core/util/compareUtils';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import DisplayIcon from '@icon/system/regular/sliders-horizontal.svg';
import { Key } from '@solid-primitives/keyed';
import {
  Button,
  ButtonGroup,
  type ButtonSize,
  cn,
  Dropdown,
  InlineCheckbox,
  Layer,
  Popover,
  Select,
  Tabs,
  ToggleSwitch,
  TruncatedText,
} from '@ui';
import { ButtonGroupBoundary } from '@ui/components/ButtonGroup';
import {
  type Component,
  children,
  createMemo,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  onCleanup,
  Show,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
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
  /** A custom property's column: it is listed after the built-in ones. */
  custom?: boolean;
  /** A neutral icon for the column, shown in the Display menu. */
  icon?: Component<{ class?: string }>;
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
  /**
   * More rows under List options, as cells of its grid, drawn before
   * Display. Desktop only.
   */
  listProperties?: JSX.Element;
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

/**
 * The least width of a menu opened from a row of the Display menu, so none
 * is narrower than its options need. The Grouping and columns menus are wider.
 */
const MENU_MIN_WIDTH = 'min-w-40';
const WIDE_MENU_MIN_WIDTH = 'min-w-44';

/**
 * A label and its select, as two cells of the surrounding grid. The select
 * fits its value and sits at the end of its row.
 */
export function SelectionRow<TId extends string>(props: {
  label: string;
  selection: ListViewSelection<TId>;
  disabledReason?: string;
  /** A wider minimum than `MENU_MIN_WIDTH`, such as the Grouping menu's. */
  contentClass?: string;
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
      <Select.Trigger class="w-auto max-w-full justify-between gap-2 justify-self-end">
        {/* Select.Value draws nothing while no option is selected. */}
        <Show
          when={props.disabledReason}
          fallback={
            <Select.Value<ListControlOption<TId>>>
              {(state) => (
                <TruncatedText
                  class="block"
                  text={state.selectedOption()?.label ?? ''}
                />
              )}
            </Select.Value>
          }
        >
          {(reason) => (
            <span class="min-w-0 flex-1">
              <TruncatedText class="block" text={reason()} />
            </span>
          )}
        </Show>
        <Select.Icon />
      </Select.Trigger>
      <Select.Content
        // One level deeper than the Display menu behind it, to stand out.
        depthOffset={1}
        class={cn('max-w-80', MENU_MIN_WIDTH, props.contentClass)}
      >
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
  const label = <TruncatedText class="block" text={props.label} />;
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

/** One column as a pill of the touch sheet: outlined while hidden, filled while shown. */
function ColumnPill(props: {
  label: string;
  shown: boolean;
  onToggle: () => void;
}) {
  let text: HTMLSpanElement | undefined;
  return (
    <Button
      type="button"
      variant={props.shown ? 'accent' : 'outline'}
      size="xs"
      class="max-w-full"
      aria-pressed={props.shown}
      tooltip={{ content: props.label, measureTarget: () => text }}
      onClick={() => props.onToggle()}
    >
      <span ref={text} class="block truncate">
        {props.label}
      </span>
    </Button>
  );
}

/** How long the search field waits between tries to take focus, in ms. */
const SEARCH_FOCUS_RETRY_MS = 40;
const SEARCH_FOCUS_TRIES = 5;

/**
 * The search field over the columns menu. It takes focus once the menu has
 * opened, ArrowDown moves to the first row, and Escape clears typed text
 * before it closes the menu.
 */
function ColumnsSearch(props: {
  query: string;
  onQuery: (query: string) => void;
  ref: (input: HTMLInputElement) => void;
}) {
  // On the window, ahead of the menu's own Escape handling, while the field
  // has focus.
  const clearOnEscape = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || !props.query) return;
    event.preventDefault();
    event.stopPropagation();
    props.onQuery('');
  };
  const stopClearing = () =>
    window.removeEventListener('keydown', clearOnEscape, true);
  onCleanup(stopClearing);
  return (
    <div class="flex items-center gap-2 border-b border-edge-divider px-3 py-2">
      <SearchIcon class="size-3.5 shrink-0 text-ink-muted" />
      <input
        ref={props.ref}
        type="text"
        value={props.query}
        placeholder={t('viewMenus.searchColumns')}
        aria-label={t('viewMenus.searchColumns')}
        class="min-w-0 flex-1 bg-transparent text-sm caret-accent outline-none placeholder:text-ink-placeholder"
        onInput={(event) => props.onQuery(event.currentTarget.value)}
        onFocus={() => window.addEventListener('keydown', clearOnEscape, true)}
        onBlur={stopClearing}
        onKeyDown={(event) => {
          if (event.key === 'ArrowDown') {
            event.preventDefault();
            event.stopPropagation();
            event.currentTarget
              .closest('[role="menu"]')
              ?.querySelector<HTMLElement>('[role="menuitemcheckbox"]')
              ?.focus();
            return;
          }
          // Typed letters are text, not the menu's typeahead.
          if (event.key !== 'Escape') event.stopPropagation();
        }}
      />
    </div>
  );
}

/**
 * The Display row of List options: a label, and a trigger with the count of
 * shown columns that opens a menu of checkbox items, built-in columns first
 * and custom ones under their own heading. Choosing an item toggles its
 * column and the menu stays open. A search field filters the list by label,
 * and Reset sits in the footer.
 */
function ColumnsMenuRow<TId extends string>(props: {
  columns: ListViewColumns<TId>;
}) {
  const shownCount = () =>
    props.columns.items.filter((item) => item.shown).length;
  const [query, setQuery] = createSignal('');
  let searchInput: HTMLInputElement | undefined;

  // Kobalte focuses the menu itself after it opens, and a focus made before
  // this layer registers with the popover behind it reads as focus outside
  // and closes both. Try again until the field holds the focus.
  let focusTimer: ReturnType<typeof setTimeout> | undefined;
  const stopFocusing = () => clearTimeout(focusTimer);
  const focusSearchSoon = (triesLeft = SEARCH_FOCUS_TRIES) => {
    stopFocusing();
    focusTimer = setTimeout(() => {
      searchInput?.focus();
      if (document.activeElement !== searchInput && triesLeft > 1)
        focusSearchSoon(triesLeft - 1);
    }, SEARCH_FOCUS_RETRY_MS);
  };
  onCleanup(stopFocusing);

  const matches = (label: string) =>
    label.toLowerCase().includes(query().trim().toLowerCase());
  const groups = () =>
    [
      { label: t('viewMenus.builtInColumns'), custom: false },
      { label: t('viewMenus.customColumns'), custom: true },
    ].flatMap((group) => {
      const items = props.columns.items.filter(
        (item) => !!item.custom === group.custom && matches(item.label)
      );
      return items.length > 0 ? [{ label: group.label, items }] : [];
    });

  return (
    <>
      <span class="text-sm text-ink-muted">
        {t('viewMenus.listPropertiesDisplay')}
      </span>
      <Dropdown
        placement="bottom-end"
        onOpenChange={(open) => {
          if (open) return;
          stopFocusing();
          setQuery('');
        }}
      >
        <Dropdown.Trigger
          variant="secondary"
          size="sm"
          class="w-auto max-w-full justify-between gap-2 justify-self-end"
          aria-label={t('viewMenus.listPropertiesDisplay')}
        >
          <span class="truncate">
            {t('viewMenus.columnsShown', { count: shownCount() })}
          </span>
          <CaretDownIcon class="size-3 shrink-0 text-ink-extra-muted" />
        </Dropdown.Trigger>
        {/* One level deeper than the Display menu behind it, as its selects. */}
        <Layer offset={1}>
          <Dropdown.Content
            class={cn('max-w-80', WIDE_MENU_MIN_WIDTH)}
            onOpenAutoFocus={(event: Event) => {
              event.preventDefault();
              focusSearchSoon();
            }}
            onKeyDown={(event: KeyboardEvent) => {
              // Up from the first row returns to the search field.
              if (
                event.key !== 'ArrowUp' ||
                !(event.currentTarget instanceof HTMLElement)
              )
                return;
              const first = event.currentTarget.querySelector(
                '[role="menuitemcheckbox"]'
              );
              if (document.activeElement !== first) return;
              event.preventDefault();
              event.stopPropagation();
              searchInput?.focus();
            }}
            header={
              <ColumnsSearch
                query={query()}
                onQuery={setQuery}
                ref={(input) => {
                  searchInput = input;
                }}
              />
            }
            footer={
              <Dropdown.Group>
                <Dropdown.Item
                  class="text-failure-ink data-highlighted:text-failure-ink"
                  disabled={!props.columns.modified}
                  closeOnSelect={false}
                  onSelect={() => props.columns.onReset()}
                >
                  {t('viewMenus.resetColumns')}
                </Dropdown.Item>
              </Dropdown.Group>
            }
          >
            <Show when={query().trim() && groups().length === 0}>
              <div class="px-2 py-3 text-center text-xs text-ink-muted">
                {t('viewMenus.noOptionsMatch', { query: query() })}
              </div>
            </Show>
            {/* Keyed by label and id: `groups()` is built again on every
                toggle, and a group built again would remount its rows and
                drop the highlight from the row just chosen. */}
            <Key each={groups()} by="label">
              {(group) => (
                <Dropdown.Group>
                  <Dropdown.GroupLabel>{group().label}</Dropdown.GroupLabel>
                  <Key each={group().items} by="id">
                    {(item) => (
                      <Dropdown.CheckboxItem
                        checked={item().shown}
                        onChange={() => props.columns.onToggle(item().id)}
                        closeOnSelect={false}
                        // The filter menus' checkbox cell
                        // (MultiSelectItemContent): the same box, with the
                        // same 4px after it.
                        indicator={
                          <span
                            aria-hidden="true"
                            class="-my-1.5 -ml-2 inline-flex items-center self-stretch pr-1 pl-2"
                          >
                            <InlineCheckbox checked={item().shown} />
                          </span>
                        }
                      >
                        <Show when={item().icon}>
                          {(icon) => (
                            <Dynamic
                              component={icon()}
                              class="size-4 shrink-0 text-ink-muted"
                            />
                          )}
                        </Show>
                        <span class="min-w-0 flex-1 truncate">
                          {item().label}
                        </span>
                      </Dropdown.CheckboxItem>
                    )}
                  </Key>
                </Dropdown.Group>
              )}
            </Key>
          </Dropdown.Content>
        </Layer>
      </Dropdown>
    </>
  );
}

/**
 * List options: a heading, then its rows as cells of one grid. The caller's
 * rows come first (such as the subtask depth), then Display. Nothing while
 * there are no rows.
 */
function ListOptionsSection<TId extends string>(props: {
  columns?: ListViewColumns<TId>;
  extras?: JSX.Element;
}) {
  // Resolved once, here inside the popover: the prop is JSX, each read would
  // build the rows again, and a select built outside the popover's context
  // reads a choice in its list as a press outside the popover, which closes it.
  const extras = children(() => props.extras);
  return (
    <Show when={props.columns || extras()}>
      <Popover.Section class="[contain:inline-size]">
        <h3 class="text-sm text-ink">{t('viewMenus.listProperties')}</h3>
        <div class="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-3 gap-y-2">
          {extras()}
          <Show when={props.columns}>
            {(columns) => <ColumnsMenuRow columns={columns()} />}
          </Show>
        </div>
      </Popover.Section>
    </Show>
  );
}

/**
 * The menu's footer while a layout is saved: one full-width row that puts the
 * stored layout (the columns shown, their order and widths) back to the
 * default. Filters, grouping and sort are not part of it.
 */
function ResetLayoutFooter<TId extends string>(props: {
  columns: ListViewColumns<TId>;
}) {
  return (
    // Its own section, so the divider above it spans the menu. A Popover
    // can't host a Dropdown.Item, so the row is a button with a menu item's
    // classes, as the Clear filters item draws.
    <Popover.Section class="flex flex-col p-1.5">
      <button
        type="button"
        class="menu-row-icon flex w-full cursor-default items-center gap-2 rounded-lg p-1.5 px-2 text-left font-normal text-failure-ink outline-none hover:bg-ink/5 focus-visible:bg-ink/5"
        onClick={() => props.columns.onReset()}
      >
        {t('viewMenus.resetLayout')}
      </button>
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
            // No divider under the tabs: they head the menu.
            <Popover.Section class="border-b-0">
              <LayoutTabs selection={layout()} />
            </Popover.Section>
          )}
        </Show>
        <Show when={props.group || props.sort || props.switches?.length}>
          <Popover.Section class="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-3 gap-y-2 [contain:inline-size]">
            <Show when={props.group}>
              {(group) => (
                <SelectionRow
                  label={t('viewMenus.grouping')}
                  selection={group()}
                  contentClass={WIDE_MENU_MIN_WIDTH}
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
        <ListOptionsSection
          columns={props.columns}
          extras={props.listProperties}
        />
        <Show when={props.columns?.modified ? props.columns : undefined}>
          {(columns) => <ResetLayoutFooter columns={columns()} />}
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
          {/* Keyed by id: the caller builds new items on every toggle, and the
              pressed pill must stay the same element to keep keyboard focus. */}
          <Key each={props.columns.items} by="id">
            {(item) => (
              <ColumnPill
                label={item().label}
                shown={item().shown}
                onToggle={() => props.columns.onToggle(item().id)}
              />
            )}
          </Key>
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
