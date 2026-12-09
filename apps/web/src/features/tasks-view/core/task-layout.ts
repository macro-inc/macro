import type { TasksViewState } from '../types';

type TaskLayout = TasksViewState['layout'];

/**
 * The layout a view draws for the stored one. A touch device, or a layout
 * whose flag is off or still loading, draws the list; the stored layout
 * stays in state, the URL and saved views.
 */
export function displayedTaskLayout(
  stored: TaskLayout,
  available: { touch: boolean; gantt: boolean; tree: boolean }
): TaskLayout {
  if (available.touch) return 'list';
  if (stored === 'gantt' && !available.gantt) return 'list';
  if (stored === 'tree' && !available.tree) return 'list';
  return stored;
}
