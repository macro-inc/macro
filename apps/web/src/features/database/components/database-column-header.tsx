import { fireAndForget } from '@core/util/fireAndForget';
import ArrowBendDownRightIcon from '@icon/system/regular/arrow-bend-down-right.svg';
import ArrowDownIcon from '@icon/system/regular/arrow-down.svg';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import ArrowUpIcon from '@icon/system/regular/arrow-up.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import ColumnsPlusLeftIcon from '@icon/system/regular/columns-plus-left.svg';
import ColumnsPlusRightIcon from '@icon/system/regular/columns-plus-right.svg';
import FunctionIcon from '@icon/system/regular/function.svg';
import FunnelIcon from '@icon/system/regular/funnel-simple.svg';
import ListBulletsIcon from '@icon/system/regular/list-bullets.svg';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import TextAlignLeftIcon from '@icon/system/regular/text-align-left.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import WarningCircleIcon from '@icon/system/regular/warning-circle.svg';
import XIcon from '@icon/system/regular/x.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import { Popover } from '@kobalte/core/popover';
import { Key } from '@solid-primitives/keyed';
import { Button } from '@ui/components/Button';
import { ConfirmDialog } from '@ui/components/ConfirmDialog';
import { DeleteDialog } from '@ui/components/DeleteDialog';
import { Dropdown } from '@ui/components/Dropdown';
import { Tooltip } from '@ui/components/Tooltip';
import { cn } from '@ui/utils/classname';
import type { JSX } from 'solid-js';
import { createSignal, createUniqueId, For, onCleanup, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import {
  ContextMenuContent,
  MenuItem,
  MenuSeparator,
} from '../../../lib/core/component/ContextMenu';
import { ColumnFilterPanel } from '../../database-shared/database-view-filters';
import { PropertyIcon } from '../../database-shared/property-icon';
import { OptionPill } from '../../database-shared/select-pill';
import { useColumnFilter } from '../context/column-filter';
import { type ColumnMenuAction, useColumnMenu } from '../context/column-menu';
import { useColumnUsage } from '../context/column-usage';
import { useEntityPropertyEditing } from '../context/entity-property-editing';
import { useFormulaEditing } from '../context/formula-editing';
import { useOptionEditing } from '../context/option-editing';
import {
  columnSchemaMessage,
  type DatabaseColumnCastsSource,
  type DatabaseColumnConversion,
  type DatabaseColumnTypeChange,
  type DatabaseRelationTargets,
  type DatabaseSchemaChange,
} from '../core/column-schema';
import { type DatabaseViewColumn, isOptionColumn } from '../core/database-view';
import {
  entityPropertyLinkLabel,
  entityPropertySourceColumns,
  entityPropertyStatusMessage,
} from '../core/entity-property';
import { columnDeleteNote } from '../core/forms-usage';
import { defaultFormulaColumnName } from '../core/property-creation';
import { filterOperators, filtersColumn } from '../core/view-query';
import { isWrappableColumn } from '../core/views';
import {
  ColumnTypeMenu,
  type ColumnTypeMenuProps,
  type DatabaseColumnConversionChoice,
} from './column-type-menu';
import {
  EntityPropertyColumnEditor,
  EntityPropertyColumnPopover,
} from './entity-property-editor';
import { FormulaEditor } from './formula-editor';
import { createInlineRename } from './inline-rename';
import { OptionEditor } from './option-editor';

export type DatabaseColumnHeaderProps = {
  column: DatabaseViewColumn;
  compact?: boolean;
  /** All columns of the open table (including hidden ones), used to resolve link labels for read-only viewers too. */
  tableColumns?: readonly DatabaseViewColumn[];
  registerRename?: (rename: (() => void) | undefined) => void;
  /** Enter accepts the name and starts editing this column's first cell. */
  onEnter?: () => void;
  onChangeType?: (
    columnId: string,
    change: DatabaseColumnTypeChange
  ) => DatabaseSchemaChange;
  /** Add a column of another type beside this one, with the values that convert. */
  onConvert?: (
    columnId: string,
    conversion: DatabaseColumnConversion
  ) => DatabaseSchemaChange<string>;
  onDelete?: (columnId: string) => DatabaseSchemaChange;
  relationTables?: DatabaseRelationTargets;
  /** The type menu's dry run; without it every type is offered as is. */
  columnCasts?: DatabaseColumnCastsSource;
  dragHandle?: JSX.HTMLAttributes<HTMLDivElement>;
  headerRef?: (element: HTMLDivElement) => void;
  dragging?: boolean;
  sortDirection?: 'asc' | 'desc';
  canRename?: boolean;
  onRename?: (
    columnId: string,
    name: string,
    previousName: string
  ) => DatabaseSchemaChange;
  onSort: (columnId: string, direction: 'asc' | 'desc' | null) => void;
  /** Whether the column's text wraps onto more lines. */
  wrap?: boolean;
  /** Turns the column's text wrapping on or off; text columns only. */
  onWrap?: (columnId: string, wrap: boolean) => void;
  onMove?: (columnId: string, direction: 'left' | 'right') => void;
  /** Add a new column beside this one. */
  onInsert?: (columnId: string, side: 'left' | 'right') => void;
  canMoveLeft?: boolean;
  canMoveRight?: boolean;
  /** Drawn on the header's right edge. */
  resizeHandle?: JSX.Element;
};

/** Header interactions stay local; the host supplies the persisted rename. */
export function DatabaseColumnHeader(props: DatabaseColumnHeaderProps) {
  const columnUsage = useColumnUsage();
  /** The host's own menu, in place of the dropdown: a sheet on touch. */
  const HostMenu = useColumnMenu();
  const [operating, setOperating] = createSignal(false);
  const [menuOpen, setMenuOpen] = createSignal(false);
  const [deleteOpen, setDeleteOpen] = createSignal(false);
  const [converting, setConverting] =
    createSignal<DatabaseColumnConversionChoice>();
  const [optionsOpen, setOptionsOpen] = createSignal(false);
  const columnFilter = useColumnFilter();
  const [filterOpen, setFilterOpen] = createSignal(false);
  const filtered = () =>
    !!columnFilter && filtersColumn(columnFilter.filter(), props.column.id);
  /** A new formula column takes this one's place, or goes beside it; an existing one is edited. */
  const [formulaEditing, setFormulaEditing] = createSignal<
    { kind: 'edit' } | { kind: 'create'; replace: boolean }
  >();
  const formulas = useFormulaEditing();
  const [entityPropertyEditing, setEntityPropertyEditing] = createSignal<
    { kind: 'edit' } | { kind: 'create'; replace: boolean }
  >();
  const entityProperties = useEntityPropertyEditing();
  /** What opens once the menu has closed, instead of the menu giving focus back. */
  let requested: 'options' | (() => void) | undefined;
  const openRequestedOptions = (event: Event) => {
    const open = requested;
    if (!open) return;
    requested = undefined;
    event.preventDefault();
    if (open === 'options') setOptionsOpen(true);
    else open();
  };
  /** A formula may take the place of a column that never held a value, unless it is the table's only one. */
  const formulaReplaces = () =>
    !!props.column.inferType && (formulas?.columns().length ?? 0) > 1;
  const entityPropertyReplaces = () =>
    !!props.column.inferType && (entityProperties()?.columns().length ?? 0) > 1;
  const entityPropertyLink = () =>
    entityPropertyLinkLabel(
      props.column,
      props.tableColumns ?? entityProperties()?.columns() ?? [],
      props.column.entityProperty?.targetPropertyName
    );
  const entityPropertyWarning = () =>
    entityPropertyStatusMessage(props.column.entityProperty?.targetStatus);
  const editing = useOptionEditing();
  const errorId = createUniqueId();
  let header!: HTMLDivElement;
  let input: HTMLInputElement | undefined;
  let mounted = true;
  onCleanup(() => {
    mounted = false;
    props.registerRename?.(undefined);
  });
  const canRename = () =>
    !props.column.fixedOptions && !!props.canRename && !!props.onRename;
  const focusHeader = () => header?.isConnected && header.focus();
  const restoreFocus = () => queueMicrotask(focusHeader);
  const columnRename = createInlineRename({
    name: (target: { id: string; name: string }) => target.name,
    rename: (target, name) => {
      if (!props.onRename) throw new Error('Renaming a column needs onRename');
      return props.onRename(target.id, name, target.name);
    },
    failureMessage: columnSchemaMessage,
    emptyName: { message: 'Enter a column name.', onBlur: 'cancel' },
    input: () => input,
    restoreFocus: focusHeader,
  });
  const error = columnRename.error;
  const setError = columnRename.setError;
  const pending = () => operating() || columnRename.pending();
  const columnName = () =>
    columnRename.pending() && !columnRename.target()
      ? columnRename.draft().trim()
      : props.column.name;
  const rename = () => {
    if (!canRename() || pending()) return;
    setMenuOpen(false);
    columnRename.begin({ id: props.column.id, name: props.column.name });
  };
  const save = (restoreFocus: boolean) => {
    if (canRename())
      fireAndForget(
        columnRename.save(
          restoreFocus,
          restoreFocus ? props.onEnter : undefined
        ),
        'database'
      );
  };
  props.registerRename?.(rename);
  async function changeType(change: DatabaseColumnTypeChange) {
    if (
      !canRename() ||
      props.column.protections?.includes('change_type') ||
      !props.onChangeType ||
      pending()
    )
      return;
    setMenuOpen(false);
    setError('');
    setOperating(true);
    const changed = await props.onChangeType(props.column.id, change);
    if (!mounted) return;
    setOperating(false);
    if (changed.isErr()) setError(columnSchemaMessage(changed.error));
  }
  async function convert(choice: DatabaseColumnConversionChoice) {
    if (!canRename() || !props.onConvert || pending()) return;
    setError('');
    setOperating(true);
    const converted = await props.onConvert(props.column.id, {
      to: choice.to,
      label: choice.label,
      columnName: props.column.name,
    });
    if (!mounted) return;
    setOperating(false);
    setConverting(undefined);
    if (converted.isErr()) setError(columnSchemaMessage(converted.error));
  }
  async function remove() {
    if (
      !canRename() ||
      props.column.protections?.includes('delete') ||
      !props.onDelete ||
      pending()
    )
      return;
    setError('');
    setOperating(true);
    const deleted = await props.onDelete(props.column.id);
    if (!mounted) return;
    setOperating(false);
    deleted.match(
      () => setDeleteOpen(false),
      (errors) => setError(columnSchemaMessage(errors))
    );
  }
  const editActions = (): ColumnMenuAction[] => {
    if (!canRename()) return [];
    const list: ColumnMenuAction[] = [
      {
        label: 'Rename column',
        icon: PencilIcon,
        group: 'edit',
        focuses: 'input[aria-label="Column name"]',
        run: rename,
      },
    ];
    if (props.onInsert) {
      list.push(
        {
          label: 'Insert left',
          icon: ColumnsPlusLeftIcon,
          group: 'edit',
          run: () => props.onInsert?.(props.column.id, 'left'),
        },
        {
          label: 'Insert right',
          icon: ColumnsPlusRightIcon,
          group: 'edit',
          run: () => props.onInsert?.(props.column.id, 'right'),
        }
      );
    }
    if (formulas && props.column.formula) {
      list.push({
        label: 'Edit formula',
        icon: FunctionIcon,
        group: 'edit',
        run: () => {
          requested = () => setFormulaEditing({ kind: 'edit' });
        },
      });
    }
    if (entityProperties() && props.column.entityProperty) {
      list.push({
        label: 'Edit property link',
        icon: ArrowBendDownRightIcon,
        group: 'edit',
        disabled: props.column.protections?.includes('change_type') ?? false,
        sheetPage: 'entity-property-edit' as const,
        run: () => {
          if (props.column.protections?.includes('change_type')) return;
          requested = () => setEntityPropertyEditing({ kind: 'edit' });
        },
      });
    }
    if (
      editing &&
      isOptionColumn(props.column) &&
      !props.column.entityProperty
    ) {
      list.push({
        label: 'Edit options',
        icon: ListBulletsIcon,
        group: 'edit',
        run: () => {
          requested = 'options';
        },
      });
    }
    return list;
  };
  const viewActions = (): ColumnMenuAction[] => {
    const list: ColumnMenuAction[] = [
      {
        label: 'Sort ascending',
        icon: ArrowUpIcon,
        group: 'view',
        run: () => props.onSort(props.column.id, 'asc'),
      },
      {
        label: 'Sort descending',
        icon: ArrowDownIcon,
        group: 'view',
        run: () => props.onSort(props.column.id, 'desc'),
      },
    ];
    if (props.sortDirection) {
      list.push({
        label: 'Remove sort',
        icon: XIcon,
        group: 'view',
        run: () => props.onSort(props.column.id, null),
      });
    }
    if (columnFilter?.enabled() && filterOperators(props.column).length) {
      list.push({
        label: 'Filter',
        icon: FunnelIcon,
        group: 'view',
        run: () => {
          requested = () => setFilterOpen(true);
        },
      });
    }
    if (props.onWrap && isWrappableColumn(props.column)) {
      list.push({
        label: props.wrap ? "Don't wrap text" : 'Wrap text',
        icon: TextAlignLeftIcon,
        group: 'view',
        run: () => props.onWrap?.(props.column.id, !props.wrap),
      });
    }
    if (props.onMove) {
      list.push(
        {
          label: 'Move left',
          icon: ArrowLeftIcon,
          group: 'view',
          disabled: !props.canMoveLeft,
          run: () => props.onMove?.(props.column.id, 'left'),
        },
        {
          label: 'Move right',
          icon: ArrowRightIcon,
          group: 'view',
          disabled: !props.canMoveRight,
          run: () => props.onMove?.(props.column.id, 'right'),
        }
      );
    }
    return list;
  };
  const actions = (): ColumnMenuAction[] => [
    ...editActions(),
    ...viewActions(),
    ...(canRename() && props.onDelete
      ? [
          {
            label: 'Delete column',
            icon: TrashIcon,
            group: 'delete',
            disabled: props.column.protections?.includes('delete') ?? false,
            run: () => {
              if (props.column.protections?.includes('delete')) return;
              setError('');
              columnUsage?.prepare();
              setDeleteOpen(true);
            },
          },
        ]
      : []),
  ];
  const canChangeType = () =>
    !!props.onChangeType &&
    canRename() &&
    !props.column.entityProperty &&
    (!props.column.formula || props.column.dataType === 'NUMBER');
  const typeMenu: ColumnTypeMenuProps = {
    get column() {
      return props.column;
    },
    get tables() {
      return props.relationTables;
    },
    loadCasts: (open) => props.columnCasts?.(props.column.id, open),
    onChange: (change) => fireAndForget(changeType(change), 'database'),
    get onFormula() {
      if (!formulas || props.column.formula) return undefined;

      return () => {
        const replace = formulaReplaces();
        requested = () => setFormulaEditing({ kind: 'create', replace });
        setMenuOpen(false);
      };
    },
    get onEntityProperty() {
      const editing = entityProperties();
      if (
        !editing ||
        !editing.canCreate() ||
        props.column.formula ||
        props.column.entityProperty
      )
        return undefined;

      return () => {
        const replace = entityPropertyReplaces();
        requested = () => setEntityPropertyEditing({ kind: 'create', replace });
        setMenuOpen(false);
      };
    },
    get hasEntityPropertySource() {
      return (
        entityPropertySourceColumns(
          props.tableColumns ?? entityProperties()?.columns() ?? []
        ).length > 0
      );
    },
    get onConvertToNewColumn() {
      if (!props.onConvert) return undefined;

      return (choice: DatabaseColumnConversionChoice) => {
        setMenuOpen(false);
        setError('');
        setConverting(choice);
      };
    },
  };
  const menuClosed = (event: Event) => {
    // A rename field or a confirmation the action opened keeps focus: the
    // closing menu would otherwise take it back to its button.
    if (columnRename.target() || deleteOpen() || converting())
      event.preventDefault();
    openRequestedOptions(event);
  };

  return (
    <>
      <ContextMenu>
        <ContextMenu.Trigger
          as="div"
          ref={(element: HTMLDivElement) => {
            header = element;
            props.headerRef?.(element);
          }}
          classList={{
            'opacity-40': props.dragging,
          }}
          role="columnheader"
          aria-label={filtered() ? `${columnName()}, filtered` : columnName()}
          aria-sort={match(props.sortDirection)
            .with('asc', () => 'ascending' as const)
            .with('desc', () => 'descending' as const)
            .with(undefined, () => 'none' as const)
            .exhaustive()}
          aria-keyshortcuts={canRename() ? 'F2 Shift+F10' : 'Shift+F10'}
          tabIndex={columnRename.target() ? -1 : 0}
          disabled={!!columnRename.target()}
          class={cn(
            'relative min-w-0 border-r outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ink/50 [&_button:focus-visible]:ring-2 [&_button:focus-visible]:ring-ink/50',
            props.compact ? 'border-ink/12' : 'border-edge-muted/50'
          )}
          onDblClick={(
            event: MouseEvent & { currentTarget: HTMLDivElement }
          ) => {
            if (
              event.target instanceof HTMLElement &&
              event.target.closest('button, input')
            )
              return;
            event.preventDefault();
            rename();
          }}
          onKeyDown={(
            event: KeyboardEvent & { currentTarget: HTMLDivElement }
          ) => {
            if (event.target !== event.currentTarget) return;
            if (event.key === 'F2' && canRename()) {
              event.preventDefault();
              event.stopPropagation();
              rename();
            } else if (event.key === 'Enter' || event.key === ' ') {
              event.preventDefault();
              setMenuOpen(true);
            } else if (
              event.key === 'ContextMenu' ||
              (event.shiftKey && event.key === 'F10')
            ) {
              event.preventDefault();
              event.stopPropagation();
              const bounds = event.currentTarget.getBoundingClientRect();
              event.currentTarget.dispatchEvent(
                new MouseEvent('contextmenu', {
                  bubbles: true,
                  cancelable: true,
                  clientX: bounds.left,
                  clientY: bounds.bottom,
                })
              );
            }
          }}
        >
          <Show
            when={columnRename.target()}
            fallback={
              <div
                class="flex items-center gap-2 px-3 text-xs font-medium text-ink-muted"
                classList={{
                  'min-h-10': !props.compact,
                  'h-full': props.compact,
                }}
                title={canRename() ? 'Double-click to rename' : undefined}
                {...props.dragHandle}
              >
                <PropertyIcon
                  relation={!!props.column.relation}
                  formula={!!props.column.formula}
                  percentage={!!props.column.percentage}
                  type={props.column.dataType}
                  entityType={props.column.specificEntityType}
                />
                <Show when={props.column.entityProperty}>
                  <Show
                    when={entityPropertyLink()}
                    fallback={
                      <span
                        class="inline-flex shrink-0 text-ink-muted/70"
                        aria-hidden="true"
                      >
                        <ArrowBendDownRightIcon class="size-3" />
                      </span>
                    }
                  >
                    {(link) => (
                      <Tooltip label={link()}>
                        <span
                          class="inline-flex shrink-0 text-ink-muted/70"
                          aria-label={link()}
                        >
                          <ArrowBendDownRightIcon class="size-3" />
                        </span>
                      </Tooltip>
                    )}
                  </Show>
                </Show>
                <span class="min-w-0 flex-1 truncate">{columnName()}</span>
                <Show when={entityPropertyWarning()}>
                  {(warning) => (
                    <Tooltip label={warning()}>
                      <span
                        class="inline-flex shrink-0 text-failure-ink"
                        aria-label={warning()}
                      >
                        <WarningCircleIcon class="size-3.5" />
                      </span>
                    </Tooltip>
                  )}
                </Show>
                <Show when={props.sortDirection}>
                  <Show
                    when={props.sortDirection === 'asc'}
                    fallback={
                      <ArrowDownIcon class="size-3 shrink-0 text-accent" />
                    }
                  >
                    <ArrowUpIcon class="size-3 shrink-0 text-accent" />
                  </Show>
                </Show>
                <Show when={filtered()}>
                  <span role="img" aria-label="Filtered" class="flex shrink-0">
                    <FunnelIcon class="size-3 text-accent" />
                  </span>
                </Show>
                <Show
                  when={HostMenu}
                  fallback={
                    <Dropdown open={menuOpen()} onOpenChange={setMenuOpen}>
                      <Dropdown.Trigger
                        variant="ghost"
                        size="icon-sm"
                        aria-label={`${columnName()} column menu`}
                      >
                        <CaretDownIcon class="size-3" />
                      </Dropdown.Trigger>
                      <Dropdown.Content
                        class="min-w-44"
                        onCloseAutoFocus={(event) => {
                          if (columnRename.target()) event.preventDefault();
                          openRequestedOptions(event);
                        }}
                      >
                        <Show
                          when={entityPropertyLink() || entityPropertyWarning()}
                        >
                          <div class="flex flex-col gap-1 border-b border-edge-muted px-2.5 py-2 text-xs">
                            <Show when={entityPropertyLink()}>
                              {(link) => (
                                <span class="flex items-center gap-1.5 text-ink-muted">
                                  <ArrowBendDownRightIcon class="size-3 shrink-0" />
                                  <span class="truncate">{link()}</span>
                                </span>
                              )}
                            </Show>
                            <Show when={entityPropertyWarning()}>
                              {(warning) => (
                                <span class="flex items-start gap-1.5 text-failure-ink">
                                  <WarningCircleIcon class="mt-0.5 size-3 shrink-0" />
                                  <span>{warning()}</span>
                                </span>
                              )}
                            </Show>
                          </div>
                        </Show>
                        <For each={['edit', 'view', 'delete']}>
                          {(group) => (
                            <Show
                              when={
                                actions().some(
                                  (action) => action.group === group
                                ) ||
                                (group === 'edit' && canChangeType())
                              }
                            >
                              <Dropdown.Group>
                                <Show
                                  when={
                                    group === 'delete' &&
                                    props.column.protections?.includes('delete')
                                  }
                                >
                                  <Dropdown.Item disabled>
                                    This column cannot be deleted
                                  </Dropdown.Item>
                                </Show>
                                <For
                                  each={actions().filter(
                                    (action) => action.group === group
                                  )}
                                >
                                  {(action) => (
                                    <Dropdown.Item
                                      disabled={
                                        pending() ||
                                        ('disabled' in action &&
                                          action.disabled)
                                      }
                                      onSelect={action.run}
                                      class={
                                        group === 'delete'
                                          ? 'text-failure-ink data-highlighted:text-failure-ink'
                                          : undefined
                                      }
                                    >
                                      <action.icon class="size-3.5" />
                                      {action.label}
                                    </Dropdown.Item>
                                  )}
                                </For>
                                <Show
                                  when={group === 'edit' && canChangeType()}
                                >
                                  <ColumnTypeMenu {...typeMenu} />
                                </Show>
                              </Dropdown.Group>
                            </Show>
                          )}
                        </For>
                      </Dropdown.Content>
                    </Dropdown>
                  }
                >
                  {(Menu) => (
                    <>
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        aria-label={`${columnName()} column menu`}
                        aria-haspopup="dialog"
                        aria-expanded={menuOpen()}
                        onClick={() => setMenuOpen(true)}
                      >
                        <CaretDownIcon class="size-3" />
                      </Button>
                      <Dynamic
                        component={Menu()}
                        column={props.column}
                        open={menuOpen()}
                        onOpenChange={setMenuOpen}
                        actions={actions()}
                        pending={pending()}
                        types={canChangeType() ? typeMenu : undefined}
                        subtitle={entityPropertyLink()}
                        warning={entityPropertyWarning()}
                        renderEntityPropertyEditor={(() => {
                          const editing = entityProperties();
                          return editing
                            ? (
                                mode: 'create' | 'edit',
                                onBack: () => void,
                                onClose: () => void
                              ) => (
                                <EntityPropertyColumnEditor
                                  mode={mode}
                                  replace={entityPropertyReplaces()}
                                  column={props.column}
                                  editing={editing}
                                  sheet
                                  onBack={onBack}
                                  onClose={onClose}
                                />
                              )
                            : undefined;
                        })()}
                        onClosed={menuClosed}
                      />
                    </>
                  )}
                </Show>
              </div>
            }
          >
            <div
              class="flex items-center gap-2 px-3 text-xs text-ink-muted"
              classList={{
                'min-h-10': !props.compact,
                'h-full': props.compact,
              }}
              aria-busy={pending()}
            >
              <PropertyIcon
                relation={!!props.column.relation}
                formula={!!props.column.formula}
                percentage={!!props.column.percentage}
                type={props.column.dataType}
                entityType={props.column.specificEntityType}
              />
              <input
                ref={input}
                aria-label="Column name"
                aria-invalid={!!error()}
                aria-describedby={error() ? errorId : undefined}
                maxlength={200}
                value={columnRename.draft()}
                readOnly={pending()}
                class="-mx-1.5 h-7 min-w-0 flex-1 rounded-md border border-ink/40 bg-input px-1.5 text-xs font-medium text-ink outline-none aria-invalid:border-failure-ink"
                onInput={(event) =>
                  columnRename.setDraft(event.currentTarget.value)
                }
                onBlur={() => save(false)}
                onKeyDown={(event) => {
                  event.stopPropagation();
                  if (event.isComposing || event.keyCode === 229) return;
                  if (event.key === 'Enter') {
                    event.preventDefault();
                    save(true);
                  } else if (event.key === 'Escape') {
                    event.preventDefault();
                    columnRename.cancel(true);
                  }
                }}
              />
            </div>
          </Show>
          {props.resizeHandle}
          <Show when={error() && !deleteOpen()}>
            <p
              id={errorId}
              role="alert"
              class="absolute top-full left-0 z-2 w-64 max-w-[calc(100vw-2rem)] rounded-md border border-failure-ink/20 bg-panel p-2 text-xs font-normal text-failure-ink shadow-md"
            >
              {error()}
            </p>
          </Show>
        </ContextMenu.Trigger>
        <ContextMenu.Portal>
          <ContextMenuContent
            class="min-w-44"
            onCloseAutoFocus={(event) => {
              if (columnRename.target()) event.preventDefault();
              openRequestedOptions(event);
            }}
          >
            <For each={actions()}>
              {(action, index) => (
                <>
                  <Show
                    when={
                      index() > 0 &&
                      action.group !== actions()[index() - 1].group
                    }
                  >
                    <MenuSeparator />
                  </Show>
                  <MenuItem
                    text={action.label}
                    icon={<action.icon class="size-3.5" />}
                    disabled={'disabled' in action && action.disabled}
                    onClick={action.run}
                    closeOnSelect
                  />
                </>
              )}
            </For>
          </ContextMenuContent>
        </ContextMenu.Portal>
      </ContextMenu>
      <Show when={columnFilter}>
        {(filtering) => (
          <Popover
            open={filterOpen()}
            onOpenChange={setFilterOpen}
            anchorRef={() => header}
            placement="bottom-start"
            gutter={4}
          >
            <Popover.Portal>
              <Popover.Content
                aria-label={`Filter ${columnName()}`}
                // Opened as the column menu closes, so focus is still settling.
                onFocusOutside={(event) => event.preventDefault()}
                onCloseAutoFocus={(event) => {
                  event.preventDefault();
                  restoreFocus();
                }}
                class="menu-surface z-action-menu flex flex-col p-3 outline-none"
              >
                <ColumnFilterPanel
                  column={props.column}
                  columns={filtering().columns()}
                  filter={filtering().filter()}
                  onChange={filtering().change}
                />
              </Popover.Content>
            </Popover.Portal>
          </Popover>
        )}
      </Show>
      <Show when={editing}>
        {(optionEditing) => (
          <Popover
            open={optionsOpen()}
            onOpenChange={setOptionsOpen}
            anchorRef={() => header}
            placement="bottom-start"
            gutter={4}
          >
            <Popover.Portal>
              <Popover.Content
                aria-label={`${props.column.name} options`}
                // Opened as the column menu closes, so focus is still settling.
                onFocusOutside={(event) => event.preventDefault()}
                onCloseAutoFocus={(event) => {
                  event.preventDefault();
                  restoreFocus();
                }}
                class="menu-surface z-action-menu flex w-60 flex-col gap-1 p-2 text-xs outline-none"
              >
                <Popover.Title class="px-1 pb-1 font-medium">
                  Options
                </Popover.Title>
                <Key each={props.column.options} by="id">
                  {(option) => (
                    <div class="flex h-7 items-center gap-1.5 rounded px-1 hover:bg-hover">
                      <span class="min-w-0 flex-1">
                        <OptionPill
                          label={option().label}
                          color={option().color}
                          tag={props.column.dataType === 'TAG'}
                        />
                      </span>
                      <OptionEditor
                        column={props.column}
                        option={option()}
                        editing={optionEditing()}
                      />
                    </div>
                  )}
                </Key>
                <Show when={!props.column.options.length}>
                  <p class="px-1 text-ink-placeholder">No options yet</p>
                </Show>
                <Show when={props.column.sharedOutsideDatabase}>
                  <p class="px-1 pt-1 text-ink-muted">
                    Changes everywhere this property is used.
                  </p>
                </Show>
              </Popover.Content>
            </Popover.Portal>
          </Popover>
        )}
      </Show>
      <Show when={formulas}>
        {(editing) => (
          <Popover
            open={!!formulaEditing()}
            onOpenChange={(open) => {
              if (!open) setFormulaEditing(undefined);
            }}
            anchorRef={() => header}
            placement="bottom-start"
            gutter={4}
          >
            <Popover.Portal>
              <Popover.Content
                aria-label={
                  props.column.formula
                    ? `${props.column.name} formula`
                    : 'New formula column'
                }
                onFocusOutside={(event) => event.preventDefault()}
                onCloseAutoFocus={(event) => {
                  event.preventDefault();
                  restoreFocus();
                }}
                class="menu-surface z-action-menu outline-none"
              >
                <Show when={formulaEditing()}>
                  {(mode) => (
                    <FormulaEditor
                      tableId={editing().tableId}
                      columns={editing().columns()}
                      {...match(mode())
                        .with({ kind: 'edit' }, () => ({
                          own: props.column.id,
                          formula: props.column.formula,
                        }))
                        .with({ kind: 'create' }, ({ replace }) => ({
                          name: replace
                            ? props.column.name
                            : defaultFormulaColumnName(
                                editing()
                                  .columns()
                                  .map((column) => column.name)
                              ),
                        }))
                        .exhaustive()}
                      onCancel={() => setFormulaEditing(undefined)}
                      onSave={({ name, formula }) => {
                        const saved = match(mode())
                          .with({ kind: 'edit' }, () =>
                            editing().setFormula(props.column.id, formula)
                          )
                          .with({ kind: 'create' }, ({ replace }) =>
                            editing()
                              .createFormulaColumn({
                                name,
                                formula,
                                beside: props.column.id,
                                replace,
                              })
                              .map(() => undefined)
                          )
                          .exhaustive();
                        return saved.map(() => {
                          setFormulaEditing(undefined);
                        });
                      }}
                    />
                  )}
                </Show>
              </Popover.Content>
            </Popover.Portal>
          </Popover>
        )}
      </Show>
      <Show when={entityProperties()}>
        {(editing) => (
          <EntityPropertyColumnPopover
            mode={entityPropertyEditing()}
            column={props.column}
            editing={editing()}
            anchorRef={() => header}
            onClose={() => setEntityPropertyEditing(undefined)}
            onRestoreFocus={restoreFocus}
          />
        )}
      </Show>
      <ConfirmDialog
        open={!!converting()}
        onOpenChange={(open) => {
          if (!open) setConverting(undefined);
        }}
        pending={pending()}
        title={`Convert “${props.column.name}” into a new column?`}
        confirmLabel="Convert into a new column"
        onConfirm={() => {
          const choice = converting();
          if (choice) fireAndForget(convert(choice), 'database');
        }}
        body={
          <>
            <p>
              {misfits(converting()?.cast.failures ?? 0)} {converting()?.label}.
              A new {converting()?.label} column will be added next to this one
              with the values that convert; “{props.column.name}” stays as it
              is.
            </p>
            <ul class="mt-2 list-disc pl-5">
              <For each={converting()?.cast.examples}>
                {(example) => <li>{example}</li>}
              </For>
            </ul>
          </>
        }
      />
      <DeleteDialog
        open={deleteOpen()}
        onOpenChange={setDeleteOpen}
        title="Delete column?"
        deleteLabel="Delete column"
        pending={pending()}
        onDelete={() => fireAndForget(remove(), 'database')}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          restoreFocus();
        }}
        body={
          <>
            <p>
              “{props.column.name}” and its values in this table will be
              deleted.
            </p>
            <Show
              when={
                columnUsage &&
                columnDeleteNote(columnUsage.usage(props.column.id))
              }
            >
              {(note) => <p class="mt-2">{note()}</p>}
            </Show>
            <Show when={error()}>
              <p role="alert" class="mt-2 text-failure-ink">
                {error()}
              </p>
            </Show>
          </>
        }
      />
    </>
  );
}

function misfits(failures: number): string {
  return failures === 1
    ? "1 value doesn't fit"
    : `${failures} values don't fit`;
}
