import type { TagFilterMode } from '@app/features/next-soup/filters/filter-store/types';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import XIcon from '@icon/system/regular/x.svg';
import { Combobox, useComboboxContext } from '@kobalte/core/combobox';
import { ButtonGroup, Dropdown, Layer, SingleSelectCheck } from '@ui';
import {
  type Accessor,
  createSignal,
  For,
  type JSX,
  Match,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import { SearchableMultiSelect } from '../searchable-multi-select';
import type { FacetModeVM, FacetOption, SearchFacetVM } from './search-facets';

interface SearchFacetChipProps {
  facet: SearchFacetVM;
  open?: Accessor<boolean>;
  setOpen?: (v: boolean) => void;
}

const ValueDisplay = (props: { values: FacetOption[] }) => {
  const first = () => props.values[0];
  const overflowCount = () => props.values.length - 1;

  return (
    <span
      class="inline-flex min-w-0 items-center gap-1.5"
      title={props.values.map((v) => v.label).join(', ')}
    >
      <Show when={first()?.icon}>
        {(icon) => (
          <span class="size-4 flex items-center justify-center shrink-0">
            {icon()()}
          </span>
        )}
      </Show>
      <span class="truncate max-w-32">{first()?.label}</span>
      <Show when={overflowCount() > 0}>
        <span class="inline-flex items-center justify-center px-1 min-w-4 h-4 rounded-full bg-active text-xxs">
          +{overflowCount()}
        </span>
      </Show>
    </span>
  );
};

/**
 * Gives the keyboard to the value button of the chip labelled `label` in the
 * filter row. Changing Type rebuilds the row's chips, so the button is found
 * again after the change instead of held.
 */
const focusChipValue = (row: Element | null | undefined, label: string) =>
  queueMicrotask(() =>
    [...(row?.querySelectorAll('[role="group"]') ?? [])]
      .find((chip) => chip.getAttribute('aria-label') === label)
      ?.querySelector<HTMLElement>('[data-chip-value]')
      ?.focus({ preventScroll: true })
  );

const filterRowOf = (element: Element | null | undefined) =>
  element?.closest('[aria-label="Search filters"]');

const SingleValueSegment = (props: {
  facet: Extract<SearchFacetVM, { kind: 'single' }>;
  open?: Accessor<boolean>;
  setOpen?: (v: boolean) => void;
}) => {
  const [internalOpen, setInternalOpen] = createSignal(false);
  const isOpen = () => (props.open ? props.open() : internalOpen());
  const setOpen = (v: boolean) => (props.setOpen ?? setInternalOpen)(v);
  let trigger: HTMLButtonElement | undefined;

  return (
    <Dropdown open={isOpen()} onOpenChange={setOpen}>
      <Dropdown.Trigger
        ref={trigger}
        as={ButtonGroup.Button}
        variant="ghost"
        size="xs"
        data-owns-enter
        data-chip-value
      >
        <ValueDisplay values={props.facet.values()} />
      </Dropdown.Trigger>
      <Dropdown.Content portalScope="local">
        <Dropdown.Group>
          <For each={props.facet.options}>
            {(option) => (
              <Dropdown.Item
                onSelect={() => {
                  const row = filterRowOf(trigger);
                  const label = props.facet.label;
                  props.facet.onSelect(option.id);
                  // The menu gives focus back to its trigger, which a new
                  // type replaces with the row's other chips.
                  focusChipValue(row, label);
                }}
                closeOnSelect
              >
                <Show when={option.icon}>
                  {(icon) => (
                    <span class="size-4 flex items-center justify-center shrink-0">
                      {icon()()}
                    </span>
                  )}
                </Show>
                <span class="flex-1 truncate">{option.label}</span>
                <SingleSelectCheck
                  active={props.facet.selectedId() === option.id}
                />
              </Dropdown.Item>
            )}
          </For>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
};

const MODE_OPTIONS: { id: TagFilterMode; label: string }[] = [
  { id: 'any', label: 'any of' },
  { id: 'all', label: 'all of' },
];

const ModeSegment = (props: { mode: FacetModeVM }) => (
  <Dropdown>
    <Dropdown.Trigger
      as={ButtonGroup.Button}
      variant="ghost"
      size="xs"
      data-owns-enter
    >
      {MODE_OPTIONS.find((o) => o.id === props.mode.value())?.label}
    </Dropdown.Trigger>
    <Dropdown.Content portalScope="local">
      <Dropdown.Group>
        <For each={MODE_OPTIONS}>
          {(option) => (
            <Dropdown.Item
              onSelect={() => props.mode.onSelect(option.id)}
              closeOnSelect
            >
              <span class="flex-1 truncate">{option.label}</span>
              <SingleSelectCheck active={props.mode.value() === option.id} />
            </Dropdown.Item>
          )}
        </For>
      </Dropdown.Group>
    </Dropdown.Content>
  </Dropdown>
);

/**
 * A multi facet's picker trigger. Kobalte's combobox trigger opens only from
 * the pointer and leaves the tab order, so this one also opens from Enter and
 * Space, as the Type chip's menu does, with the picker's search field focused.
 */
const MultiValueTrigger = (props: {
  label: string;
  ref: (trigger: HTMLButtonElement) => void;
  onKeyboardOpen: () => void;
  children: JSX.Element;
}) => {
  const combobox = useComboboxContext();
  return (
    <Combobox.Trigger
      ref={props.ref}
      as={ButtonGroup.Button}
      variant="ghost"
      size="xs"
      aria-label={`Change ${props.label} filter`}
      tabIndex={0}
      data-owns-enter
      data-chip-value
      onKeyDown={(event: KeyboardEvent) => {
        if (event.key !== 'Enter' && event.key !== ' ') return;
        event.preventDefault();
        props.onKeyboardOpen();
        combobox.open(false, 'manual');
        queueMicrotask(() => combobox.inputRef()?.focus());
      }}
    >
      {props.children}
    </Combobox.Trigger>
  );
};

const MultiValueSegment = (props: {
  facet: Extract<SearchFacetVM, { kind: 'multi' }>;
}) => {
  const panel = useSplitPanel();
  const [open, setOpen] = createSignal(false);
  onCleanup(() => props.facet.onPickerOpenChange?.(false));
  const source = props.facet.createSource?.(props.facet.activeIds, open);
  let trigger: HTMLButtonElement | undefined;
  // A picker opened from the keyboard gives focus back to its chip, as the
  // Type chip's menu does.
  let openedFromKeyboard = false;

  return (
    <SearchableMultiSelect
      portalScope="local"
      options={props.facet.options}
      source={source}
      activeIds={props.facet.activeIds}
      onChange={props.facet.onChange}
      onOnly={props.facet.onOnly}
      placeholder={props.facet.placeholder}
      preserveOrder={props.facet.preserveOrder}
      footer={props.facet.footer?.()}
      placement="bottom-start"
      open={open}
      triggerTakesFocus
      onOpenChange={(v) => {
        props.facet.onPickerOpenChange?.(v);
        setOpen(v);
        if (!v) {
          const toChip = openedFromKeyboard;
          openedFromKeyboard = false;
          queueMicrotask(() =>
            toChip
              ? trigger?.focus({ preventScroll: true })
              : panel?.panelRef()?.focus({ preventScroll: true })
          );
        }
      }}
    >
      <MultiValueTrigger
        label={props.facet.label}
        ref={(element) => {
          trigger = element;
        }}
        onKeyboardOpen={() => {
          openedFromKeyboard = true;
        }}
      >
        <ValueDisplay values={props.facet.values()} />
      </MultiValueTrigger>
    </SearchableMultiSelect>
  );
};

/**
 * Always-visible chip for one search facet: `label | value | ✕`. The ✕
 * resets the facet to its default and only renders while the facet is off
 * its default.
 */
export const SearchFacetChip = (props: SearchFacetChipProps) => (
  <Layer depth={2}>
    <ButtonGroup aria-label={props.facet.label} size="xs" class="shrink-0">
      <span class="inline-flex items-center px-2 text-xs text-ink-muted">
        {props.facet.label}
      </span>

      <ButtonGroup.Divider />

      <Show
        when={
          props.facet.kind === 'multi' &&
          props.facet.mode?.visible() &&
          props.facet.mode
        }
      >
        {(mode) => (
          <>
            <ModeSegment mode={mode()} />
            <ButtonGroup.Divider />
          </>
        )}
      </Show>

      <Switch>
        <Match when={props.facet.kind === 'single' && props.facet}>
          {(facet) => (
            <SingleValueSegment
              facet={facet()}
              open={props.open}
              setOpen={props.setOpen}
            />
          )}
        </Match>
        <Match when={props.facet.kind === 'multi' && props.facet}>
          {(facet) => <MultiValueSegment facet={facet()} />}
        </Match>
      </Switch>

      <Show when={!props.facet.isDefault()}>
        <ButtonGroup.Divider />
        <ButtonGroup.Button
          variant="ghost"
          aria-label={`Clear ${props.facet.label} filter`}
          data-owns-enter
          size="icon-xs"
          onClick={(e) => {
            e.stopPropagation();
            const row = filterRowOf(e.currentTarget);
            const label = props.facet.label;
            props.facet.reset();
            // The clear button leaves with the filter: a keyboard clear (a
            // click with no pointer detail) gives the keyboard to the chip.
            if (e.detail === 0) focusChipValue(row, label);
          }}
        >
          <XIcon class="size-3.5" />
        </ButtonGroup.Button>
      </Show>
    </ButtonGroup>
  </Layer>
);
