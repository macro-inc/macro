import { Show } from 'solid-js';
import { TaskDependencyCounts } from '../component/TaskDependencyCounts';
import type {
  TaskDependencyCountValues,
  TaskDependencyDisplayProperty,
} from '../core/task-dependencies';

/** Hosts supply batched facts; optional row metadata never starts per-row reads. */
export function TaskDependencyCountsView(props: {
  counts?: TaskDependencyCountValues;
  properties?: readonly TaskDependencyDisplayProperty[];
}) {
  return (
    <Show when={!!props.properties?.length && props.counts}>
      {(counts) => (
        <TaskDependencyCounts
          properties={props.properties ?? []}
          blockedBy={counts().blockedBy}
          blocking={counts().blocking}
        />
      )}
    </Show>
  );
}
