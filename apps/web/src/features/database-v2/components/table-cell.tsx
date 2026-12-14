import { InlineCheckbox, TruncatedCellText } from '@ui';
import { cn } from '@ui/utils/classname';
import { createMemo, For, type JSX, Match, Show, Switch } from 'solid-js';
import type { DatabaseRecordsBindings } from '../../database/context/records-bindings';
import {
  type DatabaseCellValue,
  type DatabaseViewColumn,
  databaseCellValues,
  isOptionColumn,
} from '../../database/core/database-view';
import { formatCellValue } from '../../database/core/table';
import { SelectPill } from '../../database-shared/select-pill';

type CellBindings = Pick<
  DatabaseRecordsBindings,
  | 'renderTextValue'
  | 'renderLinkValue'
  | 'renderMentionValue'
  | 'renderRelationCell'
>;

export type TableCellProps = CellBindings & {
  column: DatabaseViewColumn;
  value: DatabaseCellValue;
  /** The row's other cells: a money cell reads its currency from one. */
  rowCells: Record<string, DatabaseCellValue>;
  /** Text shows on as many lines as it needs. */
  wrap: boolean;
  /** The row's name: its text is medium weight. */
  title: boolean;
};

type CellKind = 'relation' | 'boolean' | 'option' | 'entities' | 'value';

/** How a column's cells draw. A relation the host can't draw shows its record names as text. */
function cellKind(column: DatabaseViewColumn): CellKind {
  if (column.relation) return 'relation';
  if (isOptionColumn(column)) return 'option';
  if (column.dataType === 'BOOLEAN' && !column.isMultiSelect) return 'boolean';
  if (column.dataType === 'ENTITY') return 'entities';
  return 'value';
}

/** Numbers and dates line up on the right, as figures read best. */
function alignsRight(column: DatabaseViewColumn) {
  return ['NUMBER', 'DATE', 'DATE_RANGE'].includes(column.dataType);
}

/** One cell's value, for reading only: every column type draws here. */
export function TableCell(props: TableCellProps) {
  const value = createMemo(() => props.value);
  const kind = () => cellKind(props.column);
  const relationCell = createMemo(() => {
    const relation = props.column.relation;
    const render = props.renderRelationCell;
    return relation && render
      ? { render, column: { ...props.column, relation } }
      : undefined;
  });
  return (
    <Switch fallback={<ValueCell {...props} />}>
      <Match when={relationCell()}>
        {(cell) =>
          cell().render({
            get column() {
              return cell().column;
            },
            get value() {
              return value();
            },
            canEdit: false,
            onWrite: async () => false,
          })
        }
      </Match>
      <Match when={kind() === 'boolean'}>
        <span class="flex items-center px-3">
          <InlineCheckbox checked={Boolean(value())} size="md" />
        </span>
      </Match>
      <Match when={kind() === 'option'}>
        <CellFrame wrap>
          <span class="flex min-w-0 flex-wrap gap-1">
            <For
              each={databaseCellValues(value(), props.column)
                .filter((label) => label !== null)
                .map(String)}
              fallback={<EmptyValue />}
            >
              {(label) => <SelectPill label={label} column={props.column} />}
            </For>
          </span>
        </CellFrame>
      </Match>
      <Match
        when={
          kind() === 'entities' &&
          props.renderMentionValue &&
          props.column.specificEntityType
        }
      >
        {(entityType) => (
          <CellFrame wrap>
            <span class="flex min-w-0 flex-wrap gap-x-2 gap-y-1">
              <For
                each={databaseCellValues(value(), props.column)
                  .filter((id) => typeof id === 'string' && id.trim() !== '')
                  .map(String)}
                fallback={<EmptyValue />}
              >
                {(id) => <>{props.renderMentionValue?.(id, entityType())}</>}
              </For>
            </span>
          </CellFrame>
        )}
      </Match>
    </Switch>
  );
}

/** Text, numbers, dates, links and formulas: the formatted value, or a host's rendering of it. */
function ValueCell(props: TableCellProps) {
  const text = () => formatCellValue(props.column, props.value, props.rowCells);
  const rendered = (): JSX.Element | undefined => {
    const value = props.value;
    if (typeof value !== 'string' || value === '') return undefined;
    if (props.column.dataType === 'STRING' && props.renderTextValue)
      return props.renderTextValue(value);
    if (props.column.dataType === 'LINK' && props.renderLinkValue)
      return props.renderLinkValue(value);
    return undefined;
  };
  return (
    <CellFrame
      wrap={props.wrap}
      class={cn(
        alignsRight(props.column) && 'justify-end tabular-nums',
        props.title && 'font-medium',
        !props.column.writable && 'text-ink-muted'
      )}
    >
      <Show when={text()} fallback={<EmptyValue />}>
        <Show
          when={rendered()}
          fallback={
            <Show
              when={props.wrap}
              fallback={<TruncatedCellText text={text()} />}
            >
              <span class="min-w-0 wrap-break-word">{text()}</span>
            </Show>
          }
        >
          {(shown) => (
            <span
              class={cn('min-w-0', props.wrap ? 'wrap-break-word' : 'truncate')}
            >
              {shown()}
            </span>
          )}
        </Show>
      </Show>
    </CellFrame>
  );
}

function CellFrame(props: {
  wrap: boolean;
  class?: string;
  children: JSX.Element;
}) {
  return (
    <span
      class={cn(
        'flex min-h-9 w-full min-w-0 items-center px-2.5 py-1.5 text-[13px] leading-5',
        !props.wrap && 'whitespace-nowrap',
        props.class
      )}
    >
      {props.children}
    </span>
  );
}

function EmptyValue() {
  return <span class="text-ink-muted opacity-40">—</span>;
}
