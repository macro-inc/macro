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
import {
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import { match } from 'ts-pattern';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import {
  currentKey,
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
  /** Gives the keyboard back to the slide when the list closes unpicked. */
  onDismiss: () => void;
}) {
  let searchRef: HTMLInputElement | undefined;
  const [open, setOpen] = createSignal(false);
  const [query, setQuery] = createSignal('');
  const inDeck = props.source.inDeck();
  const recent = props.source.recent();
  // Built only while the list shows: a catalog has thousands of families.
  const sections = createMemo((): FontSection[] =>
    open()
      ? fontSections({
          query: query(),
          theme: props.themeFonts,
          inDeck: inDeck(),
          recent: recent(),
          results: props.source.search(query()),
          current: props.value,
        })
      : []
  );
  // Kobalte treats a missing value as uncontrolled, so a mixed selection
  // (no font) is a key that matches no row.
  const selected = createMemo(
    (): FontOption => ({
      key: currentKey({
        value: props.value,
        inDeck: inDeck(),
        recent: recent(),
      }),
      value: props.value ?? '',
      family: props.value ?? '',
      status: 'available',
    })
  );
  // Losing the selection closes the list; regaining it must not reopen it.
  createEffect(
    on(
      () => props.disabled,
      (disabled) => {
        if (disabled) setOpen(false);
      }
    )
  );
  const shown = () => {
    const value = props.value;
    if (value === THEME_HEADING_FONT)
      return props.themeFonts?.major ?? 'Headings';
    if (value === THEME_BODY_FONT) return props.themeFonts?.minor ?? 'Body';
    return value ?? '';
  };
  let picked = false;
  let pickToken = 0;
  // A later pick wins, even when this one's font loads last.
  const pick = async (option: FontOption) => {
    const token = ++pickToken;
    await props.source.ensure(option.family);
    if (token === pickToken) props.onPick(option.value);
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
        // Kobalte deselects the checked row when clicked again: keep it.
        if (!option || props.disabled) return setOpen(false);
        picked = true;
        fireAndForget(pick(option), 'pptx-font');
      }}
      onInputChange={setQuery}
      onOpenChange={(next) => {
        setOpen(next && !props.disabled);
        if (next) picked = false;
        else setQuery('');
      }}
      virtualized
      allowsEmptyCollection
      placement="bottom-start"
      gutter={4}
    >
      <Combobox.Control>
        <Combobox.Trigger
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
              onCloseAutoFocus={(event) => {
                // A pick gives the keyboard back to the text itself.
                event.preventDefault();
                if (!picked) queueMicrotask(props.onDismiss);
              }}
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
                  onKeyDown={(event: KeyboardEvent) => {
                    // Kobalte closes on Tab without claiming it; the slide's
                    // Tab would then select the next shape.
                    if (event.key !== 'Tab') return;
                    event.preventDefault();
                    setOpen(false);
                  }}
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
                  <FontListbox preview={props.source.preview} />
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

/** Draws a row's name in its font (see `PptxFontSource.preview`). */
type Preview = (family: string) => Promise<string | undefined>;

function FontListbox(props: { preview?: Preview }) {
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
                <FontRow node={node} option={raw} preview={props.preview} />
              );
            }}
          </Virtualizer>
        );
      }}
    </Combobox.Listbox>
  );
}

/** How long a row stays on screen before its preview font is fetched. */
const PREVIEW_DELAY_MS = 120;

function FontRow(props: {
  node: CollectionNode<FontOption | SectionData>;
  option: FontOption;
  preview?: Preview;
}) {
  const option = () => props.option;
  // Fetched only for rows that stay in view (the list is virtualized), so
  // scrolling past a thousand families downloads none of them. The row's
  // height is fixed, so the face arriving never moves anything.
  const [previewFamily, setPreviewFamily] = createSignal<string>();
  createEffect(
    on(
      () => option().family,
      (family) => {
        setPreviewFamily(undefined);
        const preview = props.preview;
        if (!preview) return;
        let live = true;
        const timer = setTimeout(() => {
          fireAndForget(
            (async () => {
              const css = await preview(family);
              if (live && css) setPreviewFamily(css);
            })(),
            'pptx-font-preview'
          );
        }, PREVIEW_DELAY_MS);
        onCleanup(() => {
          live = false;
          clearTimeout(timer);
        });
      }
    )
  );
  const face = () => previewFamily() ?? option().substitute ?? option().family;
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
        style={{ 'font-family': `"${face()}", sans-serif` }}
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
