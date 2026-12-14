import ArrowBendDownRightIcon from '@icon/system/regular/arrow-bend-down-right.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import DatabaseIcon from '@icon/system/regular/database.svg';
import FunctionIcon from '@icon/system/regular/function.svg';
import { Dropdown } from '@ui/components/Dropdown';
import { Skeleton } from '@ui/components/Skeleton';
import { type Accessor, createSignal, For, type JSX, Show } from 'solid-js';
import { PropertyIcon } from '../../database-shared/property-icon';
import {
  castFor,
  castTargetOf,
  type DatabaseColumnCast,
  type DatabaseColumnCasts,
  type DatabaseColumnConversion,
  type DatabaseColumnKind,
  type DatabaseColumnTypeChange,
  type DatabaseRelationTable,
  type DatabaseRelationTargets,
} from '../core/column-schema';
import type { DatabaseViewColumn } from '../core/database-view';

const types: { label: string; to: DatabaseColumnKind }[] = [
  { label: 'Text', to: { type: 'text' } },
  { label: 'Number', to: { type: 'number' } },
  { label: 'Percentage', to: { type: 'percentage' } },
  { label: 'Select', to: { type: 'select', multi: false } },
  { label: 'Multi-select', to: { type: 'select', multi: true } },
  { label: 'Date', to: { type: 'date' } },
  { label: 'Time range', to: { type: 'date_range' } },
  { label: 'Checkbox', to: { type: 'boolean' } },
  { label: 'URL', to: { type: 'link' } },
  { label: 'People', to: { type: 'entity', target: 'USER', multi: false } },
  {
    label: 'Documents',
    to: { type: 'entity', target: 'DOCUMENT', multi: false },
  },
  { label: 'Tasks', to: { type: 'entity', target: 'TASK', multi: false } },
  {
    label: 'Projects',
    to: { type: 'entity', target: 'INITIATIVE', multi: false },
  },
];

/** A checked type some values do not fit, offered as a new column beside this one. */
export type DatabaseColumnConversionChoice = Omit<
  DatabaseColumnConversion,
  'columnName'
> & {
  cast: Extract<DatabaseColumnCast, { verdict: 'checked' }>;
};

export type ColumnTypeMenuProps = {
  column: DatabaseViewColumn;
  tables?: DatabaseRelationTargets;
  /** The dry run, read while the submenu is open. */
  loadCasts?: (
    open: Accessor<boolean>
  ) => Accessor<DatabaseColumnCasts> | undefined;
  onChange: (change: DatabaseColumnTypeChange) => void;
  /**
   * A type some values do not fit is never changed in place; without this
   * it is not offered.
   */
  onConvertToNewColumn?: (choice: DatabaseColumnConversionChoice) => void;
  /** Offer a formula; the host decides where the formula column goes. */
  onFormula?: () => void;
  /** Offer an entity property column; omitted when disabled by flag or read-only. */
  onEntityProperty?: () => void;
  /** Whether the table has a compatible single-entity column to read properties from. */
  hasEntityPropertySource?: boolean;
};

/**
 * The types a column can change to and what choosing one does: the state
 * behind the Change type list, whichever menu draws it.
 */
export function createColumnTypeChoices(
  props: ColumnTypeMenuProps,
  /** Whether the list is on screen, which starts the dry run. */
  open: Accessor<boolean>
) {
  const protectedType = () =>
    props.column.protections?.includes('change_type') ?? false;
  const casts = props.loadCasts?.(open);
  const castOf = (to: DatabaseColumnKind) =>
    casts ? castFor(casts(), to) : undefined;
  const selected = (to: DatabaseColumnKind) => {
    if (to.type === 'relation')
      return (
        props.column.relation?.databaseId === to.database &&
        props.column.relation.tableId === to.table
      );
    const target = castTargetOf(to);
    // Numeric options and tags use the same single/multiple choice controls.
    const dataType =
      props.column.dataType === 'SELECT_NUMBER' ||
      props.column.dataType === 'TAG'
        ? 'SELECT_STRING'
        : props.column.dataType;
    return (
      !props.column.relation &&
      dataType === target.dataType &&
      props.column.isMultiSelect === target.isMultiSelect &&
      (props.column.specificEntityType ?? undefined) ===
        target.specificEntityType &&
      !!props.column.percentage === !!target.percentage
    );
  };
  // Keep a multi-valued reference column represented by its current menu item.
  const menuTypes = () => {
    if (props.column.formula)
      return [
        { label: 'Number', to: { type: 'number' as const } },
        { label: 'Percentage', to: { type: 'percentage' as const } },
      ];
    return types.map((item) =>
      item.to.type === 'entity' &&
      props.column.dataType === 'ENTITY' &&
      !props.column.relation &&
      props.column.specificEntityType === item.to.target
        ? { ...item, to: { ...item.to, multi: props.column.isMultiSelect } }
        : item
    );
  };
  /** Keep the current type visible; leave out types no value converts to. */
  const offered = (to: DatabaseColumnKind) => {
    if (selected(to)) return true;
    const cast = castOf(to);
    if (cast?.verdict === 'never') return false;
    return !misfits(cast) || !!props.onConvertToNewColumn;
  };
  const checking = () => casts?.().status === 'loading';
  const relationTo = (table: DatabaseRelationTable): DatabaseColumnKind => ({
    type: 'relation',
    database: table.databaseId,
    table: table.tableId,
  });
  const offeredTables = (tables: DatabaseRelationTable[]) =>
    tables.filter((table) => offered(relationTo(table)));
  const offeredDatabases = () =>
    (props.tables?.elsewhere ?? [])
      .map((database) => ({
        ...database,
        tables: offeredTables(database.tables),
      }))
      .filter((database) => database.tables.length > 0);
  const choose = (label: string, to: DatabaseColumnKind) => {
    if (protectedType() || selected(to)) return;
    const cast = castOf(to);
    if (misfits(cast)) {
      props.onConvertToNewColumn?.({ to, label, cast });
      return;
    }
    const read = casts?.();
    props.onChange({
      to,
      baseVersion: read?.status === 'ready' ? read.version : undefined,
    });
  };

  return {
    protectedType,
    checking,
    castOf,
    selected,
    relationTo,
    choose,
    /** The types on offer, the column's own among them. */
    types: () => menuTypes().filter((type) => offered(type.to)),
    /** Tables of this database a relation can point at. */
    tablesHere: () =>
      props.column.formula ? [] : offeredTables(props.tables?.here ?? []),
    /** Other databases with a table a relation can point at. */
    databases: () => (props.column.formula ? [] : offeredDatabases()),
    /** The column's type as the list names it; undefined for one it does not list. */
    currentLabel: () =>
      menuTypes().find((type) => selected(type.to))?.label ??
      [
        ...(props.tables?.here ?? []),
        ...(props.tables?.elsewhere ?? []).flatMap(
          (database) => database.tables
        ),
      ].find((table) => selected(relationTo(table)))?.name,
  };
}

/** What a type's row says under its name when some values do not fit it. */
export function castDescription(
  cast: DatabaseColumnCast | undefined
): string | undefined {
  if (!misfits(cast)) return undefined;

  return [cast.summary, 'Converts into a new column']
    .filter((part) => !!part)
    .join(' · ');
}

export function ColumnTypeMenu(props: ColumnTypeMenuProps) {
  const [open, setOpen] = createSignal(false);
  const choices = createColumnTypeChoices(props, open);
  const { protectedType, checking, castOf, selected, choose } = choices;
  const relationItem = (table: DatabaseRelationTable) => {
    const to = choices.relationTo(table);
    return (
      <TypeItem
        label={table.name}
        cast={castOf(to)}
        icon={<PropertyIcon type="ENTITY" relation />}
        selected={selected(to)}
        onSelect={() => choose(table.name, to)}
      />
    );
  };
  return (
    <Dropdown.Sub open={open()} onOpenChange={setOpen}>
      <Dropdown.SubTrigger
        disabled={protectedType()}
        title={protectedType() ? 'This column’s type is protected.' : undefined}
      >
        <PropertyIcon
          type={props.column.dataType}
          entityType={props.column.specificEntityType}
          relation={!!props.column.relation}
          percentage={!!props.column.percentage}
        />
        <span class="flex-1">Change type</span>
        <CaretRightIcon class="size-3" />
      </Dropdown.SubTrigger>
      <Dropdown.SubContent class="w-60 max-h-[min(28rem,80vh)] overflow-y-auto">
        <Show when={checking()}>
          <Skeleton.List label="Checking values" count={4} class="p-1" />
        </Show>
        <Show when={!checking()}>
          <Dropdown.Group>
            <For each={choices.types()}>
              {(type) => (
                <TypeItem
                  label={type.label}
                  cast={castOf(type.to)}
                  icon={
                    <PropertyIcon
                      type={castTargetOf(type.to).dataType}
                      entityType={castTargetOf(type.to).specificEntityType}
                      percentage={!!castTargetOf(type.to).percentage}
                    />
                  }
                  selected={selected(type.to)}
                  onSelect={() => choose(type.label, type.to)}
                />
              )}
            </For>
          </Dropdown.Group>
          <Show when={props.onFormula || props.onEntityProperty}>
            <Dropdown.Group>
              <Show when={props.onFormula}>
                {(onFormula) => (
                  <Dropdown.Item
                    disabled={protectedType()}
                    onSelect={() => onFormula()()}
                  >
                    <FunctionIcon class="size-3.5 shrink-0 text-ink-muted" />
                    <Dropdown.ItemLabel class="flex-1">
                      Formula
                    </Dropdown.ItemLabel>
                  </Dropdown.Item>
                )}
              </Show>
              <Show when={props.onEntityProperty}>
                {(onEntityProperty) => (
                  <Dropdown.Item
                    disabled={protectedType() || !props.hasEntityPropertySource}
                    onSelect={() => onEntityProperty()()}
                  >
                    <ArrowBendDownRightIcon class="size-3.5 shrink-0 text-ink-muted" />
                    <span class="flex min-w-0 flex-1 flex-col">
                      <Dropdown.ItemLabel class="truncate">
                        Entity property
                      </Dropdown.ItemLabel>
                      <Show when={!props.hasEntityPropertySource}>
                        <Dropdown.ItemDescription class="text-xs text-ink-muted">
                          Add a Documents, Tasks, Projects, Companies, or
                          Contacts column first
                        </Dropdown.ItemDescription>
                      </Show>
                    </span>
                  </Dropdown.Item>
                )}
              </Show>
            </Dropdown.Group>
          </Show>
          <Show when={choices.tablesHere().length}>
            <Dropdown.Group>
              <Dropdown.GroupLabel>Related table</Dropdown.GroupLabel>
              <For each={choices.tablesHere()}>{relationItem}</For>
            </Dropdown.Group>
          </Show>
          <Show when={choices.databases().length}>
            <Dropdown.Group>
              <Dropdown.GroupLabel>Other databases</Dropdown.GroupLabel>
              <For each={choices.databases()}>
                {(database) => (
                  <Dropdown.Sub>
                    <Dropdown.SubTrigger>
                      <DatabaseIcon class="size-3.5 shrink-0 text-ink-muted" />
                      <span class="flex-1 truncate">{database.name}</span>
                      <CaretRightIcon class="size-3" />
                    </Dropdown.SubTrigger>
                    <Dropdown.SubContent class="w-60 max-h-[min(28rem,80vh)] overflow-y-auto">
                      <For each={database.tables}>{relationItem}</For>
                    </Dropdown.SubContent>
                  </Dropdown.Sub>
                )}
              </For>
            </Dropdown.Group>
          </Show>
        </Show>
      </Dropdown.SubContent>
    </Dropdown.Sub>
  );
}

/** A checked type some values do not fit. */
function misfits(
  cast: DatabaseColumnCast | undefined
): cast is Extract<DatabaseColumnCast, { verdict: 'checked' }> {
  return cast?.verdict === 'checked' && cast.failures > 0;
}

/** One offered type; a checked one says which values do not fit. */
function TypeItem(props: {
  label: string;
  cast: DatabaseColumnCast | undefined;
  icon: JSX.Element;
  selected: boolean;
  onSelect: () => void;
}) {
  const description = () => castDescription(props.cast);
  return (
    <Dropdown.Item
      aria-current={props.selected ? 'true' : undefined}
      onSelect={props.onSelect}
    >
      {props.icon}
      <span class="flex min-w-0 flex-1 flex-col">
        <Dropdown.ItemLabel class="truncate">{props.label}</Dropdown.ItemLabel>
        <Show when={description()}>
          {(text) => (
            <Dropdown.ItemDescription class="text-xs text-ink-muted">
              {text()}
            </Dropdown.ItemDescription>
          )}
        </Show>
      </span>
      <Show when={props.selected}>
        <CheckIcon class="size-3.5" />
      </Show>
    </Dropdown.Item>
  );
}
