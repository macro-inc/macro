import type { EntryPersistenceHandle } from '@components/app/split-layout/entry-persistence';
import { type Accessor, onCleanup } from 'solid-js';
import { z } from 'zod';
import { MAX_PROJECT_TAG_FILTERS } from './core/project';
import { projectTagFilterSchema } from './core/project-saved-view';
import type { ProjectCollectionSnapshot } from './primitives/project-collection';

const ENTRY_KEY = 'initiatives.collection';
const snapshotSchema = z.object({
  layout: z.enum(['list', 'gantt']).default('list'),
  search: z.string(),
  status: z.string(),
  priority: z.string(),
  dueBefore: z.string(),
  dueAfter: z.string(),
  mine: z.boolean(),
  tags: z
    .array(projectTagFilterSchema)
    .max(MAX_PROJECT_TAG_FILTERS)
    .default([]),
  sort: z.enum(['updated', 'created']),
  groupBy: z.enum(['none', 'status', 'priority', 'assignee', 'tag']),
  scrollOffset: z.number().finite().nonnegative(),
  collapsedGroupIds: z.array(z.string()),
  focusKey: z.string().optional(),
});

/** Shares the split entry lifecycle used by the Tasks list. */
export function createProjectCollectionPersistence(
  handle: EntryPersistenceHandle
) {
  const stored = snapshotSchema.safeParse(
    handle.currentEntryState()?.[ENTRY_KEY]
  );
  return {
    initialState: stored.success ? stored.data : undefined,
    captureState(read: Accessor<ProjectCollectionSnapshot>) {
      onCleanup(handle.registerEntryStateCaptor(ENTRY_KEY, read));
    },
  };
}
