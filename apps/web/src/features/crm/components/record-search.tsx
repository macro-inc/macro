import { CrmRecordIcon } from '@core/component/CrmRecordIcon';
import PlusIcon from '@icon/system/regular/plus.svg';
import type { CollectionNode } from '@kobalte/core';
import { Combobox } from '@kobalte/core/combobox';
import { Button, Layer } from '@ui';
import { createMemo, createSignal, Show } from 'solid-js';
import { PropertyIcon } from '../../database/components/property-icon';
import type { PipelineRecordType } from '../core/pipeline';
import { type RecordOption, recordDetail } from '../core/pipeline-record';
import {
  HighlightFirstMatch,
  leaveComposingEnter,
} from './combobox-first-match';
import { CrmListSkeleton } from './list-state';

/** A search result row: a record to pick, or the search itself as a record to create. */
type SearchItem =
  | { kind: 'record'; record: RecordOption }
  | { kind: 'create'; search: string };

const MAX_RESULTS = 50;

/** Find a company or contact by name or detail, or start a new one from the search. */
export function RecordSearch(props: {
  recordType: PipelineRecordType;
  options: RecordOption[];
  loading: boolean;
  /** Mount the menu here, e.g. a modal dialog's content, which hides body portals. */
  mount?: HTMLElement;
  onPick: (record: RecordOption) => void;
  onCreate: (search: string) => void;
}) {
  const [search, setSearch] = createSignal('');
  const noun = () => (props.recordType === 'company' ? 'company' : 'contact');
  const items = createMemo((): SearchItem[] => {
    const query = search().trim();
    const lower = query.toLowerCase();
    const matches = props.options
      .filter(
        (option) =>
          option.name.toLowerCase().includes(lower) ||
          option.detail.toLowerCase().includes(lower)
      )
      .slice(0, MAX_RESULTS)
      .map((record): SearchItem => ({ kind: 'record', record }));
    return query ? [...matches, { kind: 'create', search: query }] : matches;
  });
  return (
    <Combobox<SearchItem>
      multiple={false}
      options={items()}
      value={null}
      onChange={(item) => {
        if (!item) return;
        if (item.kind === 'record') props.onPick(item.record);
        else props.onCreate(item.search);
      }}
      onInputChange={setSearch}
      optionValue={(item) =>
        item.kind === 'record' ? item.record.id : 'create'
      }
      optionTextValue={(item) =>
        item.kind === 'record'
          ? `${item.record.name} ${item.record.detail}`
          : item.search
      }
      optionLabel={() => ''}
      defaultFilter={() => true}
      allowsEmptyCollection
      placement="bottom-start"
      gutter={8}
      sameWidth
      itemComponent={(itemProps: { item: CollectionNode<SearchItem> }) => (
        <Combobox.Item
          item={itemProps.item}
          class="flex w-full cursor-default items-center gap-2 rounded-lg px-2 py-1.5 text-left text-sm data-highlighted:bg-ink/5"
        >
          <Show
            when={
              itemProps.item.rawValue.kind === 'record' &&
              itemProps.item.rawValue.record
            }
            fallback={
              <>
                <PlusIcon class="size-3.5 shrink-0 text-ink-muted" />
                <Combobox.ItemLabel class="min-w-0 truncate text-ink">
                  Add {noun()} “{search().trim()}”
                </Combobox.ItemLabel>
              </>
            }
          >
            {(record) => (
              <>
                <CrmRecordIcon
                  targetType={
                    props.recordType === 'company' ? 'crm_company' : 'contact'
                  }
                  recordId={record().id}
                  size="sm"
                  class="shrink-0"
                />
                <Combobox.ItemLabel class="min-w-0 truncate text-ink">
                  {record().name}
                </Combobox.ItemLabel>
                {/* The detail takes only the room the name leaves, so a name
                    is cut only once its detail is gone. */}
                <span class="min-w-0 flex-1 basis-0 truncate text-end text-xs text-ink-extra-muted">
                  {recordDetail(record())}
                </span>
              </>
            )}
          </Show>
        </Combobox.Item>
      )}
    >
      <Combobox.Control class="flex min-w-0 flex-1 items-center gap-2">
        <PropertyIcon
          type="ENTITY"
          entityType={props.recordType === 'company' ? 'COMPANY' : 'CONTACT'}
          class="size-5 shrink-0 text-ink-muted"
        />
        <Combobox.Input
          aria-label={`Find or add a ${noun()}`}
          placeholder={`Find or add a ${noun()}…`}
          data-picker-focus
          autocomplete="off"
          data-1p-ignore
          class="ph-no-capture w-full min-w-0 bg-transparent text-xl/7 font-medium text-ink outline-none placeholder:text-ink-placeholder"
          on:keydown={leaveComposingEnter}
        />
      </Combobox.Control>
      <Combobox.Portal mount={props.mount}>
        <Layer depth={2}>
          {/* Kobalte widens the list past the field to fit its widest row,
              which ran off a phone's edge; it stops at the screen's. */}
          <Combobox.Content class="menu-surface z-action-menu max-w-[min(var(--kb-popper-content-available-width),calc(100vw-1rem))] overflow-hidden">
            <HighlightFirstMatch rows={items} />
            {/* Pressing an option must not move focus to the dialog, which
                closes the menu before the click selects it. */}
            <div class="p-1" onMouseDown={(event) => event.preventDefault()}>
              <Show
                when={items().length}
                fallback={
                  <Show
                    when={!props.loading}
                    fallback={
                      <CrmListSkeleton
                        label={`Loading ${noun() === 'company' ? 'companies' : 'contacts'}`}
                        count={4}
                        panel
                      />
                    }
                  >
                    <div class="px-2 py-3 text-center text-xs text-ink-muted">
                      {`Type a name to add a ${noun()}`}
                    </div>
                  </Show>
                }
              >
                <Combobox.Listbox class="max-h-64 overflow-y-auto scrollbar-hidden" />
              </Show>
            </div>
          </Combobox.Content>
        </Layer>
      </Combobox.Portal>
    </Combobox>
  );
}

/** The record picked in the search: its name, then its detail in the room the name leaves. */
export function PickedRecord(props: {
  recordType: PipelineRecordType;
  record: RecordOption;
  disabled: boolean;
  /** Absent when the row is added from the record's own page. */
  onChange?: () => void;
}) {
  return (
    <div class="flex min-w-0 items-center gap-2">
      <span class="min-w-0 truncate text-[13px] font-medium">
        {props.record.name}
      </span>
      <Show when={recordDetail(props.record)}>
        {(detail) => (
          <span class="min-w-0 flex-1 basis-0 truncate text-xs text-ink-extra-muted">
            {detail()}
          </span>
        )}
      </Show>
      <Show when={props.onChange}>
        {(change) => (
          <Button
            variant="ghost"
            size="xs"
            class="ml-auto shrink-0"
            data-picker-focus
            disabled={props.disabled}
            onClick={change()}
          >
            Change {props.recordType}
          </Button>
        )}
      </Show>
    </div>
  );
}
