import {
  entityMatchesListView,
  entityMatchesTagFilter,
  type ListView,
} from '@app/constants/list-views';
import type { SoupEntity } from '@app/features/next-soup/create-soup-state';
import type { FilterContext } from '@app/features/next-soup/filters/configs/';
import { emailEntityMatchesImportance } from '@app/features/next-soup/filters/email-signal';
import type { TagFilterMode } from '@app/features/next-soup/filters/filter-store/types';
import { type EntityData, unreadFilterFn } from '@entity';
import type { SoupEntityFilter } from '@queries/soup/items';
import { taskStatusMatchesQuery } from '../filters/filter-store/task-status-query';
import { withDocumentTabEntityScope } from './document-tab-scope';

// The functions built here land in cached query `meta`, which TanStack keeps
// for gcTime after the soup view unmounts. They are created at module scope
// over plain snapshots so the cache never retains the view provider's scope
// (see "Query callback lifetimes" in apps/web/AGENTS.md).

export type ReadFilter = 'all' | 'unread' | 'read';

/**
 * A row the status filter admitted stays admitted for the rest of the visit
 * (`admittedIds`). The inbox opens rows in a preview pane, and previewing
 * marks the row read, so without this the row the user just clicked would
 * drop out from under the preview they are still reading.
 */
export function entityMatchesReadFilter(
  entity: EntityData,
  filter: ReadFilter,
  isHomeView: boolean,
  admittedIds: ReadonlySet<string>
): boolean {
  if (filter === 'all' || !isHomeView) return true;
  const isUnread = unreadFilterFn(entity);
  return (
    (filter === 'unread' ? isUnread : !isUnread) || admittedIds.has(entity.id)
  );
}

/** A scoped view's membership gate (a project block scopes to its project). */
export type SoupViewMembership = SoupEntityFilter;

export type SoupViewFilterSnapshot = {
  view: ListView | undefined;
  /** Documents tab when the view is Documents; scopes cache membership. */
  tab: string | undefined;
  userId: string | undefined;
  tagOptionIds: readonly string[];
  tagFilterMode: TagFilterMode;
  /** Caller-supplied membership gate (a project block scopes to its project). */
  membership: SoupViewMembership | undefined;
  /** The soup state's predicate store test; reads the live predicate ids. */
  testPredicates: (entity: SoupEntity, ctx: FilterContext) => boolean;
  filterContext: FilterContext;
  readFilter: ReadFilter;
  /** Live view of the ids the status filter has admitted this visit. */
  admittedIds: { readonly current: ReadonlySet<string> };
};

/**
 * Cache membership for one soup view query: does a mapped row belong in it?
 * Feed inserts and group readers test the entity a projection already mapped,
 * so a row is never mapped again to test it. Callers pass only displayable
 * rows.
 */
export function createSoupViewEntityFilter(
  snapshot: SoupViewFilterSnapshot
): SoupEntityFilter {
  const matches = (entity: EntityData): boolean =>
    entityMatchesListView(entity, snapshot.view) &&
    entityMatchesTagFilter(
      entity,
      snapshot.tagOptionIds,
      snapshot.tagFilterMode
    ) &&
    (!snapshot.membership || snapshot.membership(entity)) &&
    taskStatusMatchesQuery(
      entity,
      snapshot.filterContext.taskStatusQuery,
      snapshot.filterContext.taskStatusCategories
    ) !== false &&
    snapshot.testPredicates(entity as SoupEntity, snapshot.filterContext) &&
    entityMatchesReadFilter(
      entity,
      snapshot.readFilter,
      snapshot.view === 'home',
      snapshot.admittedIds.current
    );
  return withDocumentTabEntityScope(snapshot.tab, snapshot.userId, matches);
}

/** Websocket-insert gate for importance tabs; see `emailEntityMatchesImportance`. */
export function emailImportanceInsertFilter(
  emailImportance: boolean | undefined
): SoupEntityFilter {
  return (entity) => emailEntityMatchesImportance(entity, emailImportance);
}
