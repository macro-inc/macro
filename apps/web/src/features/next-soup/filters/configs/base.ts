import type { EntityData } from '@entity';
import type { NotificationSource } from '@notifications';
import type { TaskStatusCategories } from '@property/utils/task-status';
import type { PropertyFilter, Query } from '../filter-store';

export const NO_ASSIGNEE = 'NO_ASSIGNEE';

/** Sentinel stage-filter id matching companies without a Stage set. */
export const NO_STAGE = 'NO_STAGE';

export const NIL_UUID = '00000000-0000-0000-0000-000000000000';

export const IMAGE_EXTENSIONS = [
  'png',
  'jpg',
  'jpeg',
  'gif',
  'svg',
  'webp',
] as const;

// NOTE: inlined from the block-video definition to avoid circular dependency
export const VIDEO_EXTENSIONS = [
  'mp4',
  'mkv',
  'webm',
  'avi',
  'mov',
  'wmv',
  'mpg',
  'mpeg',
  'm4v',
  'flv',
  'f4v',
  'threegp',
] as const;

export const isEmail = { exclude: { threadId: [NIL_UUID] } };
export const isAgent = { exclude: { chatId: [NIL_UUID] } };
export const isForeign = { exclude: { foreignEntityRecordId: [NIL_UUID] } };
export const isTask = { include: { subType: ['task'] } };
export const isNotTask = { exclude: { subType: ['task'] } };
export const isEmailAttachment = { include: { isEmailAttachment: true } };
const _isChannel = { exclude: { channelId: [NIL_UUID] } };
const _isFolder = { exclude: { folderId: [NIL_UUID] } };

export type FilterContext = {
  userId?: string;
  /** Authorized catalog snapshot; never resolved through a global cache in predicates. */
  taskStatusCategories?: TaskStatusCategories;
  /** Persisted status conditions stay exact when their category intent is absent. */
  taskStatusQuery?: Query;
  /** Explicit, authorized removed-People scope; absent outside that view. */
  crmRemovedPeopleTeamId?: string;
  notificationSource?: NotificationSource;
  assignees?: string[];
  /** Selected company Owner ids for the Customers view's owner filter. */
  owners?: string[];
  /**
   * Selected stage option ids for the Customers view's stage filter (may
   * include the `NO_STAGE` sentinel).
   */
  stages?: string[];
  /**
   * Company → active stage option id, resolved against the team's deal
   * stage set (legacy system-stage values are label-mapped). Supplied by
   * the soup view provider from `useDealStages` so plain predicate
   * functions bucket companies exactly like the kanban does.
   */
  resolveCompanyStage?: (entity: EntityData) => string | undefined;
  companyStageLabel?: (optionId: string) => string | undefined;
};

export type Predicate = (entity: EntityData, ctx: FilterContext) => boolean;

type QueryInput = Query;
type QueryFn = (ctx: FilterContext) => QueryInput;

type FilterDefinition<TId extends string = string> = {
  id: TId;
  group?: string;
  predicate: Predicate;
  query: QueryInput | QueryFn;
};

export type FilterGroupConfig = { id: string; allowMultiple: boolean };

export function config<TId extends string>(opts: {
  id: TId;
  query: QueryInput | QueryFn;
  predicate: Predicate;
  group?: string;
}): FilterDefinition<TId> {
  return {
    id: opts.id,
    group: opts.group,
    predicate: opts.predicate,
    query: opts.query,
  };
}

export const propFilter = (
  propertyId: string,
  type: 'select' | 'entity',
  value: string
): PropertyFilter => ({
  propertyId,
  type,
  value,
});
