/**
 * Home ▸ Font's family picker: a select that shows the selection's font in
 * its own face and opens on a search field. Only listed fonts can be picked
 * (Kobalte's combobox), with arrow, Enter and Escape keys. Built like the
 * app's other searchable selects (`TimezoneSelect`); rows are virtualized
 * for a catalog of thousands of families.
 */

import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import type { CollectionNode } from '@kobalte/core';
import { Combobox } from '@kobalte/core/combobox';
import { Dropdown, Layer, Spinner, selectTriggerClasses } from '@ui';
import { createMemo, createSignal, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import {
  currentOption,
  type FontOption,
  type FontSection,
  type FontSectionId,
  fontSections,
  type PptxFontSource,
  THEME_BODY_FONT,
  THEME_HEADING_FONT,
} from '../../core/font-source';

const ROW_HEIGHT = 32;

const SECTION_LABELS: Record<FontSectionId, string> = {
  theme: 'Theme fonts',
  deck: 'In this deck',
  recent: 'Recently used',
  all: 'All fonts',
};

/** Kobalte's sections: each holds its rows under `options`. */
interface SectionData {
  id: FontSectionId;
  options: FontOption[];
}

export function FontPicker(props: {
  source: PptxFontSource;
  /** The selection's font: a family, a theme reference, or none when mixed. */
  value?: string;
  themeFonts?: { major: string; minor: string };
  disabled?: boolean;
  onPick: (font: string) => void;
}) {
  let triggerRef: HTMLButtonElement | undefined;
  let searchRef: HTMLInputElement | undefined;
  const [open, setOpen] = createSignal(false);
  const [query, setQuery] = createSignal('');
  const inDeck = props.source.inDeck();
  const recent = props.source.recent();
  const sectionsFor = (q: string): FontSection[] =>
    fontSections({
      query: q,
      theme: props.themeFonts,
      inDeck: inDeck(),
      recent: recent(),
      results: props.source.search(q),
      current: props.value,
    });
  const sections = createMemo(() => sectionsFor(query()));
  const selected = createMemo(() =>
    currentOption(sectionsFor(''), props.value)
  );
  const shown = () => {
    const value = props.value;
    if (value === THEME_HEADING_FONT)
      return props.themeFonts?.major ?? 'Headings';
    if (value === THEME_BODY_FONT) return props.themeFonts?.minor ?? 'Body';
    return value ?? '';
  };
  const pick = async (option: FontOption) => {
    await props.source.ensure(option.family);
    props.onPick(option.value);
  };

  return (
    <Combobox<FontOption, SectionData>
      open={open() && !props.disabled}
      disabled={props.disabled}
      multiple={false}
      options={sections()}
      optionValue="key"
      optionTextValue="family"
      optionDisabled={(option) => option.status === 'unavailable'}
      optionGroupChildren="options"
      // The trigger shows the selection; the field is only for searching.
      optionLabel={() => ''}
      // The source searches; Kobalte shows what it returns.
      defaultFilter={() => true}
      value={selected()}
      onChange={(option) => {
        if (option && !props.disabled) fireAndForget(pick(option), 'pptx-font');
      }}
      onInputChange={setQuery}
      onOpenChange={(next) => {
        setOpen(next && !props.disabled);
        if (!next) setQuery('');
      }}
      virtualized
      allowsEmptyCollection
      placement="bottom-start"
      gutter={4}
    >
      <Combobox.Control>
        <Combobox.Trigger
          ref={triggerRef}
          type="button"
          aria-label={`Font: ${shown() || 'none'}`}
          data-testid="pptx-font-family"
          tabIndex={0}
          onKeyDown={(event: KeyboardEvent) => {
            if (props.disabled) return;
            if (!['Enter', ' ', 'ArrowDown', 'ArrowUp'].includes(event.key))
              return;
            event.preventDefault();
            setOpen(true);
            queueMicrotask(() => searchRef?.focus());
          }}
          class={selectTriggerClasses(
            'h-7 w-36 rounded-md px-2 text-ink text-xs disabled:opacity-50'
          )}
        >
          <span
            class="min-w-0 flex-1 truncate"
            style={{ 'font-family': `"${shown()}", sans-serif` }}
          >
            {shown()}
          </span>
          <CaretDownIcon class="size-3 shrink-0 text-ink-extra-muted" />
        </Combobox.Trigger>
      </Combobox.Control>
      <Show when={open() && !props.disabled}>
        <Combobox.Portal>
          <Layer depth={2}>
            <Combobox.Content
              as={Dropdown.ContentFrame}
              onCloseAutoFocus={(event) => event.preventDefault()}
              class="w-64 overflow-hidden"
              data-testid="pptx-font-list"
            >
              <div class="flex items-center gap-2 border-edge-muted border-b px-3 py-2">
                <SearchIcon class="size-3.5 shrink-0 text-ink-muted" />
                <Combobox.Input
                  ref={searchRef}
                  data-testid="pptx-font-search"
                  class="min-w-0 flex-1 bg-transparent text-sm caret-accent outline-none placeholder:text-ink-placeholder"
                  placeholder="Search fonts"
                  aria-label="Search fonts"
                />
              </div>
              <Dropdown.GroupFrame>
                <Show
                  when={sections().length > 0}
                  fallback={
                    <div class="px-2 py-3 text-center text-ink-muted text-xs">
                      No fonts match “{query()}”
                    </div>
                  }
                >
                  <FontListbox />
                </Show>
              </Dropdown.GroupFrame>
            </Combobox.Content>
          </Layer>
        </Combobox.Portal>
      </Show>
    </Combobox>
  );
}

function isSection(raw: FontOption | SectionData): raw is SectionData {
  return 'options' in raw;
}

function FontListbox() {
  let handle: VirtualizerHandle | undefined;
  // Kobalte's collection, after its (pass-through) filter: section headers
  // followed by their rows, flat.
  let visible:
    | (() => Iterable<CollectionNode<FontOption | SectionData>>)
    | undefined;
  return (
    <Combobox.Listbox<FontOption, SectionData>
      scrollToItem={(key) => {
        const index = Array.from(visible?.() ?? []).findIndex(
          (node) => node.key === key
        );
        if (index !== -1) handle?.scrollToIndex(index, { align: 'nearest' });
      }}
      class="max-h-80 overflow-y-auto"
    >
      {(items) => {
        visible = items;
        return (
          <Virtualizer
            ref={(h) => {
              handle = h;
            }}
            data={[...items()]}
            itemSize={ROW_HEIGHT}
          >
            {(node) => {
              const raw = node.rawValue;
              return isSection(raw) ? (
                <Combobox.Section class="flex h-7 items-center px-2 text-ink-extra-muted text-xs">
                  {SECTION_LABELS[raw.id]}
                </Combobox.Section>
              ) : (
                <FontRow node={node} option={raw} />
              );
            }}
          </Virtualizer>
        );
      }}
    </Combobox.Listbox>
  );
}

function FontRow(props: {
  node: CollectionNode<FontOption | SectionData>;
  option: FontOption;
}) {
  const option = () => props.option;
  return (
    <Combobox.Item
      item={props.node}
      as={Dropdown.ItemFrame}
      class="data-disabled:opacity-50"
      data-testid="pptx-font-option"
      // Keep the keyboard in the search field.
      on:mousedown={(event: MouseEvent) => event.preventDefault()}
    >
      <Combobox.ItemLabel
        class="min-w-0 flex-1 truncate text-ink"
        style={{
          'font-family': `"${option().substitute ?? option().family}", sans-serif`,
        }}
      >
        {option().family}
      </Combobox.ItemLabel>
      <FontRowNote option={option()} />
      <Combobox.ItemIndicator>
        <CheckIcon class="size-3.5 shrink-0 text-accent" />
      </Combobox.ItemIndicator>
    </Combobox.Item>
  );
}

/** What a row says beside its name: its theme role, or how it will draw. */
function FontRowNote(props: { option: FontOption }): JSX.Element {
  const note = (text: string) => (
    <span class="shrink-0 text-ink-extra-muted text-xs">{text}</span>
  );
  return (
    <>
      <Show when={props.option.role}>{(role) => note(role())}</Show>
      {() =>
        match(props.option.status)
          .with('available', () => null)
          .with('embedded', () => note('Embedded'))
          .with('substituted', () => note('(substituted)'))
          .with('loading', () => <Spinner size="sm" decorative />)
          .with('unavailable', () => note('Not available'))
          .exhaustive()
      }
    </>
  );
}
