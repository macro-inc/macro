import type { EntityAppearance } from '@app/features/entity-appearance/core/appearance';
import type { DateValue } from '@core/util/date';
import type { Item } from '@service-storage/generated/schemas/item';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import type { GraphqlDocumentQuickAccessPermissionFragment } from '@service-storage/graphql/generated/graphql';

type BaseHistoryItem = Pick<Item, 'id' | 'name'> & {
  createdAt?: DateValue | null;
  updatedAt?: DateValue | null;
  viewedAt?: DateValue | null;
  deletedAt?: DateValue | null;
  // TODO: item name without safe name transform
  rawName?: string;
  // Normalized owner field: BasicDocument.owner, Chat.userId, Project.userId
  ownerId: string;
  appearance?: EntityAppearance | null;
};

export type DocumentHistoryItem = BaseHistoryItem &
  Pick<Extract<Item, { type: 'document' }>, 'type' | 'fileType' | 'subType'> & {
    viewerPermission?: GraphqlDocumentQuickAccessPermissionFragment['viewerPermission'];
    properties?: SoupProperty[];
  };

export type ChatHistoryItem = BaseHistoryItem &
  Pick<Extract<Item, { type: 'chat' }>, 'type' | 'isPersistent'>;

export type ProjectHistoryItem = BaseHistoryItem &
  Pick<Extract<Item, { type: 'project' }>, 'type'>;

/** Minimal history item types containing only the properties actually used */
export type HistoryItem =
  | DocumentHistoryItem
  | ChatHistoryItem
  | ProjectHistoryItem;

export type HistoryQueryResponse = {
  data: Item[];
};
