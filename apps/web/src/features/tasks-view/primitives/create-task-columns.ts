import {
  type ColumnLayout,
  type ColumnWidths,
  explicitColumnLayout,
  type ResolvedColumn,
  resolveColumnLayout,
  withColumnHidden,
  withColumnMoved,
  withColumnShown,
  withColumnWidth,
  withColumnWidths,
} from '@app/components/list/columns/column-layout';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableTaskColumns } from '@app/lib/core/constant/featureFlags';
import { useAllProperties } from '@property/editor/hooks/useAllProperties';
import type { PropertyDefinitionDomain } from '@property/types';
import deepEqual from 'fast-deep-equal';
import {
  type Accessor,
  batch,
  createMemo,
  createSignal,
  untrack,
} from 'solid-js';
import {
  defaultTaskColumnIds,
  isTaskPropertyColumnId,
  type PersonCellVariant,
  personCellVariant,
  TASK_BUILTIN_COLUMNS,
  TASK_TITLE_COLUMN,
  type TaskBuiltinColumn,
  type TaskColumn,
  type TaskColumnHostHides,
  taskBuiltinColumns,
  taskPropertyColumns,
  taskTitleWidth,
  withTaskTitleWidth,
} from '../core/task-columns';
import type { TasksViewState } from '../types';

/** The columns of one task list: which a person can show, and which are shown. */
export type TaskColumns = {
  /** The flag is on, in any layout: the task header shows the Display menu. */
  flag: Accessor<boolean>;
  /** The flag is on and the layout is list or tree. Every edit needs it. */
  enabled: Accessor<boolean>;
  /** The flag is on and a layout is set. An unmodified list looks as it always has. */
  modified: Accessor<boolean>;
  /** Every column a person can show: built-in, then custom by name. */
  available: Accessor<TaskColumn[]>;
  /** The columns to draw, left to right. A previewed width wins over the stored one. */
  shown: Accessor<ResolvedColumn<TaskColumn>[]>;
  /**
   * The title's width, previewed or stored, or `undefined` while it fills the
   * room the columns leave.
   */
  titleWidth: Accessor<number | undefined>;
  toggle: (id: string) => void;
  /**
   * Stores the width and ends that column's preview. `drawn` is as for
   * `previewWidth`. `TASK_TITLE_COLUMN`'s id sizes the title.
   */
  setWidth: (id: string, width: number, drawn?: ColumnWidths) => void;
  /**
   * Draws a width during a drag without storing it; `undefined` ends it.
   *
   * `drawn` is each column's width on screen. The first resize makes an
   * unmodified list a table: its other columns take these widths, so none
   * moves. A modified list ignores them.
   */
  previewWidth: (
    id: string,
    width: number | undefined,
    drawn?: ColumnWidths
  ) => void;
  move: (id: string, targetId: string, edge: 'before' | 'after') => void;
  /**
   * How the column of people `id` draws them, at its width on screen. It
   * changes only as a width crosses the column's breakpoint, so a resize
   * restyles the rows only then. `'avatar'` for a column of no people.
   */
  personVariant: (id: string) => PersonCellVariant;
  /** The title fills the room the columns leave again. */
  resetTitleWidth: () => void;
  /** Removes the layout, so the list is unmodified again. */
  reset: () => void;
};

/** An edit of the layout written out in full; returns it unchanged for a no-op. */
type LayoutEdit = (
  layout: ColumnLayout,
  available: readonly TaskColumn[],
  defaultIds: readonly string[]
) => ColumnLayout;

function useTaskColumnsFlag(): Accessor<boolean> {
  const flag = useFeatureFlag(enableTaskColumns);
  return () => flag().enabled;
}

/**
 * The column controller of a task list. Call it in a component body: the
 * default flag and definitions are hooks.
 *
 * It reads the task property definitions only once the flag is on and either
 * the layout names a `property:` column or a caller has read `available()`.
 */
export function createTaskColumns(options: {
  layout: Accessor<TasksViewState['layout']>;
  columns: Accessor<ColumnLayout | undefined>;
  setColumns: (columns: ColumnLayout | undefined) => void;
  /** The host's props, read as they change. */
  host: TaskColumnHostHides;
  flag?: Accessor<boolean>;
  builtins?: readonly TaskBuiltinColumn[];
  useDefinitions?: (
    enabled: Accessor<boolean>
  ) => Accessor<PropertyDefinitionDomain[]>;
}): TaskColumns {
  const builtins: readonly TaskBuiltinColumn[] =
    options.builtins ?? TASK_BUILTIN_COLUMNS;
  const defaultIds = defaultTaskColumnIds(builtins);
  const useDefinitions =
    options.useDefinitions ??
    ((enabled) => useAllProperties(enabled, () => 'TASK'));

  const flag = options.flag ?? useTaskColumnsFlag();

  // A plain copy, so the model never holds a store proxy. No layout while
  // the flag is off: the list then looks as it always has.
  const layout = createMemo(() => {
    if (!flag()) return undefined;
    return options.columns()?.map((entry) => ({ ...entry }));
  });
  const enabled = () => {
    const shownLayout = options.layout();
    return flag() && (shownLayout === 'list' || shownLayout === 'tree');
  };
  const modified = () => layout() !== undefined;

  const [listRequested, setListRequested] = createSignal(false);
  const namesProperty = createMemo(
    () => layout()?.some((entry) => isTaskPropertyColumnId(entry.id)) ?? false
  );
  const definitions = useDefinitions(
    () => flag() && (listRequested() || namesProperty())
  );

  const offered = createMemo(() => [
    ...taskBuiltinColumns(builtins, options.host),
    ...taskPropertyColumns(definitions()),
  ]);
  const available = () => {
    // The first read is the request for the custom columns.
    if (!untrack(listRequested)) setListRequested(true);
    return offered();
  };

  // The layout after a resize of column `id`, or of the title, to `width`.
  // On an unmodified list every other column takes its width on screen
  // (`drawn`), so the resized one alone changes.
  const resized = (
    current: ColumnLayout | undefined,
    id: string,
    width: number,
    drawn: ColumnWidths | undefined
  ) => {
    const start = explicitColumnLayout(current, offered(), defaultIds);
    const next =
      id === TASK_TITLE_COLUMN.id
        ? withTaskTitleWidth(start, width)
        : withColumnWidth(start, offered(), defaultIds, id, width);
    // The same layout back: `id` is not a shown column, so nothing is resized.
    if (next === start || modified() || !drawn) return next;

    const widths = { ...drawn, [id]: width };
    return withColumnWidths(next, offered(), defaultIds, widths);
  };

  const [preview, setPreview] = createSignal<{
    id: string;
    width: number;
    drawn?: ColumnWidths;
  }>();
  // The layout to draw: the stored one, or the one a drag previews.
  const drawnLayout = createMemo(() => {
    const previewed = preview();
    return previewed && enabled()
      ? resized(layout(), previewed.id, previewed.width, previewed.drawn)
      : layout();
  });
  const shown = createMemo(() =>
    resolveColumnLayout(drawnLayout(), offered(), defaultIds)
  );
  const titleWidth = createMemo(() => taskTitleWidth(drawnLayout()));

  // A list draws each column at its layout width once a person chose the
  // columns or drags a width; before that, CSS sizes them.
  const personVariants = createMemo(
    () => {
      const columns = shown();
      const sized = modified() || columns.some((column) => column.sized);
      const variants: Record<string, PersonCellVariant> = {};
      for (const builtin of builtins) {
        if (!builtin.people) continue;
        const width = sized
          ? columns.find((column) => column.spec.id === builtin.id)?.width
          : undefined;
        variants[builtin.id] = personCellVariant(builtin.people, width);
      }
      return variants;
    },
    {},
    { equals: deepEqual }
  );
  const personVariant = (id: string) => personVariants()[id] ?? 'avatar';

  // The first edit sets the layout. An edit that changes nothing sets none,
  // so it never makes a list modified.
  const edit = (change: LayoutEdit) => {
    if (!enabled()) return;

    // The first edit writes out every default column, also one this host
    // hides: the task lists of one person share a layout, and others show it.
    const current = explicitColumnLayout(layout(), builtins, defaultIds);
    const next = change(current, offered(), defaultIds);
    if (!deepEqual(next, current)) options.setColumns(next);
  };

  const toggle = (id: string) =>
    edit((current, columns, ids) => {
      // A column this host does not offer is not its to show or hide.
      if (!columns.some((column) => column.id === id)) return current;

      const isShown = current.some((entry) => entry.id === id);
      const change = isShown ? withColumnHidden : withColumnShown;
      return change(current, columns, ids, id);
    });

  const setWidth = (id: string, width: number, drawn?: ColumnWidths) =>
    batch(() => {
      if (preview()?.id === id) setPreview(undefined);
      edit((current) => resized(current, id, width, drawn));
    });

  const previewWidth = (
    id: string,
    width: number | undefined,
    drawn?: ColumnWidths
  ) => {
    if (width === undefined) {
      if (preview()?.id === id) setPreview(undefined);
      return;
    }
    if (enabled()) setPreview({ id, width, drawn });
  };

  const move = (id: string, targetId: string, edge: 'before' | 'after') =>
    edit((current, columns, ids) =>
      withColumnMoved(current, columns, ids, id, targetId, edge)
    );

  const resetTitleWidth = () =>
    batch(() => {
      if (preview()?.id === TASK_TITLE_COLUMN.id) setPreview(undefined);
      edit((current) => withTaskTitleWidth(current, undefined));
    });

  const reset = () =>
    batch(() => {
      setPreview(undefined);
      if (modified()) options.setColumns(undefined);
    });

  return {
    flag,
    enabled,
    modified,
    available,
    shown,
    titleWidth,
    toggle,
    setWidth,
    previewWidth,
    move,
    personVariant,
    resetTitleWidth,
    reset,
  };
}
