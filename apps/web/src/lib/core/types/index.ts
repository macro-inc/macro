import { EntityType as BaseEntityType } from '@service-connection/generated/schemas/entityType';

// NOTE: TEMP
export const EntityType = {
  ...BaseEntityType,
  email: 'email',
  channel_message: 'channel_message',
  routine: 'routine',
  channel_thread: 'channel_thread',
  // Until the connection service schema regenerates with `EntityType::Form`.
  form: 'form',
} as const;

export type EntityType = (typeof EntityType)[keyof typeof EntityType];

export type EntityId = string;
export type Entity = {
  id: EntityId;
  type: EntityType;
};

import type { NotifEvent } from '@service-notification/generated/schemas';
export type NotificationType = NotifEvent['tag'] | 'call_started';

export type Maybe<T> = T | undefined;
