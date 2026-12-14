import { t } from '@app/lib/i18n';
import { CrmRecordIcon } from '@core/component/CrmRecordIcon';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import type { CollectionNode } from '@kobalte/core';
import { Combobox, useComboboxContext } from '@kobalte/core/combobox';
import { Button, badgeTriggerClasses, Layer } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  type Accessor,
  createMemo,
  createSignal,
  createUniqueId,
  onCleanup,
  Show,
} from 'solid-js';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import { matchesEveryWord } from '../core/record-search';
import {
  HighlightFirstMatch,
  leaveComposingEnter,
} from './combobox-first-match';
import { CrmListSkeleton } from './list-state';

export type CompanyOption = { id: string; name: string; domain?: string };

/**
 * The server's matches for what the search field holds, for a picker whose
 * `companies` are only the ones Quick Access keeps.
 */
export type CompanySearch = {
  /** Gets the field's text as it changes, and '' when the menu closes. */
  onSearch: (text: string) => void;
  /** The matches for the text last given to `onSearch`. */
  companies: () => readonly CompanyOption[];
  loading: () => boolean;
  failed: () => boolean;
  retry: () => void;
};

const NO_COMPANIES: readonly CompanyOption[] = [];

type ComboboxState = ReturnType<typeof useComboboxContext>;

/** Hands the surrounding combobox's state to code outside its tree. */
function ComboboxStateRef(props: { ref: (state: ComboboxState) => void }) {
  props.ref(useComboboxContext());
  return null;
}

const ITEM_HEIGHT = 32;

function CompanyListbox(props: { rowId: (key: string) => string }) {
  const combobox = useComboboxContext();
  let handle: VirtualizerHandle | undefined;
  // Kobalte hands back the filtered collection, so scrolling indexes into it.
  let visible: Accessor<Iterable<CollectionNode<CompanyOption>>> | undefined;
  return (
    <Combobox.Listbox<CompanyOption>
      scrollToItem={(key) => {
        const index = Array.from(visible?.() ?? []).findIndex(
          (item) => item.rawValue.id === key
        );
        if (index !== -1) handle?.scrollToIndex(index, { align: 'nearest' });
      }}
      class="max-h-60 overflow-y-auto scrollbar-hidden"
    >
      {(items) => {
        visible = items;
        const rows = createMemo(() => [...items()]);
        // The search box names the highlighted row as its active option, so
        // that row stays rendered while the list scrolls away from it.
        const highlighted = () => {
          const key = combobox.listState().selectionManager().focusedKey();
          const index = rows().findIndex((row) => row.key === key);
          return index === -1 ? [] : [index];
        };
        return (
          <Virtualizer
            ref={(h) => (handle = h)}
            data={rows()}
            itemSize={ITEM_HEIGHT}
            keepMounted={highlighted()}
          >
            {(item) => (
              <Combobox.Item
                item={item}
                id={props.rowId(item.key)}
                class="flex w-full cursor-default items-center gap-1.5 rounded-lg p-1.5 px-2 text-left text-sm data-highlighted:bg-ink/5"
              >
                <span class="flex size-3.5 shrink-0 items-center justify-center text-accent">
                  <Combobox.ItemIndicator>
                    <CheckIcon class="size-3" />
                  </Combobox.ItemIndicator>
                </span>
                <Combobox.ItemLabel class="min-w-0 truncate text-ink">
                  {item.rawValue.name}
                </Combobox.ItemLabel>
                {/* The domain takes only the room the name leaves, so a name is
                    cut only once its domain is gone. */}
                <span class="min-w-0 flex-1 basis-0 truncate text-end text-xs text-ink-extra-muted">
                  {item.rawValue.domain}
                </span>
              </Combobox.Item>
            )}
          </Virtualizer>
        );
      }}
    </Combobox.Listbox>
  );
}

/**
 * Searchable single-company picker, matching the typed words in any order
 * on name or domain. With `search`, the server's matches follow the listed
 * companies while a search is typed.
 */
export function CompanySelect(props: {
  id?: string;
  companies: CompanyOption[];
  search?: CompanySearch;
  value: CompanyOption | undefined;
  onChange: (company: CompanyOption) => void;
  onOpenChange?: (open: boolean) => void;
  loading: boolean;
  disabled?: boolean;
  /** Mount the menu here, e.g. a modal dialog's content, which hides body portals. */
  mount?: HTMLElement;
  /** Marks the choice as one a form refused; `aria-describedby` names what it says. */
  'aria-invalid'?: boolean;
  'aria-describedby'?: string;
}) {
  const [search, setSearch] = createSignal('');
  // A row's id comes from its company, so rows rebuilt under the same
  // highlight keep the id the search box names.
  const rowIds = createUniqueId();
  const rowId = (key: string) => `${rowIds}-${key}`;
  let combobox: ComboboxState | undefined;
  let trigger: HTMLButtonElement | undefined;
  let input: HTMLInputElement | undefined;
  // A press outside the menu (on touch, focus moving out first) leaves focus
  // where it landed.
  let leftOutside = false;
  // A list removed while open is closed for whoever follows it.
  let open = false;
  onCleanup(() => open && props.onOpenChange?.(false));
  const changeSearch = (text: string) => {
    setSearch(text);
    props.search?.onSearch(text);
  };
  const typed = () => search().trim() !== '';
  const found = () =>
    typed() ? (props.search?.companies() ?? NO_COMPANIES) : NO_COMPANIES;
  // The chosen company stays listed after the search that found it clears;
  // the server's other matches follow the listed companies, each once.
  const options = createMemo(() => {
    const listed = new Set(props.companies.map((option) => option.id));
    const chosen = props.value;
    const extra = chosen && !listed.has(chosen.id) ? [chosen] : [];
    for (const option of extra) listed.add(option.id);
    const beyond = found().filter((option) => !listed.has(option.id));
    return extra.length + beyond.length > 0
      ? [...props.companies, ...extra, ...beyond]
      : props.companies;
  });
  // A server match shows as the server found it.
  const matches = (option: CompanyOption, query: string) =>
    found().some((match) => match.id === option.id) ||
    matchesEveryWord(`${option.name} ${option.domain ?? ''}`, query);
  const hasMatches = () =>
    options().some((option) => matches(option, search()));
  // Kobalte reads the highlighted row's id from the page once per highlight,
  // so a row rebuilt by the server's matches would leave it naming nothing.
  const activeRow = () => {
    const list = combobox?.listState();
    const key = list?.selectionManager().focusedKey();
    return key !== undefined && list?.collection().getItem(key)
      ? rowId(key)
      : undefined;
  };
  const searching = () => typed() && (props.search?.loading() ?? false);
  const failed = () => typed() && (props.search?.failed() ?? false);
  return (
    <Combobox<CompanyOption>
      multiple={false}
      // Picking the chosen company again closes the menu, as another pick
      // does, instead of clearing the choice.
      disallowEmptySelection
      allowDuplicateSelectionEvents
      disabled={props.disabled}
      options={options()}
      value={props.value ?? null}
      onChange={(option) => option && props.onChange(option)}
      onInputChange={changeSearch}
      onOpenChange={(next) => {
        open = next;
        props.onOpenChange?.(next);
        if (next) {
          leftOutside = false;
          return;
        }
        // Kobalte clears its search only when the choice changes, and picking
        // the chosen company again changes nothing.
        combobox?.setInputValue('');
        changeSearch('');
      }}
      optionValue="id"
      optionTextValue={(option) => `${option.name} ${option.domain ?? ''}`}
      // The trigger shows the selection; keep the search box empty on open.
      optionLabel={() => ''}
      defaultFilter={matches}
      virtualized
      allowsEmptyCollection
      placement="bottom-start"
      gutter={4}
      // In a row beside other content, the chosen company's name and domain
      // truncate instead of widening the row past its edge.
      class="min-w-0"
    >
      <ComboboxStateRef ref={(state) => (combobox = state)} />
      <Combobox.Control>
        <Combobox.Trigger
          ref={trigger}
          id={props.id}
          type="button"
          // Kobalte leaves the trigger out of the tab order and opens it only
          // on a press; its search is inside the menu, so the keyboard opens
          // it here, as the phone country picker does.
          tabIndex={0}
          onKeyDown={(event: KeyboardEvent) => {
            if (props.disabled) return;
            if (event.metaKey || event.ctrlKey || event.altKey) return;
            if (!['Enter', ' ', 'ArrowDown', 'ArrowUp'].includes(event.key))
              return;
            event.preventDefault();
            event.stopPropagation();
            combobox?.open(false);
            queueMicrotask(() => input?.focus());
          }}
          // Kobalte's default name is "Show suggestions".
          aria-label={
            props.value
              ? t('crm.companyValue', { name: props.value.name })
              : t('crm.chooseCompany')
          }
          aria-invalid={props['aria-invalid'] || undefined}
          aria-describedby={props['aria-describedby']}
          class={badgeTriggerClasses({
            variant: 'outline',
            size: 'sm',
            class:
              'max-w-full min-w-0 text-left aria-invalid:border-failure aria-invalid:ring-2 aria-invalid:ring-failure/20',
          })}
        >
          <CrmRecordIcon
            targetType="crm_company"
            recordId={props.value?.id}
            class="size-3 shrink-0"
            size="fill"
          />
          <Show
            when={props.value}
            fallback={
              <Show
                when={!props.loading}
                fallback={
                  <Skeleton.Root label={t('crm.loadingCompanies')}>
                    <Skeleton.Line size="xs" width={96} />
                  </Skeleton.Root>
                }
              >
                <span class="truncate text-ink-extra-muted">
                  {t('crm.chooseCompany')}
                </span>
              </Show>
            }
          >
            {(company) => (
              <span class="flex min-w-0 items-baseline gap-1.5">
                <span class="min-w-0 truncate">{company().name}</span>
                <span class="min-w-0 flex-1 basis-0 truncate text-xs text-ink-extra-muted">
                  {company().domain}
                </span>
              </span>
            )}
          </Show>
          <CaretDownIcon class="size-3 shrink-0 text-ink-muted" />
        </Combobox.Trigger>
      </Combobox.Control>
      <Combobox.Portal mount={props.mount}>
        <Layer depth={2}>
          <Combobox.Content
            class="menu-surface z-action-menu w-72 overflow-hidden"
            onInteractOutside={() => {
              leftOutside = true;
            }}
            onCloseAutoFocus={(event) => {
              // The input lives inside this menu and is being removed. Return
              // focus to the trigger so the containing drawer stays open.
              event.preventDefault();
              const landed = document.activeElement;
              if (leftOutside && landed && landed !== document.body) return;
              trigger?.focus({ preventScroll: true });
            }}
          >
            <div
              class="flex items-center gap-2 border-b border-edge-muted px-3 py-2"
              // Tab returns to the company, as Escape does. It is handled
              // before the search box sees it: a phone sheet's focus trap
              // sends Tab from the sheet's last field, which this search box
              // is, back to its first field.
              on:keydown={{
                capture: true,
                handleEvent: (event: KeyboardEvent) => {
                  if (event.key !== 'Tab') return;
                  if (event.isComposing || event.keyCode === 229) return;
                  event.preventDefault();
                  event.stopPropagation();
                  combobox?.close();
                },
              }}
            >
              <SearchIcon class="size-3.5 shrink-0 text-ink-muted" />
              <Combobox.Input
                ref={input}
                class="min-w-0 flex-1 bg-transparent text-sm caret-accent outline-none placeholder:text-ink-placeholder"
                placeholder={t('crm.searchCompanies')}
                aria-activedescendant={activeRow()}
                on:keydown={leaveComposingEnter}
              />
            </div>
            <HighlightFirstMatch rows={options} />
            {/* Pressing an option must not move focus to the dialog, which
                closes the menu before the click selects it. */}
            <div class="p-1" onMouseDown={(event) => event.preventDefault()}>
              <Show
                when={hasMatches()}
                fallback={
                  <Show
                    when={!props.loading && !searching()}
                    fallback={
                      <CrmListSkeleton
                        label={t('crm.loadingCompanies')}
                        count={4}
                        panel
                      />
                    }
                  >
                    <Show when={!failed()}>
                      <div class="px-2 py-3 text-center text-xs text-ink-muted">
                        {search().trim()
                          ? t('crm.companySearchNoMatch', {
                              query: search().trim(),
                            })
                          : t('crm.noCompaniesYet')}
                      </div>
                    </Show>
                  </Show>
                }
              >
                <CompanyListbox rowId={rowId} />
              </Show>
              <Show when={failed()}>
                <div
                  class="flex items-center gap-2 px-2 py-1 text-xs text-ink-muted"
                  role="alert"
                >
                  <span class="min-w-0 flex-1">
                    {t('crm.companySearchFailed')}
                  </span>
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => props.search?.retry()}
                  >
                    {t('common.retry')}
                  </Button>
                </div>
              </Show>
            </div>
          </Combobox.Content>
        </Layer>
      </Combobox.Portal>
    </Combobox>
  );
}
