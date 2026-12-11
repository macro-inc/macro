import type { Entity, EntityType } from '@core/types';
import type {
  ApiUserNotification,
  EntityType as NotificationEntityType,
} from '@service-notification/generated/schemas';
import { ListTypedNotificationsResponse } from '@service-notification/generated/zod';

export type UnifiedNotification = Omit<ApiUserNotification, 'owner_id'>;

const _baseSchema = ListTypedNotificationsResponse.shape.items.element;
const _entitySchema = _baseSchema._def.left;
const _allOfSchema = _baseSchema._def.right;
export const unifiedNotificationSchema = _entitySchema.and(
  _allOfSchema.omit({ owner_id: true })
);

type NotificationEntity = { id: string; type: NotificationEntityType };

export type CompositeEntity =
  `${EntityType | NotificationEntityType}@${string}`;

export function compositeEntity(
  entity: Entity | NotificationEntity
): CompositeEntity {
  return `${entity.type}@${entity.id}`;
}

export function notificationEntity(
  notification: UnifiedNotification
): NotificationEntity {
  return {
    id: notification.entity_id,
    type: notification.entity_type,
  };
}
