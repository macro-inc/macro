import { MenuScrollArea } from '@core/component/ScrollArea';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowBendDownRightIcon from '@icon/system/regular/arrow-bend-down-right.svg';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import { Popover } from '@kobalte/core/popover';
import { Button } from '@ui/components/Button';
import { inputClasses } from '@ui/components/Input';
import { Skeleton } from '@ui/components/Skeleton';
import { createMemo, createSignal, For, onCleanup, Show } from 'solid-js';
import { PropertyIcon } from '../../database-shared/property-icon';
import type { EntityPropertyEditing } from '../context/entity-property-editing';
import {
  columnSchemaMessage,
  type DatabaseSchemaChange,
} from '../core/column-schema';
import type { DatabaseViewColumn } from '../core/database-view';
import {
  defaultEntityPropertyColumnName,
  type EntityPropertyDefinitionChoice,
  type EntityPropertySourceColumn,
  entityPropertySourceColumns,
  groupEntityPropertyDefinitions,
  isPersonalPropertyDefinition,
} from '../core/entity-property';

export type EntityPropertyEditorResult = {
  name: string;
  sourceColumnId: string;
  targetPropertyId: string;
};

export type EntityPropertyEditorProps = {
  mode: 'create' | 'edit';
  columns: readonly DatabaseViewColumn[];
  /** Excluded from source column choices when editing an existing column. */
  ownColumnId?: string;
  initialSourceColumnId?: string;
  initialTargetPropertyId?: string;
  useDefinitions: EntityPropertyEditing['useDefinitions'];
  /** Touch sheet layout: full width, 44px rows, and no auto-focus on mount. */
  sheet?: boolean;
  /** Returns to the prior sheet page instead of dismissing the whole drawer. */
  onBack?: () => void;
  onSave: (value: EntityPropertyEditorResult) => DatabaseSchemaChange;
  onCancel: () => void;
};

/**
 * Two-step picker for creating or retargeting an entity-property column:
 * 1. Pick a compatible single-entity source column (auto-selected if only one).
 * 2. Pick a custom or system property on that entity type and confirm the name.
 */
export function EntityPropertyEditor(props: EntityPropertyEditorProps) {
  const sourceColumns = createMemo(() =>
    entityPropertySourceColumns(props.columns, props.ownColumnId)
  );
  const initialSource = () => {
    const initial = props.initialSourceColumnId;
    if (initial && sourceColumns().some((column) => column.id === initial)) {
      return initial;
    }
    return sourceColumns().length === 1 ? sourceColumns()[0].id : undefined;
  };
  const [sourceColumnId, setSourceColumnId] = createSignal<string | undefined>(
    initialSource()
  );
  const [pickingSource, setPickingSource] = createSignal(
    props.mode === 'create' && !initialSource()
  );
  const [selectedPropertyId, setSelectedPropertyId] = createSignal<
    string | undefined
  >(props.initialTargetPropertyId);
  const [search, setSearch] = createSignal('');
  const [name, setName] = createSignal('');
  const [nameEdited, setNameEdited] = createSignal(false);
  const [pending, setPending] = createSignal(false);
  const [saveError, setSaveError] = createSignal('');
  let mounted = true;
  onCleanup(() => {
    mounted = false;
  });

  const selectedSource = createMemo<EntityPropertySourceColumn | undefined>(
    () => sourceColumns().find((column) => column.id === sourceColumnId())
  );
  const catalog = props.useDefinitions(
    () => selectedSource()?.specificEntityType,
    () => !!selectedSource()
  );
  const grouped = createMemo(() => {
    const source = selectedSource();
    if (!source) return { custom: [], system: [] };
    return groupEntityPropertyDefinitions(
      source.specificEntityType,
      catalog.definitions(),
      search()
    );
  });
  const selectedDefinition = createMemo(() =>
    catalog
      .definitions()
      .find((definition) => definition.id === selectedPropertyId())
  );
  const existingNames = createMemo(() =>
    props.columns.map((column) => column.name)
  );
  const showSourceStep = () => pickingSource() || !selectedSource();
  const hasMultipleSources = () => sourceColumns().length > 1;
  const canSave = () => {
    const source = selectedSource();
    const targetId = selectedPropertyId();
    if (!source || !targetId || pending()) return false;
    if (props.mode === 'create') return !!name().trim();
    return (
      source.id !== props.initialSourceColumnId ||
      targetId !== props.initialTargetPropertyId
    );
  };

  function chooseSource(column: EntityPropertySourceColumn) {
    const previousType = selectedSource()?.specificEntityType;
    setSourceColumnId(column.id);
    setPickingSource(false);
    setSaveError('');
    if (previousType && previousType !== column.specificEntityType) {
      setSelectedPropertyId(undefined);
      setSearch('');
      if (props.mode === 'create' && !nameEdited()) setName('');
      return;
    }
    const definition = selectedDefinition();
    if (props.mode === 'create' && !nameEdited() && definition) {
      setName(
        defaultEntityPropertyColumnName(
          column.name,
          definition.displayName,
          existingNames()
        )
      );
    }
  }

  function chooseProperty(definition: EntityPropertyDefinitionChoice) {
    setSelectedPropertyId(definition.id);
    setSaveError('');
    if (props.mode === 'create' && !nameEdited()) {
      const source = selectedSource();
      if (source) {
        setName(
          defaultEntityPropertyColumnName(
            source.name,
            definition.displayName,
            existingNames()
          )
        );
      }
    }
  }

  async function save() {
    const source = selectedSource();
    const targetId = selectedPropertyId();
    if (!source || !targetId || !canSave()) return;
    setPending(true);
    setSaveError('');
    const saved = await props.onSave({
      name: name().trim(),
      sourceColumnId: source.id,
      targetPropertyId: targetId,
    });
    if (!mounted) return;
    setPending(false);
    if (saved.isErr()) setSaveError(columnSchemaMessage(saved.error));
  }

  const onInputKeyDown = (event: KeyboardEvent) => {
    event.stopPropagation();
    if (event.isComposing) return;
    if (event.key === 'Enter' && canSave()) {
      event.preventDefault();
      fireAndForget(save(), 'database');
    } else if (event.key === 'Escape') {
      event.preventDefault();
      props.onCancel();
    }
  };

  const rowClass = () =>
    props.sheet
      ? 'flex min-h-11 w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-sm outline-none not-touch:hover:bg-hover focus-visible:ring-2 focus-visible:ring-ink/50'
      : 'flex min-h-7 w-full items-center gap-2 rounded-md px-2 py-1 text-left text-xs outline-none not-touch:hover:bg-hover focus-visible:ring-2 focus-visible:ring-ink/50';

  const renderDefinitionRow = (definition: EntityPropertyDefinitionChoice) => {
    const selected = () => selectedPropertyId() === definition.id;
    return (
      <button
        type="button"
        role="option"
        aria-selected={selected()}
        data-press-surface={props.sheet ? '' : undefined}
        class={rowClass()}
        classList={{ 'bg-hover/70 font-medium': selected() }}
        onClick={() => chooseProperty(definition)}
      >
        <PropertyIcon
          type={definition.valueType}
          entityType={definition.specificEntityType}
          class="size-3.5 shrink-0 text-ink-muted"
        />
        <span class="min-w-0 flex-1 truncate">{definition.displayName}</span>
        <Show when={isPersonalPropertyDefinition(definition)}>
          <span class="shrink-0 rounded bg-hover px-1.5 py-0.5 text-[10px] font-normal text-ink-muted">
            Personal
          </span>
        </Show>
        <Show when={selected()}>
          <CheckIcon class="size-3.5 shrink-0 text-ink" />
        </Show>
      </button>
    );
  };

  return (
    <div
      class={
        props.sheet
          ? 'flex flex-col gap-3 px-4 pb-4 text-sm text-ink'
          : 'flex w-[22rem] max-w-[calc(100vw-2rem)] flex-col gap-3 p-3 text-xs text-ink'
      }
    >
      <div class="flex items-center gap-2 font-medium">
        <Show when={props.sheet}>
          <Button
            variant="ghost"
            size="icon-xl"
            aria-label="Back"
            onClick={() => {
              if (props.mode === 'edit' && showSourceStep()) {
                setPickingSource(false);
              } else if (
                props.mode === 'create' &&
                !showSourceStep() &&
                hasMultipleSources()
              ) {
                setPickingSource(true);
              } else {
                (props.onBack ?? props.onCancel)();
              }
            }}
          >
            <ArrowLeftIcon class="size-4" />
          </Button>
        </Show>
        <ArrowBendDownRightIcon class="size-4 shrink-0 text-ink-muted" />
        <span class="min-w-0 flex-1 truncate">
          {props.mode === 'edit'
            ? 'Edit property link'
            : showSourceStep()
              ? 'Choose source column'
              : 'New entity property column'}
        </span>
      </div>

      <Show
        when={showSourceStep()}
        fallback={
          <>
            <Show when={selectedSource()}>
              {(source) => (
                <div class="flex items-center justify-between gap-2 rounded-md border border-edge-muted bg-hover/40 px-2.5 py-1.5">
                  <div class="flex min-w-0 items-center gap-2">
                    <PropertyIcon
                      type="ENTITY"
                      entityType={source().specificEntityType}
                      class="size-3.5 shrink-0 text-ink-muted"
                    />
                    <span class="truncate font-medium">{source().name}</span>
                  </div>
                  <Show when={hasMultipleSources()}>
                    <Button
                      variant="ghost"
                      size="xs"
                      onClick={() => setPickingSource(true)}
                    >
                      Change
                    </Button>
                  </Show>
                </div>
              )}
            </Show>

            <div class="relative">
              <SearchIcon class="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-ink-muted" />
              <input
                type="search"
                aria-label="Search properties"
                placeholder="Search properties…"
                value={search()}
                class={inputClasses({
                  size: props.sheet ? 'md' : 'sm',
                  class: 'pl-8',
                })}
                ref={(element) => {
                  if (!props.sheet) queueMicrotask(() => element.focus());
                }}
                onInput={(event) => setSearch(event.currentTarget.value)}
                onKeyDown={onInputKeyDown}
              />
            </div>

            {(() => {
              const list = (
                <div
                  role="listbox"
                  aria-label="Entity properties"
                  class="flex flex-col gap-2"
                >
                  <Show
                    when={!catalog.loading()}
                    fallback={
                      <Skeleton.List
                        label="Loading properties"
                        count={4}
                        class="p-1"
                      />
                    }
                  >
                    <Show
                      when={
                        grouped().custom.length > 0 ||
                        grouped().system.length > 0
                      }
                      fallback={
                        <p class="px-2 py-3 text-center text-ink-muted">
                          {search().trim()
                            ? 'No matching properties.'
                            : 'No properties available for this column.'}
                        </p>
                      }
                    >
                      <Show when={grouped().custom.length > 0}>
                        <div class="flex flex-col gap-0.5">
                          <span class="px-2 py-0.5 text-[11px] font-medium text-ink-muted">
                            Custom properties
                          </span>
                          <For each={grouped().custom}>
                            {renderDefinitionRow}
                          </For>
                        </div>
                      </Show>
                      <Show when={grouped().system.length > 0}>
                        <div class="flex flex-col gap-0.5">
                          <span class="px-2 py-0.5 text-[11px] font-medium text-ink-muted">
                            System properties
                          </span>
                          <For each={grouped().system}>
                            {renderDefinitionRow}
                          </For>
                        </div>
                      </Show>
                    </Show>
                  </Show>
                </div>
              );
              return props.sheet ? (
                list
              ) : (
                <MenuScrollArea class="max-h-52 pr-0.5">{list}</MenuScrollArea>
              );
            })()}

            <Show
              when={
                selectedDefinition() &&
                isPersonalPropertyDefinition(selectedDefinition()!)
              }
            >
              <p class="rounded-md bg-hover/50 px-2.5 py-1.5 text-ink-muted">
                Personal property — only you will see its values.
              </p>
            </Show>

            <Show when={props.mode === 'create'}>
              <label class="flex flex-col gap-1">
                <span class="text-ink-muted">Column name</span>
                <input
                  aria-label="Column name"
                  maxlength={200}
                  value={name()}
                  placeholder="Column name"
                  class={inputClasses({ size: props.sheet ? 'md' : 'sm' })}
                  onInput={(event) => {
                    setNameEdited(true);
                    setName(event.currentTarget.value);
                  }}
                  onKeyDown={onInputKeyDown}
                />
              </label>
            </Show>

            <Show when={saveError()}>
              <p role="alert" class="text-failure-ink">
                {saveError()}
              </p>
            </Show>

            <div class="flex justify-end gap-2">
              <Button variant="ghost" size="sm" onClick={props.onCancel}>
                Cancel
              </Button>
              <Button
                variant="primary"
                size="sm"
                disabled={!canSave()}
                onClick={() => fireAndForget(save(), 'database')}
              >
                {pending()
                  ? 'Saving…'
                  : props.mode === 'create'
                    ? 'Add column'
                    : 'Save'}
              </Button>
            </div>
          </>
        }
      >
        <div class="flex flex-col gap-1">
          <p class="text-ink-muted">
            Pick an entity column whose property you want to show live in this
            table.
          </p>
          <Show
            when={sourceColumns().length > 0}
            fallback={
              <p class="rounded-md bg-hover/50 px-2.5 py-2 text-ink-muted">
                Add a Documents, Tasks, Projects, Companies, or Contacts column
                first.
              </p>
            }
          >
            <div class="flex flex-col gap-0.5 pt-1">
              <For each={sourceColumns()}>
                {(column) => (
                  <button
                    type="button"
                    data-press-surface={props.sheet ? '' : undefined}
                    class={rowClass()}
                    classList={{
                      'bg-hover/70 font-medium': sourceColumnId() === column.id,
                    }}
                    onClick={() => chooseSource(column)}
                  >
                    <PropertyIcon
                      type="ENTITY"
                      entityType={column.specificEntityType}
                      class="size-3.5 shrink-0 text-ink-muted"
                    />
                    <span class="min-w-0 flex-1 truncate">{column.name}</span>
                    <CaretRightIcon class="size-3.5 shrink-0 text-ink-muted" />
                  </button>
                )}
              </For>
            </div>
          </Show>
        </div>
        <div class="flex justify-end">
          <Button variant="ghost" size="sm" onClick={props.onCancel}>
            Cancel
          </Button>
        </div>
      </Show>
    </div>
  );
}

/** Shared create/edit wiring used by both the desktop popover and mobile sheet. */
export function EntityPropertyColumnEditor(props: {
  mode: 'create' | 'edit';
  replace?: boolean;
  column: DatabaseViewColumn;
  editing: EntityPropertyEditing;
  sheet?: boolean;
  onBack?: () => void;
  onClose: () => void;
}) {
  return (
    <EntityPropertyEditor
      mode={props.mode}
      sheet={props.sheet}
      columns={props.editing.columns()}
      ownColumnId={props.mode === 'edit' ? props.column.id : undefined}
      initialSourceColumnId={
        props.mode === 'edit'
          ? props.column.entityProperty?.sourceColumnId
          : undefined
      }
      initialTargetPropertyId={
        props.mode === 'edit'
          ? props.column.entityProperty?.targetPropertyId
          : undefined
      }
      useDefinitions={props.editing.useDefinitions}
      onBack={props.onBack}
      onCancel={props.onClose}
      onSave={({ name, sourceColumnId, targetPropertyId }) => {
        const saved =
          props.mode === 'edit'
            ? props.editing.setEntityProperty(props.column.id, {
                sourceColumnId,
                targetPropertyId,
              })
            : props.editing
                .createEntityPropertyColumn({
                  name,
                  sourceColumnId,
                  targetPropertyId,
                  beside: props.column.id,
                  replace: !!props.replace,
                })
                .map(() => undefined);
        return saved.map(() => props.onClose());
      }}
    />
  );
}

/** Desktop popover wrapper for creating or retargeting an entity-property column. */
export function EntityPropertyColumnPopover(props: {
  mode: { kind: 'edit' } | { kind: 'create'; replace: boolean } | undefined;
  column: DatabaseViewColumn;
  editing: EntityPropertyEditing;
  anchorRef: () => HTMLElement;
  onClose: () => void;
  onRestoreFocus: () => void;
}) {
  return (
    <Popover
      open={!!props.mode}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      anchorRef={props.anchorRef}
      placement="bottom-start"
      gutter={4}
    >
      <Popover.Portal>
        <Popover.Content
          aria-label={
            props.column.entityProperty
              ? `${props.column.name} property link`
              : 'New entity property column'
          }
          onFocusOutside={(event) => event.preventDefault()}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            props.onRestoreFocus();
          }}
          class="menu-surface z-action-menu outline-none"
        >
          <Show when={props.mode} keyed>
            {(mode) => (
              <EntityPropertyColumnEditor
                mode={mode.kind}
                replace={mode.kind === 'create' ? mode.replace : false}
                column={props.column}
                editing={props.editing}
                onClose={props.onClose}
              />
            )}
          </Show>
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}
