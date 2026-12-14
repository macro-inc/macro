import { PropertyDataTypeIcon } from '@app/features/property/utils/PropertyDataTypeIcon';
import TaskIcon from '@icon/system/regular/list-checks.svg';
import type { Component } from 'solid-js';
import { isTaskListColumn, type TaskColumn } from '../../core/task-columns';
import { TASK_COLUMN_RENDERERS } from './task-column-cells';

/**
 * The icon of a column in a menu: the one the column's own header uses for a
 * built-in, and the property's data type icon for a property column.
 */
export function taskColumnIcon(
  column: TaskColumn
): Component<{ class?: string }> {
  if (column.kind === 'property') {
    const { definition } = column;
    return (props) => (
      <PropertyDataTypeIcon property={definition} class={props.class} />
    );
  }
  const header = isTaskListColumn(column)
    ? TASK_COLUMN_RENDERERS[column.id].header
    : undefined;
  const Icon =
    (header && 'people' in header
      ? header.people.name.narrowIcon
      : header?.narrowIcon) ?? TaskIcon;
  return (props) => <Icon class={props.class} />;
}
