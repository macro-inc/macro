import type { ItemEntity } from '@queries/preview';
import type { ItemType } from '@service-storage/client';
import { match } from 'ts-pattern';
import type { EntityRef } from '../view';

function toItemType(type: EntityRef['type']): ItemType | undefined {
  return match<EntityRef['type'], ItemType | undefined>(type)
    .with('email_thread', () => 'email')
    .with('foreign_entity', () => 'foreign')
    .with(
      'user',
      'team',
      'static_file',
      'reminder',
      'skill',
      'agent_session',
      'scheduled_action',
      'initiative',
      'crm_pipeline',
      // A database and its rows are their own entity kinds, not cloud-storage
      // items.
      'database',
      'database_row',
      'external_chat',
      // A message loads only through its channel: see `previewEntity`.
      'channel_message',
      'channel_thread',
      () => undefined
    )
    .otherwise((itemType) => itemType);
}

/**
 * What an event's entity loads as, or nothing when it cannot load: a channel
 * message or thread shows its channel and opens at the message. A kind with no
 * preview is left out rather than shown as an item the viewer cannot open.
 */
export function previewEntity(entity: EntityRef): ItemEntity | undefined {
  if (entity.type === 'channel_message' || entity.type === 'channel_thread') {
    return entity.channelId
      ? { type: 'channel', id: entity.channelId, messageId: entity.id }
      : undefined;
  }
  const type = toItemType(entity.type);
  if (!type) return undefined;
  // Two returns so each narrows to its `ItemEntity` branch.
  if (type === 'channel') return { type, id: entity.id };
  return { type, id: entity.id };
}

/** A channel message (or a thread, by its root message) and its channel. */
export type MessageTarget = { channelId: string; messageId: string };

/**
 * The message a ref names, when it names one with its channel: an items list
 * shows such a ref as a message row rather than an unavailable one.
 */
export function messageTarget(entity: EntityRef): MessageTarget | undefined {
  const preview = previewEntity(entity);
  return preview?.type === 'channel' && preview.messageId
    ? { channelId: preview.id, messageId: preview.messageId }
    : undefined;
}
