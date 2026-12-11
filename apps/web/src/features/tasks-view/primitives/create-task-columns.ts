import {
  type ColumnLayout,
  explicitColumnLayout,
  type ResolvedColumn,
  resolveColumnLayout,
  withColumnHidden,
  withColumnMoved,
  withColumnShown,
  withColumnWidth,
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
  TASK_BUILTIN_COLUMNS,
  type TaskBuiltinColumn,
  type TaskColumn,
  type TaskColumnHostHides,
  taskBuiltinColumns,
  taskPropertyColumns,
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
  toggle: (id: string) => void;
  /** Stores the width and ends that column's preview. */
  setWidth: (id: string, width: number) => void;
  /** Draws a width during a drag without storing it; `undefined` ends it. */
  previewWidth: (id: string, width: number | undefined) => void;
  move: (id: string, targetId: string, edge: 'before' | 'after') => void;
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
  const builtins = options.builtins ?? TASK_BUILTIN_COLUMNS;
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

  const [preview, setPreview] = createSignal<{ id: string; width: number }>();
  const shown = createMemo(() => {
    const previewed = preview();
    const drawn =
      previewed && enabled()
        ? withColumnWidth(
            layout(),
            offered(),
            defaultIds,
            previewed.id,
            previewed.width
          )
        : layout();
    return resolveColumnLayout(drawn, offered(), defaultIds);
  });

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

  const setWidth = (id: string, width: number) =>
    batch(() => {
      if (preview()?.id === id) setPreview(undefined);
      edit((current, columns, ids) =>
        withColumnWidth(current, columns, ids, id, width)
      );
    });

  const previewWidth = (id: string, width: number | undefined) => {
    if (width === undefined) {
      if (preview()?.id === id) setPreview(undefined);
      return;
    }
    if (enabled()) setPreview({ id, width });
  };

  const move = (id: string, targetId: string, edge: 'before' | 'after') =>
    edit((current, columns, ids) =>
      withColumnMoved(current, columns, ids, id, targetId, edge)
    );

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
    toggle,
    setWidth,
    previewWidth,
    move,
    reset,
  };
}
